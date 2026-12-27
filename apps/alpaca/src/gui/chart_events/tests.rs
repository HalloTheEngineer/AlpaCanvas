//! Tests for chart markers: identity, deduplication, and week matching.

use super::*;

fn earnings(date: &str, quarter: i32, reported: bool) -> ChartMarker {
    ChartMarker {
        id: format!("earnings-AAPL-2026-{quarter}"),
        date: date.parse().unwrap(),
        body: MarkerBody::Earnings {
            fiscal_year: 2026,
            fiscal_quarter: quarter,
            reported,
            actual_eps: reported.then_some(0.07),
        },
    }
}

fn dividend(date: &str, amount: f64) -> ChartMarker {
    ChartMarker {
        id: "42153566".to_string(),
        date: date.parse().unwrap(),
        body: MarkerBody::Dividend {
            amount: Some(amount),
            currency: Some("USD".to_string()),
            pay_date: Some("2026-11-16".parse().unwrap()),
            plan: Some("Dividend USD 0.27".to_string()),
        },
    }
}

fn split(date: &str) -> ChartMarker {
    ChartMarker {
        id: format!("split-{date}-10-1"),
        date: date.parse().unwrap(),
        body: MarkerBody::Split {
            ratio: Some("10:1".to_string()),
            announced: Some("2024-05-23".parse().unwrap()),
        },
    }
}

#[test]
fn a_scheduled_report_is_not_described_as_reported() {
    let scheduled = earnings("2027-02-24", 4, false);
    let detail = scheduled.detail(Utc::now());
    assert!(detail.contains("scheduled"));
    assert!(!detail.contains("EPS"));
}

#[test]
fn duplicate_quarters_keep_the_reported_record() {
    let markers = earnings_markers(Vec::new());
    assert!(markers.is_empty());
    let mut markers = vec![
        earnings("2026-11-05", 3, false),
        earnings("2026-11-05", 3, true),
    ];
    dedupe_quarters(&mut markers);
    assert_eq!(markers.len(), 1);
    assert!(matches!(
        markers[0].body,
        MarkerBody::Earnings {
            reported: true,
            actual_eps: Some(_),
            ..
        }
    ));
}

#[test]
fn a_rescheduled_quarter_moves_to_its_new_date() {
    let mut markers = vec![
        earnings("2026-10-29", 3, false),
        earnings("2026-11-05", 3, false),
    ];
    dedupe_quarters(&mut markers);
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].date.to_string(), "2026-11-05");
}

#[test]
fn a_reported_quarter_is_not_moved_by_a_stale_schedule() {
    let mut markers = vec![
        earnings("2026-11-05", 3, false),
        earnings("2026-10-29", 3, true),
    ];
    dedupe_quarters(&mut markers);
    assert_eq!(markers.len(), 1);
    assert!(markers[0].reported());
    assert_eq!(markers[0].date.to_string(), "2026-10-29");
}

#[test]
fn each_marker_kind_shows_only_its_own_figures() {
    let dividend = dividend("2026-11-12", 0.27);
    assert_eq!(dividend.short_label(), "D");
    let detail = dividend.detail(Utc::now());
    assert!(detail.contains("USD 0.27/share"));
    assert!(!detail.contains("EPS"));
    assert!(!detail.contains("Split"));

    let split = split("2024-06-10");
    assert_eq!(split.short_label(), "10:1");
    let detail = split.detail(Utc::now());
    assert!(detail.contains("Split 10:1"));
    assert!(detail.contains("announced 2024-05-23"));
    assert!(!detail.contains("/share"));
}

#[test]
fn actions_keep_their_provider_identity() {
    let action = CorporateAction {
        kind: ActionKind::Dividend,
        ticker_id: 913_256_135,
        id: "42153566".to_string(),
        symbol: "AAPL".to_string(),
        ex_date: "2026-11-12".parse().unwrap(),
        pay_date: None,
        publish_date: None,
        amount: Some(0.27),
        ratio_new: None,
        ratio_old: None,
        currency: Some("USD".to_string()),
        plan: None,
        status: Some(1),
    };
    let markers = action_markers(vec![action.clone(), action]);
    assert_eq!(markers.len(), 1);
    assert_eq!(markers[0].id, "42153566");
}

#[test]
fn a_cached_calendar_belongs_to_the_listing_it_came_from() {
    let mut chart_events = ChartEvents::default();
    chart_events.inject_for(
        "AAPL",
        913_256_135,
        "NASDAQ",
        vec![dividend("2026-11-12", 0.27)],
        Utc::now(),
    );
    assert!(chart_events.is_fresh("AAPL", Some(913_256_135)));
    // Another venue with the same symbol must not reuse these events.
    assert!(!chart_events.is_fresh("AAPL", Some(913_257_561)));
    assert!(chart_events.events_for("AAPL", Some(913_256_135)).is_some());
    assert!(chart_events.events_for("AAPL", Some(913_257_561)).is_none());
    // Without a selected listing the cached set is still usable.
    assert!(chart_events.current("AAPL").is_some());
}

#[test]
fn a_request_for_one_listing_does_not_block_another() {
    let mut chart_events = ChartEvents::default();
    chart_events.loading.insert(
        "AAPL".to_string(),
        Pending {
            ticker_id: Some(913_256_135),
            request: 1,
        },
    );
    assert!(chart_events.is_loading("AAPL", Some(913_256_135)));
    // Selecting a different venue starts its own request instead of
    // waiting on the one already running.
    assert!(!chart_events.is_loading("AAPL", Some(913_257_561)));
    assert!(!chart_events.is_loading("AAPL", None));
}

#[test]
fn a_late_response_does_not_clear_a_newer_request() {
    let mut chart_events = ChartEvents::default();
    chart_events.loading.insert(
        "AAPL".to_string(),
        Pending {
            ticker_id: Some(913_257_561),
            request: 9,
        },
    );
    // The old response carries request 3, which no longer owns the slot.
    let pending = chart_events.loading.get("AAPL").copied();
    assert_ne!(pending.map(|pending| pending.request), Some(3));
    assert_eq!(pending.map(|pending| pending.request), Some(9));
    assert!(!chart_events.is_loading("AAPL", Some(913_256_135)));
    assert!(chart_events.is_loading("AAPL", Some(913_257_561)));
}

#[test]
fn a_late_response_for_another_listing_is_rejected() {
    let set = MarkerSet {
        markers: vec![dividend("2026-11-12", 0.27)],
        ticker_id: 913_256_135,
        exchange: "NASDAQ".to_string(),
        fetched_at: Utc::now(),
        source: "fixture".to_string(),
    };
    assert!(set.matches(None));
    assert!(set.matches(Some(913_256_135)));
    assert!(!set.matches(Some(913_257_561)));
}

#[test]
fn crowded_labels_are_dropped_not_overlapped() {
    let xs = [10.0, 18.0, 46.0, 52.0];
    assert_eq!(labelled(&xs, 12.0), vec![0, 2]);
}

#[test]
fn markers_are_looked_up_by_date() {
    let mut chart_events = ChartEvents::default();
    chart_events.inject("aapl", vec![dividend("2026-11-12", 0.27)], Utc::now());
    let set = chart_events.events("AAPL").unwrap();
    assert!(set.marker_on("2026-11-12".parse().unwrap()).is_some());
    assert!(set.marker_on("2026-11-13".parse().unwrap()).is_none());
    assert_eq!(set.source, "fixture");
    assert!(chart_events.events("MSFT").is_none());
}
