//! Earnings adapter, basis rule, and cross-source check tests.

use super::*;
use chrono::TimeZone;

fn event(quarter: i32, year: i32, date: &str, upcoming: bool) -> WebullEarningsEvent {
    WebullEarningsEvent {
        symbol: "AAOI".to_string(),
        fiscal_year: year,
        fiscal_quarter: quarter,
        release_date: NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
        release_at: None,
        actual_eps: (!upcoming).then_some(0.07),
        estimated_eps: Some(0.01),
        actual_revenue: (!upcoming).then_some(269_875_000.0),
        estimated_revenue: Some(266_461_750.0),
        estimate_date: Some(NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap()),
        upcoming,
        time_period: Some(1),
    }
}

#[test]
fn separates_the_next_event_from_reported_quarters() {
    let as_of = Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap();
    let report = EarningsReport::from_events(
        "AAOI",
        as_of,
        vec![
            event(3, 2026, "2026-11-05", false),
            event(4, 2026, "2027-02-24", true),
            event(2, 2026, "2026-08-06", false),
        ],
    );
    assert_eq!(report.next.as_ref().unwrap().label(), "FY2026 Q4");
    assert_eq!(report.recent.len(), 2);
    assert_eq!(report.recent[0].label(), "FY2026 Q3");
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("GAAP or adjusted")));
    assert!((report.recent[0].surprise_eps.unwrap() - 6.0).abs() < 1e-9);
    // The raw ratio stays available, but nothing displays it while the
    // estimate basis is unconfirmed.
    assert!(report.recent[0].usable_eps_surprise().is_none());
    assert!(report.recent[0]
        .surprise_note()
        .unwrap()
        .contains("basis is unconfirmed"));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("surprises are withheld")));
}

#[test]
fn a_confirmed_basis_and_same_sign_release_the_surprise() {
    let as_of = Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap();
    let report =
        EarningsReport::from_events("AAOI", as_of, vec![event(3, 2026, "2026-11-05", false)]);
    let mut quarter = report.recent[0].clone();
    quarter.eps_basis = EpsBasis::Confirmed;
    assert_eq!(quarter.usable_eps_surprise(), Some(6.0));
    assert!(quarter.surprise_note().is_none());
}

fn announcement(year: i32, quarter: i32, date: &str, actual: f64) -> crate::EarningsAnnouncement {
    crate::EarningsAnnouncement {
        symbol: "AAOI".to_string(),
        source: "Finnhub".to_string(),
        basis: ReportBasis::Unstated,
        date: Some(date.parse().unwrap()),
        fiscal_year: Some(year),
        fiscal_quarter: Some(quarter),
        actual_eps: Some(actual),
        estimate_eps: Some(0.01),
        actual_revenue: None,
        period_end: None,
        filed: None,
        filing: None,
    }
}

fn reported_report() -> EarningsReport {
    EarningsReport::from_events(
        "AAOI",
        "2026-12-26T00:00:00Z".parse().unwrap(),
        vec![event(3, 2026, "2026-11-05", false)],
    )
}

#[test]
fn a_matching_reported_figure_agrees_across_sources() {
    let mut report = reported_report();
    report.compare_announcements(&[announcement(2026, 3, "2026-11-05", 0.07)]);
    assert_eq!(report.checks.len(), 1);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Agrees);
    assert_eq!(check.sources.len(), 2);
    assert!(check.line().contains("sources agree"));
    // Agreement on the actual never confirms the estimate basis.
    assert!(check.line().contains("basis stays unconfirmed"));
    // Neither provider labels its figure, so the basis is never inferred.
    assert!(check.line().contains("basis unstated"));
}

#[test]
fn a_different_listing_is_never_compared() {
    let mut report = reported_report();
    let mut other = announcement(2026, 3, "2026-11-05", 0.07);
    other.symbol = "AAOI.A".to_string();
    report.compare_announcements(&[other]);
    assert!(report.checks.is_empty());

    // An announcement with no listing at all is also not a match.
    let mut nameless = announcement(2026, 3, "2026-11-05", 0.07);
    nameless.symbol.clear();
    report.compare_announcements(&[nameless]);
    assert!(report.checks.is_empty());

    // Share-class separators are normalized, so the same listing matches.
    let mut spaced = announcement(2026, 3, "2026-11-05", 0.07);
    spaced.symbol = "AAOI".to_string();
    report.compare_announcements(&[spaced]);
    assert_eq!(report.checks.len(), 1);
}

#[test]
fn two_different_figures_for_one_quarter_are_not_verified() {
    let mut report = reported_report();
    report.compare_announcements(&[
        announcement(2026, 3, "2026-11-05", 0.07),
        announcement(2026, 3, "2026-11-06", 0.09),
    ]);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Insufficient);
    assert!(check
        .line()
        .contains("Finnhub reported more than one figure"));
    // Both figures stay visible instead of one being picked silently.
    assert_eq!(check.sources.len(), 3);

    // A repeated row for the same figure is not an ambiguity.
    report.compare_announcements(&[
        announcement(2026, 3, "2026-11-05", 0.07),
        announcement(2026, 3, "2026-11-05", 0.07),
    ]);
    assert_eq!(report.checks[0].verdict, CheckVerdict::Agrees);
}

#[test]
fn eps_agreement_uses_the_published_precision() {
    // Cents are compared as cents: a whole cent apart is a disagreement,
    // even though it is a small absolute difference.
    assert!(eps_figures_agree(0.07, 0.07));
    assert!(!eps_figures_agree(0.07, 0.08));
    assert!(!eps_figures_agree(0.07, 0.075));
    // A more precise figure matches the cents it rounds to.
    assert!(eps_figures_agree(0.07, 0.0704));
    assert!(eps_figures_agree(0.07, 0.0749));
    assert!(!eps_figures_agree(0.07, 0.0751));
    // Zero and a cent are different quarters, not rounding noise.
    assert!(!eps_figures_agree(0.0, 0.01));
    assert!(eps_figures_agree(-0.28, -0.28));
    assert!(!eps_figures_agree(-0.28, 0.28));
}

#[test]
fn a_different_reported_figure_disagrees_and_shows_both() {
    let mut report = reported_report();
    report.compare_announcements(&[announcement(2026, 3, "2026-11-05", 0.13)]);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Disagrees);
    assert!(check.line().contains("Webull +0.07"));
    assert!(check.line().contains("Finnhub +0.13"));
    // The withheld surprise stays withheld; the check does not revive it.
    assert!(report.recent[0].usable_eps_surprise().is_none());
}

#[test]
fn a_quarter_without_a_reference_is_not_checked() {
    let mut report = reported_report();
    report.compare_announcements(&[]);
    assert!(report.checks.is_empty());
    // A different fiscal label or a date months away is not the same event.
    report.compare_announcements(&[announcement(2025, 3, "2026-11-05", 0.07)]);
    assert!(report.checks.is_empty());
    report.compare_announcements(&[announcement(2026, 3, "2026-02-01", 0.07)]);
    assert!(report.checks.is_empty());
}

#[test]
fn a_missing_actual_is_insufficient_not_a_mismatch() {
    let mut report = reported_report();
    let mut reference = announcement(2026, 3, "2026-11-05", 0.07);
    reference.actual_eps = None;
    report.compare_announcements(&[reference]);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Insufficient);
    assert!(check.line().contains("has no reported figure"));
}

#[test]
fn a_filing_basis_is_shown_without_confirming_the_estimate() {
    let mut report = reported_report();
    let mut filing = announcement(2026, 3, "2026-11-06", 0.07);
    filing.source = "SEC 10-Q".to_string();
    filing.basis = ReportBasis::GaapDiluted;
    report.compare_announcements(&[announcement(2026, 3, "2026-11-05", 0.07), filing]);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Agrees);
    assert!(check.line().contains("SEC 10-Q +0.07 (GAAP diluted)"));
    assert!(check.line().contains("estimate basis stays unconfirmed"));
}

#[test]
fn a_revenue_mismatch_is_a_disagreement_and_rounding_is_not() {
    let mut report = reported_report();
    let mut close = announcement(2026, 3, "2026-11-05", 0.07);
    // A provider summary rounds to 269.9M on a 269.875M result.
    close.actual_revenue = Some(269_900_000.0);
    report.compare_announcements(&[close]);
    assert_eq!(report.checks[0].verdict, CheckVerdict::Agrees);

    let mut far = announcement(2026, 3, "2026-11-05", 0.07);
    far.actual_revenue = Some(300_000_000.0);
    report.compare_announcements(&[far]);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Disagrees);
    assert!(check.line().contains("reported revenue differs"));
    // Both revenue figures stay visible.
    assert!(check.line().contains("269.9M"));
    assert!(check.line().contains("300.0M"));
}

#[test]
fn a_filing_reference_carries_its_period_date_and_link() {
    let mut report = reported_report();
    let mut filing = announcement(2026, 3, "2026-11-06", 0.07);
    filing.source = "SEC 10-Q".to_string();
    filing.basis = ReportBasis::GaapDiluted;
    filing.period_end = Some("2026-09-30".parse().unwrap());
    filing.filed = Some("2026-11-06".parse().unwrap());
    filing.filing =
        Some("https://www.sec.gov/Archives/edgar/data/1158114/000115811426000123/".to_string());
    filing.actual_revenue = Some(269_875_000.0);
    report.compare_announcements(&[filing]);
    let check = &report.checks[0];
    let citation = check.citation().expect("filing citation");
    assert!(citation.contains("period end 2026-09-30"), "{citation}");
    assert!(citation.contains("filed 2026-11-06"), "{citation}");
    assert!(citation.contains("sec.gov/Archives/edgar/data/1158114"));
    assert!(check.line().contains("SEC 10-Q +0.07"));
}

#[test]
fn conflicting_stated_bases_are_not_compared_as_equal() {
    let mut report = reported_report();
    let mut diluted = announcement(2026, 3, "2026-11-05", 0.07);
    diluted.basis = ReportBasis::GaapDiluted;
    let mut adjusted = announcement(2026, 3, "2026-11-05", 0.07);
    adjusted.source = "Issuer release".to_string();
    adjusted.basis = ReportBasis::Adjusted;
    report.compare_announcements(&[diluted, adjusted]);
    let check = &report.checks[0];
    assert_eq!(check.verdict, CheckVerdict::Insufficient);
    assert!(check.line().contains("different EPS bases"));
}

#[test]
fn sanitizing_removes_only_unusable_surprises() {
    let reported = EarningsQuarter {
        fiscal_year: 2026,
        fiscal_quarter: 3,
        release_date: "2026-11-05".parse().unwrap(),
        release_at: None,
        actual_eps: Some(0.07),
        estimated_eps: Some(0.01),
        actual_revenue: None,
        estimated_revenue: None,
        estimate_date: None,
        upcoming: false,
        surprise_eps: Some(6.0),
        surprise_revenue: None,
        eps_basis: EpsBasis::Unconfirmed,
    };
    let mut unconfirmed = reported.clone();
    unconfirmed.sanitize_surprise();
    assert!(unconfirmed.surprise_eps.is_none());
    assert!(unconfirmed.surprise_note().is_some());

    let mut confirmed = reported;
    confirmed.eps_basis = EpsBasis::Confirmed;
    confirmed.sanitize_surprise();
    assert_eq!(confirmed.surprise_eps, Some(6.0));
    assert!(confirmed.surprise_note().is_none());
}

#[test]
fn an_eps_sign_change_is_flagged_instead_of_a_percentage() {
    let as_of = Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap();
    let mut loss = event(3, 2026, "2026-11-05", false);
    loss.actual_eps = Some(0.07);
    loss.estimated_eps = Some(-0.05);
    let report = EarningsReport::from_events("AAOI", as_of, vec![loss]);
    let quarter = &report.recent[0];
    assert!(quarter.eps_sign_flip());
    assert!(quarter.usable_eps_surprise().is_none());
    assert!(quarter.surprise_note().unwrap().contains("across zero"));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("across zero")));
    // Confirming the basis does not rescue a sign change.
    let mut confirmed = quarter.clone();
    confirmed.eps_basis = EpsBasis::Confirmed;
    assert!(confirmed.usable_eps_surprise().is_none());
}

#[test]
fn flags_stale_and_missing_estimates() {
    let as_of = Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap();
    let mut next = event(4, 2026, "2027-02-24", true);
    next.estimated_eps = None;
    next.estimated_revenue = None;
    next.estimate_date = None;
    let report = EarningsReport::from_events("AAOI", as_of, vec![next]);
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("no EPS or revenue estimate")));
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("no update date")));
}

#[test]
fn an_empty_calendar_is_explicit() {
    let as_of = Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap();
    let report = EarningsReport::from_events("AAOI", as_of, Vec::new());
    assert!(report.next.is_none());
    assert!(report.recent.is_empty());
    assert!(report
        .warnings
        .iter()
        .any(|warning| warning.contains("No scheduled earnings")));
}
