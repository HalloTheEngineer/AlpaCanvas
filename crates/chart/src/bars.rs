//! Live bar aggregation and bucket alignment.
//!
//! Websocket bars arrive at 1-minute resolution. To keep a 5m/15m/1h/1D chart
//! live we align each 1m bar to the displayed timeframe's bucket and merge it
//! into the current candle.
//!
//! Equity daily bars are midnight in New York. Crypto trades around the clock
//! and Alpaca aligns its crypto daily bars to UTC, so crypto day/week/month
//! buckets use UTC boundaries instead.

use alpa_domain::{Bar, Timeframe};
use chrono::{DateTime, Datelike, Duration, NaiveDate, TimeZone, Utc};
use chrono_tz::America::New_York;
use rust_decimal::Decimal;

/// Start of the bucket containing `time`, using equity boundaries.
pub fn bucket_start(time: DateTime<Utc>, timeframe: Timeframe) -> DateTime<Utc> {
    bucket_start_for(time, timeframe, false)
}

/// Start of the bucket containing `time`.
///
/// Crypto uses UTC day/week/month boundaries so live bars line up with the
/// historical crypto series. Intraday buckets are UTC either way.
pub fn bucket_start_for(
    time: DateTime<Utc>,
    timeframe: Timeframe,
    is_crypto: bool,
) -> DateTime<Utc> {
    match timeframe {
        Timeframe::Min1 => floor_seconds(time, 60),
        Timeframe::Min5 => floor_seconds(time, 300),
        Timeframe::Min15 => floor_seconds(time, 900),
        Timeframe::Min30 => floor_seconds(time, 1_800),
        Timeframe::Hour1 => floor_seconds(time, 3_600),
        Timeframe::Hour4 => floor_seconds(time, 14_400),
        Timeframe::Day1 if is_crypto => midnight_utc(time.date_naive()),
        Timeframe::Day1 => {
            let et = time.with_timezone(&New_York);
            midnight_et(et.date_naive())
        }
        Timeframe::Week1 if is_crypto => {
            let weekday = i64::from(time.weekday().num_days_from_monday());
            midnight_utc(time.date_naive() - Duration::days(weekday))
        }
        Timeframe::Week1 => {
            let et = time.with_timezone(&New_York);
            let weekday = i64::from(et.weekday().num_days_from_monday());
            midnight_et(et.date_naive() - Duration::days(weekday))
        }
        Timeframe::Month1 if is_crypto => {
            let date = NaiveDate::from_ymd_opt(time.year(), time.month(), 1)
                .unwrap_or_else(|| time.date_naive());
            midnight_utc(date)
        }
        Timeframe::Month1 => {
            let et = time.with_timezone(&New_York);
            let date = NaiveDate::from_ymd_opt(et.year(), et.month(), 1)
                .unwrap_or_else(|| et.date_naive());
            midnight_et(date)
        }
    }
}

/// End of the candle period containing `time`.
///
/// Crypto daily candles end at UTC midnight. Equity daily candles end at the
/// next weekday market close, which is also what the live tag counts down to.
pub fn bucket_end(time: DateTime<Utc>, timeframe: Timeframe, is_crypto: bool) -> DateTime<Utc> {
    let start = bucket_start_for(time, timeframe, is_crypto);
    match timeframe {
        Timeframe::Day1 if !is_crypto => next_equity_close(time),
        Timeframe::Day1 => bucket_start_for(start + Duration::days(1), timeframe, is_crypto),
        Timeframe::Week1 => bucket_start_for(start + Duration::days(7), timeframe, is_crypto),
        Timeframe::Month1 => bucket_start_for(start + Duration::days(32), timeframe, is_crypto),
        _ => start + Duration::seconds(timeframe.seconds().unwrap_or(86_400)),
    }
}

/// Time remaining until the current candle period ends.
pub fn time_until_bucket_end(
    time: DateTime<Utc>,
    timeframe: Timeframe,
    is_crypto: bool,
) -> Duration {
    (bucket_end(time, timeframe, is_crypto) - time).max(Duration::zero())
}

fn next_equity_close(now: DateTime<Utc>) -> DateTime<Utc> {
    crate::calendar::next_regular_close(now)
}

fn midnight_utc(date: NaiveDate) -> DateTime<Utc> {
    Utc.from_utc_datetime(
        &date
            .and_hms_opt(0, 0, 0)
            .expect("midnight is always a valid time"),
    )
}

fn floor_seconds(time: DateTime<Utc>, step: i64) -> DateTime<Utc> {
    let seconds = time.timestamp();
    let floored = seconds - seconds.rem_euclid(step);
    DateTime::from_timestamp(floored, 0).unwrap_or(time)
}

fn midnight_et(date: NaiveDate) -> DateTime<Utc> {
    let naive = date
        .and_hms_opt(0, 0, 0)
        .expect("midnight is always a valid time");
    New_York
        .from_local_datetime(&naive)
        .earliest()
        .map(|value| value.with_timezone(&Utc))
        .unwrap_or_else(|| Utc.from_utc_datetime(&naive))
}

/// Apply a trade to the current candle. Volume is left alone; completed 1m
/// bars carry the authoritative volume, so counting trades too would double it.
pub fn merge_trade(
    series: &mut Vec<Bar>,
    time: DateTime<Utc>,
    price: Decimal,
    timeframe: Timeframe,
    is_crypto: bool,
) {
    let bucket = bucket_start_for(time, timeframe, is_crypto);
    let Some(last) = series.last_mut() else {
        return;
    };

    // Daily and weekly series may be stamped at the session open rather than
    // at the bucket boundary, so compare the last bar's own bucket.
    if bucket_start_for(last.time, timeframe, is_crypto) == bucket {
        last.high = last.high.max(price);
        last.low = last.low.min(price);
        last.close = price;
    } else if bucket > last.time {
        series.push(Bar {
            time: bucket,
            open: price,
            high: price,
            low: price,
            close: price,
            volume: 0,
            trade_count: None,
            vwap: None,
        });
    }
}

/// Merge a completed 1-minute bar into a series for the given timeframe.
pub fn merge_live_bar(series: &mut Vec<Bar>, bar: Bar, timeframe: Timeframe, is_crypto: bool) {
    if timeframe == Timeframe::Min1 {
        match series.last_mut() {
            Some(last) if last.time == bar.time => *last = bar,
            Some(last) if bar.time > last.time => series.push(bar),
            _ => {
                if let Some(existing) = series.iter_mut().find(|existing| existing.time == bar.time)
                {
                    *existing = bar;
                }
            }
        }
        return;
    }

    let bucket = bucket_start_for(bar.time, timeframe, is_crypto);
    if let Some(last) = series.last_mut() {
        // A daily bar can carry its session-open timestamp instead of the
        // bucket boundary; match by the bar's own bucket.
        if bucket_start_for(last.time, timeframe, is_crypto) == bucket {
            merge_into(last, &bar);
            return;
        }
        if bucket < last.time {
            if let Some(existing) = series
                .iter_mut()
                .find(|existing| bucket_start_for(existing.time, timeframe, is_crypto) == bucket)
            {
                merge_into(existing, &bar);
            }
            return;
        }
    }

    series.push(Bar {
        time: bucket,
        open: bar.open,
        high: bar.high,
        low: bar.low,
        close: bar.close,
        volume: bar.volume,
        trade_count: None,
        vwap: bar.vwap,
    });
}

/// Replace a provider-native bar snapshot without accumulating volume.
///
/// TradingView `du` frames repeat the whole OHLCV bar, and daily equity bars
/// are timestamped at the session open rather than at a bucket boundary. Match
/// the exact timestamp first, then fall back to the market bucket.
pub fn replace_live_bar(series: &mut Vec<Bar>, bar: Bar, timeframe: Timeframe, is_crypto: bool) {
    if let Some(existing) = series.iter_mut().find(|existing| existing.time == bar.time) {
        *existing = bar;
        return;
    }
    let bucket = bucket_start_for(bar.time, timeframe, is_crypto);
    if let Some(existing) = series.iter_mut().find(|existing| existing.time == bucket) {
        *existing = Bar {
            time: bucket,
            ..bar
        };
        return;
    }
    match series.last() {
        Some(last) if bar.time > last.time => series.push(bar),
        None => series.push(bar),
        _ => {}
    }
}

fn merge_into(target: &mut Bar, bar: &Bar) {
    let old_volume = target.volume;
    target.high = target.high.max(bar.high);
    target.low = target.low.min(bar.low);
    target.close = bar.close;
    target.volume = old_volume.saturating_add(bar.volume);

    if let (Some(existing), Some(incoming)) = (target.vwap, bar.vwap) {
        if target.volume > 0 {
            target.vwap = Some(
                (existing * Decimal::from(old_volume) + incoming * Decimal::from(bar.volume))
                    / Decimal::from(target.volume),
            );
        }
    }
    if let (Some(existing), Some(incoming)) = (target.trade_count, bar.trade_count) {
        target.trade_count = Some(existing.saturating_add(incoming));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    fn instant(raw: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(raw)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn dec(raw: &str) -> Decimal {
        Decimal::from_str(raw).unwrap()
    }

    fn bar(time: &str, open: &str, high: &str, low: &str, close: &str, volume: u64) -> Bar {
        Bar {
            time: instant(time),
            open: dec(open),
            high: dec(high),
            low: dec(low),
            close: dec(close),
            volume,
            trade_count: None,
            vwap: None,
        }
    }

    #[test]
    fn floors_intraday_buckets() {
        let time = instant("2025-05-01T13:32:45Z");
        assert_eq!(
            bucket_start(time, Timeframe::Min1),
            instant("2025-05-01T13:32:00Z")
        );
        assert_eq!(
            bucket_start(time, Timeframe::Min5),
            instant("2025-05-01T13:30:00Z")
        );
        assert_eq!(
            bucket_start(time, Timeframe::Min15),
            instant("2025-05-01T13:30:00Z")
        );
        assert_eq!(
            bucket_start(time, Timeframe::Hour1),
            instant("2025-05-01T13:00:00Z")
        );
    }

    #[test]
    fn daily_buckets_use_new_york_midnight() {
        // 10:00 EST in January -> 05:00Z.
        assert_eq!(
            bucket_start(instant("2025-01-15T15:00:00Z"), Timeframe::Day1),
            instant("2025-01-15T05:00:00Z")
        );
        // 11:00 EDT in July -> 04:00Z.
        assert_eq!(
            bucket_start(instant("2025-07-15T15:00:00Z"), Timeframe::Day1),
            instant("2025-07-15T04:00:00Z")
        );
    }

    #[test]
    fn crypto_day_week_and_month_buckets_use_utc() {
        assert_eq!(
            bucket_start_for(instant("2025-05-01T15:00:00Z"), Timeframe::Day1, true),
            instant("2025-05-01T00:00:00Z")
        );
        assert_eq!(
            bucket_start_for(instant("2025-05-01T00:00:00Z"), Timeframe::Week1, true),
            instant("2025-04-28T00:00:00Z")
        );
        assert_eq!(
            bucket_start_for(instant("2025-05-20T15:00:00Z"), Timeframe::Month1, true),
            instant("2025-05-01T00:00:00Z")
        );
        // Equities still use New York midnight.
        assert_eq!(
            bucket_start_for(instant("2025-05-01T04:00:00Z"), Timeframe::Day1, false),
            instant("2025-05-01T04:00:00Z")
        );
    }

    #[test]
    fn crypto_live_bar_stays_in_the_current_utc_day() {
        let mut series = vec![bar(
            "2025-05-01T00:00:00Z",
            "64000",
            "64500",
            "63800",
            "64200",
            100,
        )];
        merge_live_bar(
            &mut series,
            bar(
                "2025-05-01T01:00:00Z",
                "64200",
                "64700",
                "64100",
                "64600",
                50,
            ),
            Timeframe::Day1,
            true,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].time, instant("2025-05-01T00:00:00Z"));
        assert_eq!(series[0].high, dec("64700"));
        assert_eq!(series[0].close, dec("64600"));
        assert_eq!(series[0].volume, 150);
    }

    #[test]
    fn snapshot_replaces_provider_daily_bar_without_adding_volume() {
        let mut series = vec![bar(
            "2025-05-01T14:30:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        replace_live_bar(
            &mut series,
            bar("2025-05-01T14:30:00Z", "100", "103", "98", "102", 2_500),
            Timeframe::Day1,
            false,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].close, dec("102"));
        assert_eq!(series[0].high, dec("103"));
        assert_eq!(series[0].low, dec("98"));
        assert_eq!(series[0].volume, 2_500);
    }

    #[test]
    fn snapshot_matches_a_bucket_when_the_exact_time_is_missing() {
        let mut series = vec![bar(
            "2025-05-01T00:00:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        replace_live_bar(
            &mut series,
            bar("2025-05-01T00:00:00Z", "100", "104", "98", "103", 900),
            Timeframe::Day1,
            true,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].close, dec("103"));
        assert_eq!(series[0].volume, 900);
    }

    #[test]
    fn snapshot_appends_a_newer_bar_and_ignores_older_data() {
        let mut series = vec![bar(
            "2025-05-01T14:30:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        replace_live_bar(
            &mut series,
            bar("2025-05-02T14:30:00Z", "101", "105", "100", "104", 300),
            Timeframe::Day1,
            false,
        );
        assert_eq!(series.len(), 2);
        assert_eq!(series[1].time, instant("2025-05-02T14:30:00Z"));
        replace_live_bar(
            &mut series,
            bar("2025-04-30T14:30:00Z", "99", "100", "95", "96", 50),
            Timeframe::Day1,
            false,
        );
        assert_eq!(series.len(), 2);
        assert_eq!(series[0].close, dec("101"));
    }

    #[test]
    fn bucket_end_targets_market_close_and_utc_midnight() {
        // 10:00 ET on a Wednesday.
        assert_eq!(
            bucket_end(instant("2025-01-15T15:00:00Z"), Timeframe::Day1, false),
            instant("2025-01-15T21:00:00Z")
        );
        // 17:00 ET rolls to the next weekday close.
        assert_eq!(
            bucket_end(instant("2025-01-15T22:00:00Z"), Timeframe::Day1, false),
            instant("2025-01-16T21:00:00Z")
        );
        // Saturday waits for Monday's close.
        assert_eq!(
            bucket_end(instant("2025-05-03T15:00:00Z"), Timeframe::Day1, false),
            instant("2025-05-05T20:00:00Z")
        );
        // 12:00 ET on a 13:00 early-close day counts down to the early close.
        assert_eq!(
            bucket_end(instant("2026-12-24T17:00:00Z"), Timeframe::Day1, false),
            instant("2026-12-24T18:00:00Z")
        );
        // After the early close the Christmas holiday and weekend are skipped.
        assert_eq!(
            bucket_end(instant("2026-12-24T19:00:00Z"), Timeframe::Day1, false),
            instant("2026-12-28T21:00:00Z")
        );
        // A holiday counts down to the next trading day's close.
        assert_eq!(
            bucket_end(instant("2026-12-25T17:00:00Z"), Timeframe::Day1, false),
            instant("2026-12-28T21:00:00Z")
        );
        // Crypto rolls at UTC midnight.
        assert_eq!(
            bucket_end(instant("2025-05-01T15:00:00Z"), Timeframe::Day1, true),
            instant("2025-05-02T00:00:00Z")
        );
        assert_eq!(
            time_until_bucket_end(instant("2025-05-01T13:32:00Z"), Timeframe::Min5, true),
            Duration::minutes(3)
        );
    }

    #[test]
    fn trade_updates_current_candle_without_touching_volume() {
        let mut series = vec![bar(
            "2025-05-01T13:30:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        merge_trade(
            &mut series,
            instant("2025-05-01T13:31:00Z"),
            dec("105"),
            Timeframe::Min5,
            false,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].high, dec("105"));
        assert_eq!(series[0].low, dec("99"));
        assert_eq!(series[0].close, dec("105"));
        assert_eq!(series[0].volume, 1_000);
    }

    #[test]
    fn trade_opens_a_new_bucket_when_needed() {
        let mut series = vec![bar(
            "2025-05-01T13:30:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        merge_trade(
            &mut series,
            instant("2025-05-01T13:36:00Z"),
            dec("104"),
            Timeframe::Min5,
            false,
        );
        assert_eq!(series.len(), 2);
        assert_eq!(series[1].time, instant("2025-05-01T13:35:00Z"));
        assert_eq!(series[1].open, dec("104"));
        assert_eq!(series[1].close, dec("104"));
        assert_eq!(series[1].volume, 0);
    }

    #[test]
    fn live_one_minute_bar_aggregates_into_five_minutes() {
        let mut series = vec![bar(
            "2025-05-01T13:30:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        merge_live_bar(
            &mut series,
            bar("2025-05-01T13:31:00Z", "101", "104", "100", "103", 500),
            Timeframe::Min5,
            false,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].open, dec("100"));
        assert_eq!(series[0].high, dec("104"));
        assert_eq!(series[0].low, dec("99"));
        assert_eq!(series[0].close, dec("103"));
        assert_eq!(series[0].volume, 1_500);
    }

    #[test]
    fn live_bar_starts_a_new_bucket() {
        let mut series = vec![bar(
            "2025-05-01T13:30:00Z",
            "100",
            "102",
            "99",
            "101",
            1_000,
        )];
        merge_live_bar(
            &mut series,
            bar("2025-05-01T13:35:00Z", "102", "103", "101", "102.5", 600),
            Timeframe::Min5,
            false,
        );
        assert_eq!(series.len(), 2);
        assert_eq!(series[1].time, instant("2025-05-01T13:35:00Z"));
        assert_eq!(series[1].volume, 600);
    }

    #[test]
    fn one_minute_bar_replaces_existing_candle() {
        let mut series = vec![bar("2025-05-01T13:31:00Z", "101", "103", "100", "102", 100)];
        merge_live_bar(
            &mut series,
            bar("2025-05-01T13:31:00Z", "101", "104", "100", "103", 150),
            Timeframe::Min1,
            false,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].high, dec("104"));
        assert_eq!(series[0].volume, 150);
    }

    #[test]
    fn daily_bar_absorbs_a_one_minute_bar() {
        let mut series = vec![bar(
            "2025-05-01T04:00:00Z",
            "208",
            "209",
            "207",
            "208.5",
            100_000,
        )];
        merge_live_bar(
            &mut series,
            bar(
                "2025-05-01T14:31:00Z",
                "208.5",
                "210",
                "208",
                "209.5",
                1_200,
            ),
            Timeframe::Day1,
            false,
        );
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].high, dec("210"));
        assert_eq!(series[0].close, dec("209.5"));
        assert_eq!(series[0].volume, 101_200);
    }
    #[test]
    fn a_live_trade_merges_into_a_session_stamped_daily_bar() {
        let mut series = vec![bar(
            "2026-12-29T14:30:00Z",
            "100",
            "101",
            "99",
            "100",
            1_000,
        )];
        merge_trade(
            &mut series,
            instant("2026-12-29T19:00:00Z"),
            dec("105"),
            Timeframe::Day1,
            false,
        );
        assert_eq!(series.len(), 1, "the trade joins the session's bar");
        assert_eq!(series[0].close, dec("105"));
        assert_eq!(series[0].high, dec("105"));
    }

    #[test]
    fn a_live_bar_merges_into_a_session_stamped_daily_bar() {
        let mut series = vec![bar(
            "2026-12-29T14:30:00Z",
            "100",
            "101",
            "99",
            "100",
            1_000,
        )];
        let incoming = bar("2026-12-29T19:00:00Z", "101", "106", "100", "104", 500);
        merge_live_bar(&mut series, incoming, Timeframe::Day1, false);
        assert_eq!(series.len(), 1, "the bar joins the session's bar");
        assert_eq!(series[0].close, dec("104"));
        assert_eq!(series[0].high, dec("106"));
    }
}
