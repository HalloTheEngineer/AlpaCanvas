//! Raw and Heikin Ashi OHLC readouts for the chart crosshair.

use crate::gui::chart_style::CandleStyle;
use alpa_domain::Bar;

fn format_ohlc(bar: &Bar, prefix: &str, volume: bool) -> String {
    let mut line = format!(
        "{prefix}O {}   H {}   L {}   C {}",
        alpa_chart::format_price(alpa_chart::to_f64(bar.open)),
        alpa_chart::format_price(alpa_chart::to_f64(bar.high)),
        alpa_chart::format_price(alpa_chart::to_f64(bar.low)),
        alpa_chart::format_price(alpa_chart::to_f64(bar.close)),
    );
    if volume {
        line.push_str(&format!("   V {}", alpa_chart::format_volume(bar.volume)));
    }
    line
}

/// Return the primary OHLC line and an optional raw comparison line.
pub(crate) fn ohlc_lines(
    style: CandleStyle,
    raw: &Bar,
    heikin_ashi: Option<&Bar>,
) -> (String, Option<String>) {
    if style == CandleStyle::HeikinAshi {
        if let Some(ha) = heikin_ashi {
            return (
                format_ohlc(ha, "HA ", false),
                Some(format_ohlc(raw, "RAW ", true)),
            );
        }
    }
    (format_ohlc(raw, "", true), None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::DateTime;
    use rust_decimal::Decimal;

    fn bar(open: i64, high: i64, low: i64, close: i64, volume: u64) -> Bar {
        Bar {
            time: DateTime::from_timestamp(1_700_000_000, 0).unwrap(),
            open: Decimal::from(open),
            high: Decimal::from(high),
            low: Decimal::from(low),
            close: Decimal::from(close),
            volume,
            trade_count: None,
            vwap: None,
        }
    }

    #[test]
    fn heikin_ashi_has_a_dual_raw_readout() {
        let raw = bar(10, 14, 8, 12, 1_000);
        let ha = bar(11, 14, 8, 11, 1_000);
        let (primary, raw_line) = ohlc_lines(CandleStyle::HeikinAshi, &raw, Some(&ha));
        assert!(primary.starts_with("HA O 11"));
        assert!(!primary.contains(" V "));
        let raw_line = raw_line.unwrap();
        assert!(raw_line.starts_with("RAW O 10"));
        assert!(raw_line.contains("V 1.0K"));
    }

    #[test]
    fn other_styles_keep_the_existing_raw_readout() {
        let raw = bar(10, 14, 8, 12, 1_000);
        let ha = bar(11, 14, 8, 11, 1_000);
        for style in [
            CandleStyle::Filled,
            CandleStyle::Hollow,
            CandleStyle::Bars,
            CandleStyle::Line,
            CandleStyle::Area,
        ] {
            let (primary, raw_line) = ohlc_lines(style, &raw, Some(&ha));
            assert!(primary.starts_with("O 10"));
            assert!(primary.contains("V 1.0K"));
            assert!(raw_line.is_none());
        }
    }

    #[test]
    fn missing_ha_values_fall_back_to_raw() {
        let raw = bar(10, 14, 8, 12, 1_000);
        let (primary, raw_line) = ohlc_lines(CandleStyle::HeikinAshi, &raw, None);
        assert!(primary.starts_with("O 10"));
        assert!(raw_line.is_none());
    }
}
