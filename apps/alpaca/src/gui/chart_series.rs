//! Display-series filtering for the extended-hours chart preference.

use crate::gui::AppState;
use alpa_domain::{Bar, Market, Timeframe};

use crate::gui::chart_style::CandleStyle;
use alpa_chart::{is_intraday, session_at, MarketSession};
use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::rc::Rc;

fn replay_series<'a>(
    replay: Option<&'a crate::gui::replay::ReplaySession>,
    key: &(String, Timeframe),
) -> Option<&'a [Bar]> {
    replay
        .filter(|replay| replay.matches(key))
        .map(|replay| replay.visible_bars())
}

pub(crate) fn series<'a>(state: &'a AppState, key: &(String, Timeframe)) -> Option<&'a [Bar]> {
    if let Some(bars) = replay_series(state.replay.session.as_ref(), key) {
        return Some(bars);
    }
    if !state.chart_prefs.extended_hours && !Market::from_symbol(&key.0).is_crypto() {
        if let Some(bars) = state.chart_bars.get(key) {
            return Some(bars);
        }
    }
    state.series.bars.get(key).map(Vec::as_slice)
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct PresentationFingerprint {
    len: usize,
    full: u64,
}

pub(crate) enum Presentation<'a> {
    Raw(&'a [Bar]),
    HeikinAshi(Rc<[Bar]>),
}

impl AsRef<[Bar]> for Presentation<'_> {
    fn as_ref(&self) -> &[Bar] {
        match self {
            Self::Raw(bars) => bars,
            Self::HeikinAshi(bars) => bars,
        }
    }
}

thread_local! {
    static HA_CACHE: RefCell<Option<(PresentationFingerprint, Rc<[Bar]>)>> =
        const { RefCell::new(None) };
}

fn fingerprint(bars: &[Bar]) -> PresentationFingerprint {
    let mut full = DefaultHasher::new();
    for bar in bars {
        bar.time.timestamp().hash(&mut full);
        bar.time.timestamp_subsec_nanos().hash(&mut full);
        bar.volume.hash(&mut full);
        bar.trade_count.hash(&mut full);
        for value in [bar.open, bar.high, bar.low, bar.close] {
            value.hash(&mut full);
        }
        bar.vwap.hash(&mut full);
    }
    PresentationFingerprint {
        len: bars.len(),
        full: full.finish(),
    }
}

/// Resolve price-series geometry without changing the raw analytical series.
pub(crate) fn presentation<'a>(style: CandleStyle, bars: &'a [Bar]) -> Presentation<'a> {
    if style != CandleStyle::HeikinAshi {
        return Presentation::Raw(bars);
    }
    let fingerprint = fingerprint(bars);
    HA_CACHE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().map(|(key, _)| *key) != Some(fingerprint) {
            *slot = Some((fingerprint, alpa_chart::compute_heikin_ashi(bars).into()));
        }
        Presentation::HeikinAshi(slot.as_ref().expect("HA cache filled").1.clone())
    })
}

pub(crate) fn regular_only(bars: &[Bar]) -> Vec<Bar> {
    bars.iter()
        .filter(|bar| session_at(bar.time) == MarketSession::Regular)
        .cloned()
        .collect()
}

pub(crate) fn refresh_key(state: &mut AppState, key: &(String, Timeframe)) {
    if state.chart_prefs.extended_hours
        || !is_intraday(key.1)
        || Market::from_symbol(&key.0).is_crypto()
    {
        state.chart_bars.remove(key);
        return;
    }
    match state.series.bars.get(key) {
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
    if state.chart_prefs.extended_hours {
        return;
    }
    let keys = state.series.bars.keys().cloned().collect::<Vec<_>>();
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

    fn output_values(output: &alpa_indicators::Output) -> Vec<Vec<Option<f64>>> {
        let mut values = output
            .lines
            .iter()
            .map(|line| line.values.clone())
            .collect::<Vec<_>>();
        values.extend(
            output
                .fills
                .iter()
                .flat_map(|fill| [fill.upper.clone(), fill.lower.clone()]),
        );
        values
    }

    #[test]
    fn replay_prefix_isolates_native_and_script_indicators_from_future_bars() {
        use crate::gui::replay::{ReplaySession, ReplayView};
        use alpa_indicators::{compute, IndicatorKind};

        let key = ("SPY".to_string(), Timeframe::Day1);
        let snapshot = (0..6)
            .map(|index| {
                let mut bar = bar("2025-05-01T13:30:00Z");
                bar.time += chrono::Duration::days(index);
                let close = Decimal::from(100 + index * 3);
                bar.open = close - Decimal::ONE;
                bar.high = close + Decimal::from(2);
                bar.low = close - Decimal::from(3);
                bar.close = close;
                bar.volume = 1_000 + index as u64;
                bar
            })
            .collect::<Vec<_>>();
        let mut other_snapshot = snapshot.clone();
        for (index, bar) in other_snapshot.iter_mut().enumerate().skip(4) {
            let close = Decimal::from(10_000 + index * 500);
            bar.open = close;
            bar.high = close + Decimal::from(50);
            bar.low = close - Decimal::from(50);
            bar.close = close;
            bar.volume = 9_000_000;
        }
        let view = ReplayView {
            offset: 0,
            visible: 140,
            price_range: None,
        };
        let session = ReplaySession::new(key.clone(), 1, snapshot, 3, view).unwrap();
        let other = ReplaySession::new(key.clone(), 2, other_snapshot, 3, view).unwrap();
        let visible = replay_series(Some(&session), &key).unwrap();
        let other_visible = replay_series(Some(&other), &key).unwrap();
        assert_eq!(visible.len(), 4);
        assert_eq!(visible.len(), other_visible.len());
        assert!(visible.iter().zip(other_visible).all(|(left, right)| {
            left.time == right.time && left.close == right.close && left.volume == right.volume
        }));

        for kind in IndicatorKind::ALL
            .into_iter()
            .filter(|kind| *kind != IndicatorKind::Script)
        {
            let params = kind.default_config().params;
            let output = compute(&params, visible);
            let other_output = compute(&params, other_visible);
            assert!(!output.lines.is_empty(), "{}", kind.id());
            assert!(
                output.lines.iter().all(|line| line.values.len() == 4),
                "{}",
                kind.id()
            );
            assert_eq!(
                output_values(&output),
                output_values(&other_output),
                "{}",
                kind.id()
            );
        }

        let program = alpa_pine::compile("plot(sma(close, 2))\nplot(close)").unwrap();
        let output = alpa_pine::evaluate(&program, visible).unwrap();
        let other_output = alpa_pine::evaluate(&program, other_visible).unwrap();
        assert_eq!(output.lines.len(), 2);
        assert!(output.lines.iter().all(|line| line.values.len() == 4));
        assert_eq!(output_values(&output), output_values(&other_output));
    }

    #[test]
    fn presentation_is_raw_except_for_heikin_ashi() {
        let bars = vec![bar("2025-05-01T13:30:00Z")];
        for style in [
            CandleStyle::Filled,
            CandleStyle::Hollow,
            CandleStyle::Bars,
            CandleStyle::Line,
            CandleStyle::Area,
        ] {
            let presented = presentation(style, &bars);
            assert!(matches!(presented, Presentation::Raw(_)));
            assert_eq!(presented.as_ref()[0].open, bars[0].open);
        }

        let ha = presentation(CandleStyle::HeikinAshi, &bars);
        assert!(matches!(ha, Presentation::HeikinAshi(_)));
        assert_eq!(ha.as_ref()[0].open, Decimal::from_str("100.25").unwrap());
        assert_eq!(ha.as_ref()[0].close, Decimal::from_str("100.125").unwrap());
        assert_eq!(ha.as_ref()[0].volume, bars[0].volume);
    }

    #[test]
    fn heikin_ashi_cache_reuses_only_identical_bar_content() {
        let bars = vec![bar("2025-05-01T13:30:00Z")];
        let first = presentation(CandleStyle::HeikinAshi, &bars);
        let second = presentation(CandleStyle::HeikinAshi, &bars);
        let (Presentation::HeikinAshi(first), Presentation::HeikinAshi(second)) = (&first, &second)
        else {
            panic!("expected cached HA series");
        };
        assert!(Rc::ptr_eq(first, second));

        let mut changed = bars.clone();
        changed[0].high += Decimal::ONE;
        let third = presentation(CandleStyle::HeikinAshi, &changed);
        let Presentation::HeikinAshi(third) = &third else {
            panic!("expected HA series");
        };
        assert!(!Rc::ptr_eq(first, third));
        assert_eq!(third[0].high, changed[0].high);
    }

    #[test]
    fn heikin_ashi_cache_distinguishes_decimals_beyond_f64_precision() {
        let bars = vec![bar("2025-05-01T13:30:00Z")];
        let first = presentation(CandleStyle::HeikinAshi, &bars);
        let mut changed = bars.clone();
        changed[0].high += Decimal::from_str("0.0000000000000000000000001").unwrap();
        assert_eq!(
            alpa_chart::to_f64(changed[0].high),
            alpa_chart::to_f64(bars[0].high)
        );

        let second = presentation(CandleStyle::HeikinAshi, &changed);
        let (Presentation::HeikinAshi(first), Presentation::HeikinAshi(second)) = (&first, &second)
        else {
            panic!("expected cached HA series");
        };
        assert!(!Rc::ptr_eq(first, second));
        assert_eq!(second[0].high, changed[0].high);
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
