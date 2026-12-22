//! Heikin Ashi transformation for presentation-only chart geometry.
//!
//! The input bars remain the analytical source. This transformation derives a
//! parallel series with identical timestamps and volume metadata so indicators,
//! volume profiles, and raw price readouts can continue using the original bars.

use alpa_domain::Bar;
use rust_decimal::Decimal;

/// Derive Heikin Ashi OHLC values across the complete supplied bar prefix.
///
/// The first HA open is the raw open/close midpoint. Later opens average the
/// previous HA open and close. HA close is the raw OHLC average, and HA
/// high/low include the raw extremes and both derived values.
pub fn compute(bars: &[Bar]) -> Vec<Bar> {
    let two = Decimal::from(2);
    let four = Decimal::from(4);
    let mut previous = None;
    bars.iter()
        .map(|bar| {
            let close = (bar.open + bar.high + bar.low + bar.close) / four;
            let open = previous.map_or((bar.open + bar.close) / two, |(open, close)| {
                (open + close) / two
            });
            let high = bar.high.max(open).max(close);
            let low = bar.low.min(open).min(close);
            previous = Some((open, close));
            Bar {
                time: bar.time,
                open,
                high,
                low,
                close,
                volume: bar.volume,
                trade_count: bar.trade_count,
                vwap: bar.vwap,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use std::str::FromStr;

    fn decimal(value: &str) -> Decimal {
        Decimal::from_str(value).unwrap()
    }

    fn bar(time: &str, open: &str, high: &str, low: &str, close: &str) -> Bar {
        Bar {
            time: DateTime::parse_from_rfc3339(time)
                .unwrap()
                .with_timezone(&Utc),
            open: decimal(open),
            high: decimal(high),
            low: decimal(low),
            close: decimal(close),
            volume: 1_000,
            trade_count: Some(12),
            vwap: Some(decimal("11.25")),
        }
    }

    fn fixture() -> Vec<Bar> {
        vec![
            bar("2026-01-01T15:00:00Z", "10", "14", "8", "12"),
            bar("2026-01-02T15:00:00Z", "12", "16", "10", "14"),
            bar("2026-01-03T15:00:00Z", "20", "22", "18", "24"),
        ]
    }

    fn assert_ohlc(bar: &Bar, open: &str, high: &str, low: &str, close: &str) {
        assert_eq!(bar.open, decimal(open));
        assert_eq!(bar.high, decimal(high));
        assert_eq!(bar.low, decimal(low));
        assert_eq!(bar.close, decimal(close));
    }

    #[test]
    fn seeds_and_recurses_heikin_ashi_ohlc() {
        let bars = fixture();
        let transformed = compute(&bars);
        assert_eq!(transformed.len(), bars.len());
        assert_ohlc(&transformed[0], "11", "14", "8", "11");
        assert_ohlc(&transformed[1], "11", "16", "10", "13");
        assert_ohlc(&transformed[2], "12", "22", "12", "21");
        for (raw, ha) in bars.iter().zip(&transformed) {
            assert_eq!(ha.time, raw.time);
            assert_eq!(ha.volume, raw.volume);
            assert_eq!(ha.trade_count, raw.trade_count);
            assert_eq!(ha.vwap, raw.vwap);
        }
    }

    #[test]
    fn prefixes_are_stable_when_future_bars_change() {
        let bars = fixture();
        let full = compute(&bars);
        let prefix = compute(&bars[..2]);
        for (expected, actual) in full[..2].iter().zip(&prefix) {
            assert_eq!(expected.time, actual.time);
            assert_eq!(expected.open, actual.open);
            assert_eq!(expected.high, actual.high);
            assert_eq!(expected.low, actual.low);
            assert_eq!(expected.close, actual.close);
        }

        let mut changed = bars;
        changed[2].open = decimal("1_000");
        changed[2].high = decimal("2_000");
        changed[2].low = decimal("0");
        changed[2].close = decimal("1_500");
        let changed = compute(&changed);
        for index in 0..2 {
            assert_eq!(full[index].open, changed[index].open);
            assert_eq!(full[index].close, changed[index].close);
        }
        assert_eq!(full[2].open, changed[2].open);
        assert_ne!(full[2].high, changed[2].high);
        assert_ne!(full[2].low, changed[2].low);
        assert_ne!(full[2].close, changed[2].close);
    }

    #[test]
    fn empty_and_single_bar_inputs_are_defined() {
        assert!(compute(&[]).is_empty());
        let bars = fixture();
        let single = compute(&bars[..1]);
        assert_eq!(single.len(), 1);
        assert_ohlc(&single[0], "11", "14", "8", "11");
    }
}
