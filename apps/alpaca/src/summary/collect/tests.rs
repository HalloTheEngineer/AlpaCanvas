//! The bar arithmetic and pivots behind the summary.

use super::*;
use chrono::TimeZone;

fn decimal(value: f64) -> rust_decimal::Decimal {
    rust_decimal::Decimal::try_from(value).expect("decimal")
}

fn bar(year: i32, month: u32, day: u32, close: f64) -> Bar {
    Bar {
        time: Utc.with_ymd_and_hms(year, month, day, 14, 30, 0).unwrap(),
        open: decimal(close),
        high: decimal(close + 2.0),
        low: decimal(close - 2.0),
        close: decimal(close),
        volume: 1_000,
        trade_count: None,
        vwap: None,
    }
}

#[test]
fn a_week_is_five_sessions_back() {
    let bars = (1..=7)
        .map(|day| bar(2026, 12, day, 100.0 + f64::from(day)))
        .collect::<Vec<_>>();
    // Five sessions before the last close (107) is 102, so +4.90%.
    assert!((week_change(&bars).unwrap() - (107.0 / 102.0 - 1.0) * 100.0).abs() < 1e-9);
    assert!(
        week_change(&bars[..5]).is_none(),
        "a short series has no week"
    );
}

#[test]
fn a_year_to_date_needs_the_previous_year() {
    let now = Utc.with_ymd_and_hms(2026, 12, 20, 14, 0, 0).unwrap();
    let bars = vec![
        bar(2025, 12, 30, 80.0),
        bar(2026, 1, 2, 100.0),
        bar(2026, 12, 19, 120.0),
    ];
    // From the last close of 2025, not from the first bar of 2026.
    assert!((ytd_change(&bars, now).unwrap() - 50.0).abs() < 1e-9);
    let young = vec![bar(2026, 6, 1, 10.0), bar(2026, 12, 19, 12.0)];
    assert!(
        ytd_change(&young, now).is_none(),
        "no previous year to compare"
    );
}

#[test]
fn pivots_use_the_last_completed_session() {
    let now = Utc.with_ymd_and_hms(2026, 12, 20, 14, 0, 0).unwrap();
    let bars = vec![bar(2026, 12, 18, 100.0), bar(2026, 12, 19, 110.0)];
    let pivots = pivots(&bars, now).expect("a completed session");
    // H=112, L=108, C=110 -> P=110; S1=108, R1=112, S2=106, R2=114.
    assert!((pivots.s1 - 108.0).abs() < 1e-9);
    assert!((pivots.r1 - 112.0).abs() < 1e-9);
    assert!((pivots.s2 - 106.0).abs() < 1e-9);
    assert!((pivots.r2 - 114.0).abs() < 1e-9);
}

#[test]
fn a_session_that_never_closed_has_no_pivots() {
    let now = Utc.with_ymd_and_hms(2026, 12, 19, 14, 0, 0).unwrap();
    let bars = vec![bar(2026, 12, 19, 110.0)];
    assert!(pivots(&bars, now).is_none());
}

#[test]
fn a_slot_is_named_only_when_the_provider_names_one() {
    assert_eq!(slot_code("amc"), Some("amc"));
    assert_eq!(slot_code(" bmo "), Some("bmo"));
    assert_eq!(slot_code(""), None);
}
