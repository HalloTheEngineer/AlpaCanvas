use super::account::benchmark_timeframe;
use super::bars::{
    account_interval, cache_ttl, equity_interval, extended_hours_active, full_bars_interval,
    merge_rest_bars, quote_interval, refresh_interval,
};
use super::quotes::{close_from_bars, quote_from_bars, session_dates, QuoteCache};
use super::streams::push_unique;
use alpa_domain::{Bar, Timeframe};
use chrono::{Datelike, NaiveDate, TimeZone, Utc};
use rust_decimal::Decimal;
use std::time::Duration;

fn bar(day: u32, close: i64) -> Bar {
    Bar {
        time: Utc
            .with_ymd_and_hms(2026, 11, day, 4, 0, 0)
            .single()
            .expect("valid test date"),
        open: Decimal::from(close),
        high: Decimal::from(close),
        low: Decimal::from(close),
        close: Decimal::from(close),
        volume: 1,
        trade_count: None,
        vwap: None,
    }
}

#[test]
fn merge_rest_bars_replaces_and_trims() {
    let mut series = vec![bar(24, 1), bar(25, 2), bar(26, 3)];
    merge_rest_bars(&mut series, vec![bar(26, 4), bar(27, 5)], 3);
    assert_eq!(series.len(), 3);
    assert_eq!(series[1].close, Decimal::from(4));
    assert_eq!(series[2].close, Decimal::from(5));
}

#[test]
fn merge_rest_bars_keeps_old_bars_and_trims_only_the_cap() {
    let mut series = (1..=12)
        .map(|day| bar(day, i64::from(day)))
        .collect::<Vec<_>>();
    // A recent poll must not shrink a backfilled series to the fetch limit.
    merge_rest_bars(&mut series, vec![bar(20, 20)], 20);
    assert_eq!(series.len(), 13);
    assert_eq!(series.first().unwrap().time.day(), 1);
    // The cap drops the oldest bars first.
    merge_rest_bars(&mut series, vec![bar(21, 21)], 10);
    assert_eq!(series.len(), 10);
    assert_eq!(series.first().unwrap().time.day(), 5);
    assert_eq!(series.last().unwrap().time.day(), 21);
}

#[test]
fn configured_cadence_drives_open_market_polling() {
    assert_eq!(refresh_interval(true, 20), Duration::from_secs(20));
    assert_eq!(refresh_interval(true, 60), Duration::from_secs(60));
    assert!(quote_interval(true, 60) > quote_interval(true, 20));
}

#[test]
fn benchmark_timeframes_follow_the_equity_resolution() {
    assert_eq!(benchmark_timeframe("1Min"), Timeframe::Min1);
    assert_eq!(benchmark_timeframe("5Min"), Timeframe::Min5);
    assert_eq!(benchmark_timeframe("1H"), Timeframe::Hour1);
    assert_eq!(benchmark_timeframe("1D"), Timeframe::Day1);
    assert_eq!(benchmark_timeframe("unknown"), Timeframe::Day1);
}

#[test]
fn quote_from_bars_uses_the_last_two_closes() {
    let bars = vec![bar(25, 100), bar(26, 105)];
    let (price, previous) = quote_from_bars(&bars).expect("quote");
    assert_eq!(price, Decimal::from(105));
    assert_eq!(previous, Some(Decimal::from(100)));
    assert_eq!(quote_from_bars(&[]), None);
}

#[test]
fn quote_cache_expires_entries() {
    let mut cache = QuoteCache::default();
    cache.insert(
        "BTC/USD",
        Decimal::from(64000),
        Some(Decimal::from(63500)),
        None,
    );
    assert_eq!(
        cache.get("BTC/USD"),
        Some((Decimal::from(64000), Some(Decimal::from(63500)), None))
    );
    assert!(!cache.is_stale("BTC/USD", Duration::from_secs(60)));
    assert!(cache.is_stale("ETH/USD", Duration::from_secs(60)));
}

#[test]
fn session_close_uses_the_last_bar_before_the_close() {
    let bars = vec![
        intraday_bar("2026-12-01T20:59:00Z", 101),
        intraday_bar("2026-12-01T21:00:00Z", 102),
        intraday_bar("2026-12-01T21:01:00Z", 103),
    ];
    assert_eq!(
        close_from_bars(&bars, chrono::NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
        Some(Decimal::from(101))
    );
}

#[test]
fn session_close_uses_the_early_close_auction() {
    let bars = vec![
        intraday_bar("2026-12-24T17:59:00Z", 101),
        intraday_bar("2026-12-24T18:00:00Z", 102),
        intraday_bar("2026-12-24T18:05:00Z", 103),
        intraday_bar("2026-12-24T20:59:00Z", 104),
    ];
    // 13:00 ET is the close, so the 12:59 auction print wins over the
    // after-hours bars that follow it.
    assert_eq!(
        close_from_bars(&bars, date(2026, 12, 24)),
        Some(Decimal::from(101))
    );
}

#[test]
fn session_dates_follow_an_early_close() {
    // 14:00 ET on Christmas Eve: the 13:00 close makes today complete.
    let after_early_close = Utc
        .with_ymd_and_hms(2026, 12, 24, 19, 0, 0)
        .single()
        .unwrap();
    assert_eq!(
        session_dates(after_early_close).first().copied(),
        Some(date(2026, 12, 24))
    );
    // 12:30 ET still belongs to the previous completed session.
    let before_early_close = Utc
        .with_ymd_and_hms(2026, 12, 24, 17, 30, 0)
        .single()
        .unwrap();
    assert_eq!(
        session_dates(before_early_close).first().copied(),
        Some(date(2026, 12, 23))
    );
    // The Christmas holiday is skipped.
    assert!(!session_dates(after_early_close).contains(&date(2026, 12, 25)));
}

#[test]
fn session_dates_start_with_the_last_completed_session() {
    let after_close = Utc
        .with_ymd_and_hms(2026, 12, 1, 22, 0, 0)
        .single()
        .unwrap();
    let before_close = Utc
        .with_ymd_and_hms(2026, 12, 1, 15, 0, 0)
        .single()
        .unwrap();
    assert_eq!(
        session_dates(after_close).first().copied(),
        chrono::NaiveDate::from_ymd_opt(2026, 12, 1)
    );
    assert_eq!(
        session_dates(before_close).first().copied(),
        chrono::NaiveDate::from_ymd_opt(2026, 11, 30)
    );
}

fn date(year: i32, month: u32, day: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(year, month, day).expect("valid test date")
}

fn intraday_bar(time: &str, close: i64) -> Bar {
    Bar {
        time: chrono::DateTime::parse_from_rfc3339(time)
            .unwrap()
            .with_timezone(&Utc),
        open: Decimal::from(close),
        high: Decimal::from(close),
        low: Decimal::from(close),
        close: Decimal::from(close),
        volume: 1,
        trade_count: None,
        vwap: None,
    }
}

#[test]
fn polling_slows_when_the_market_is_closed() {
    assert!(cache_ttl(Timeframe::Day1, true) < cache_ttl(Timeframe::Day1, false));
    assert!(refresh_interval(false, 30) > refresh_interval(true, 30));
    assert!(quote_interval(false, 30) > quote_interval(true, 30));
    assert!(equity_interval(false, 30) > equity_interval(true, 30));
    assert!(full_bars_interval(false) > full_bars_interval(true));
}

#[test]
fn extended_sessions_count_as_live_for_polling() {
    let at = |hour, minute| {
        Utc.with_ymd_and_hms(2026, 12, 4, hour, minute, 0)
            .single()
            .expect("valid time")
    };
    // 08:00, 11:00, and 17:00 ET on a Friday.
    assert!(extended_hours_active(at(13, 0)));
    assert!(extended_hours_active(at(16, 0)));
    assert!(extended_hours_active(at(22, 0)));
    // 23:00 ET and Saturday are closed.
    assert!(!extended_hours_active(at(4, 0)));
    assert!(!extended_hours_active(
        Utc.with_ymd_and_hms(2026, 12, 5, 17, 0, 0)
            .single()
            .expect("valid time")
    ));
}

#[test]
fn configured_account_and_quote_cadences_are_used() {
    assert_eq!(account_interval(true, 5), Duration::from_secs(5));
    assert_eq!(account_interval(true, 10), Duration::from_secs(10));
    assert_eq!(quote_interval(true, 15), Duration::from_secs(15));
    assert_eq!(quote_interval(true, 60), Duration::from_secs(60));
    assert!(account_interval(false, 5) >= Duration::from_secs(60));
    assert!(quote_interval(false, 15) >= Duration::from_secs(120));
}

#[test]
fn stream_symbol_helpers_deduplicate_and_stop_at_the_limit() {
    let mut symbols = Vec::new();
    push_unique(&mut symbols, "SPY", 3);
    push_unique(&mut symbols, "spy", 3);
    push_unique(&mut symbols, "AAPL", 3);
    push_unique(&mut symbols, "MSFT", 3);
    push_unique(&mut symbols, "NVDA", 3);
    assert_eq!(symbols, vec!["SPY", "AAPL", "MSFT"]);
}
