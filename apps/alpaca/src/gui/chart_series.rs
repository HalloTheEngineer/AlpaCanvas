//! Display-series filtering for the extended-hours chart preference.

use super::*;
use alpa_chart::{is_intraday, session_at, MarketSession};

pub(crate) fn series<'a>(state: &'a AppState, key: &(String, Timeframe)) -> Option<&'a [Bar]> {
    if !state.chart_extended_hours && !Market::from_symbol(&key.0).is_crypto() {
        if let Some(bars) = state.chart_bars.get(key) {
            return Some(bars);
        }
    }
    state.bars.get(key).map(Vec::as_slice)
}

pub(crate) fn regular_only(bars: &[Bar]) -> Vec<Bar> {
    bars.iter()
        .filter(|bar| session_at(bar.time) == MarketSession::Regular)
        .cloned()
        .collect()
}

pub(crate) fn refresh_key(state: &mut AppState, key: &(String, Timeframe)) {
    if state.chart_extended_hours || !is_intraday(key.1) || Market::from_symbol(&key.0).is_crypto()
    {
        state.chart_bars.remove(key);
        return;
    }
    match state.bars.get(key) {
        Some(bars) => {
            let filtered = regular_only(bars);
            state.chart_bars.insert(key.clone(), filtered);
        }
        None => {
            state.chart_bars.remove(key);
        }
    }
}

pub(crate) fn rebuild(state: &mut AppState) {
    state.chart_bars.clear();
    if state.chart_extended_hours {
        return;
    }
    let keys = state.bars.keys().cloned().collect::<Vec<_>>();
    for key in keys {
        refresh_key(state, &key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};
    use rust_decimal::Decimal;
    use std::str::FromStr;

    fn bar(time: &str) -> Bar {
        Bar {
            time: DateTime::parse_from_rfc3339(time)
                .unwrap()
                .with_timezone(&Utc),
            open: Decimal::from_str("100").unwrap(),
            high: Decimal::from_str("101").unwrap(),
            low: Decimal::from_str("99").unwrap(),
            close: Decimal::from_str("100.5").unwrap(),
            volume: 10,
            trade_count: None,
            vwap: None,
        }
    }

    #[test]
    fn regular_only_keeps_regular_session_bars() {
        let bars = vec![
            bar("2025-05-01T12:00:00Z"),
            bar("2025-05-01T13:30:00Z"),
            bar("2025-05-01T15:00:00Z"),
            bar("2025-05-01T21:00:00Z"),
            bar("2025-05-03T14:00:00Z"),
        ];
        let filtered = regular_only(&bars);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].time.to_rfc3339(), "2025-05-01T13:30:00+00:00");
        assert_eq!(filtered[1].time.to_rfc3339(), "2025-05-01T15:00:00+00:00");
    }

    #[test]
    fn regular_only_excludes_session_boundary_minutes() {
        let bars = vec![
            bar("2025-05-01T13:29:00Z"),
            bar("2025-05-01T13:30:00Z"),
            bar("2025-05-01T19:59:00Z"),
            bar("2025-05-01T20:00:00Z"),
        ];
        let filtered = regular_only(&bars);
        assert_eq!(filtered.len(), 2);
        assert_eq!(filtered[0].time.to_rfc3339(), "2025-05-01T13:30:00+00:00");
        assert_eq!(filtered[1].time.to_rfc3339(), "2025-05-01T19:59:00+00:00");
    }
}
