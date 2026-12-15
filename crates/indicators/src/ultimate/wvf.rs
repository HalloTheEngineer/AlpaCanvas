//! Williams Vix Fix: the bottom/top oscillator and its filtered pings.

use super::series::{as_options, ema, rolling_max, rolling_min, sma_opt, stdev, Series};
use crate::calc::{
    LineRole, LineStyle, LineValues, MarkerLocation, Output, PlotColor, PlotStyle, ScriptObjects,
};
use crate::config::Pane;

const LOOKBACK: usize = 22;
const BAND_LENGTH: usize = 20;
const BAND_MULTIPLIER: f64 = 2.0;
const PERCENTILE_LENGTH: usize = 50;
const LOW_MODE_RANGE: f64 = 0.85;
const HIGH_MODE_RANGE: f64 = 1.01;
const TREND_LENGTH: usize = 200;
const MODE_HOLD: usize = 4;
const MOMENTUM_BARS: usize = 3;
const MEDIUM_LOOKBACK: usize = 14;
const LONG_LOOKBACK: usize = 40;
const MIN_PRICE: f64 = 1e-9;

pub(super) struct Wvf {
    /// Signed oscillator: positive when hunting bottoms, negative when tops.
    pub values: Vec<Option<f64>>,
    pub highs: Vec<bool>,
    /// A filtered reversal: the previous bar breached, this one does not.
    pub filtered: Vec<bool>,
    /// An aggressive reversal: breach on both bars, with price confirmation.
    pub aggressive: Vec<bool>,
}

pub(super) fn wvf(series: &Series) -> Wvf {
    let len = series.len();
    let trend = ema(&series.close, TREND_LENGTH);
    let mut raw_highs = vec![false; len];
    for index in 0..len {
        if let Some(trend) = trend[index] {
            raw_highs[index] = series.hlc3[index] < trend;
        }
    }
    let mut highs = raw_highs.clone();
    let mut held = false;
    let mut hold_count = 0_usize;
    for index in 0..len {
        if raw_highs[index] != held {
            hold_count += 1;
            if hold_count < MODE_HOLD {
                highs[index] = held;
            } else {
                held = raw_highs[index];
            }
        } else {
            hold_count = 0;
        }
    }

    let close_options = as_options(&series.close);
    let lowest = rolling_min(&close_options, LOOKBACK);
    let highest = rolling_max(&close_options, LOOKBACK);
    let mut values = vec![None; len];
    for index in 0..len {
        let (Some(lowest), Some(highest)) = (lowest[index], highest[index]) else {
            continue;
        };
        if highs[index] {
            let base = lowest.max(MIN_PRICE);
            values[index] = Some((base - series.high[index]) / base * 100.0);
        } else {
            let base = highest.max(MIN_PRICE);
            values[index] = Some((base - series.low[index]) / base * 100.0);
        }
    }

    let middle = sma_opt(&values, BAND_LENGTH);
    let deviation = stdev(&values, BAND_LENGTH);
    let mut upper = vec![None; len];
    let mut lower = vec![None; len];
    for index in 0..len {
        if let (Some(middle), Some(deviation)) = (middle[index], deviation[index]) {
            upper[index] = Some(middle + BAND_MULTIPLIER * deviation);
            lower[index] = Some(middle - BAND_MULTIPLIER * deviation);
        }
    }
    let percentile = rolling_max(&values, PERCENTILE_LENGTH);

    let mut breach = vec![false; len];
    let mut was_breach = vec![false; len];
    for index in 0..len {
        let Some(value) = values[index] else {
            continue;
        };
        if highs[index] {
            breach[index] = lower[index].is_some_and(|band| value <= band)
                || percentile[index].is_some_and(|band| value >= band * HIGH_MODE_RANGE);
            if index > 0 {
                if let Some(previous) = values[index - 1] {
                    was_breach[index] = lower[index - 1].is_some_and(|band| previous <= band)
                        || percentile[index - 1]
                            .is_some_and(|band| previous >= band * HIGH_MODE_RANGE);
                }
            }
        } else {
            breach[index] = upper[index].is_some_and(|band| value >= band)
                || percentile[index].is_some_and(|band| value >= band * LOW_MODE_RANGE);
            if index > 0 {
                if let Some(previous) = values[index - 1] {
                    was_breach[index] = upper[index - 1].is_some_and(|band| previous >= band)
                        || percentile[index - 1]
                            .is_some_and(|band| previous >= band * LOW_MODE_RANGE);
                }
            }
        }
    }
    let filtered_event = (0..len)
        .map(|index| was_breach[index] && !breach[index])
        .collect::<Vec<_>>();
    let aggressive_event = (0..len)
        .map(|index| was_breach[index] && breach[index])
        .collect::<Vec<_>>();

    let mut long = vec![false; len];
    let mut short = vec![false; len];
    let mut long_aggressive = vec![false; len];
    let mut short_aggressive = vec![false; len];
    for index in 1..len {
        let up_range = series.low[index] > series.low[index - 1]
            && series.close[index] > series.high[index - 1];
        let up_range_aggressive = series.close[index] > series.close[index - 1]
            && series.close[index] > series.open[index - 1];
        let down_range = series.high[index] < series.high[index - 1]
            && series.close[index] < series.low[index - 1];
        let down_range_aggressive = series.close[index] < series.close[index - 1]
            && series.close[index] < series.open[index - 1];
        let momentum_up =
            index >= MOMENTUM_BARS && series.close[index] > series.close[index - MOMENTUM_BARS];
        let momentum_down =
            index >= MOMENTUM_BARS && series.close[index] < series.close[index - MOMENTUM_BARS];
        let structural_low = (index >= LONG_LOOKBACK
            && series.close[index] < series.close[index - LONG_LOOKBACK])
            || (index >= MEDIUM_LOOKBACK
                && series.close[index] < series.close[index - MEDIUM_LOOKBACK]);
        let structural_high = (index >= LONG_LOOKBACK
            && series.close[index] > series.close[index - LONG_LOOKBACK])
            || (index >= MEDIUM_LOOKBACK
                && series.close[index] > series.close[index - MEDIUM_LOOKBACK]);
        long[index] =
            !highs[index] && up_range && momentum_up && structural_low && filtered_event[index];
        short[index] =
            highs[index] && down_range && momentum_down && structural_high && filtered_event[index];
        long_aggressive[index] = !highs[index]
            && up_range_aggressive
            && momentum_up
            && structural_low
            && aggressive_event[index];
        short_aggressive[index] = highs[index]
            && down_range_aggressive
            && momentum_down
            && structural_high
            && aggressive_event[index];
    }

    Wvf {
        values,
        highs,
        filtered: (0..len).map(|index| long[index] || short[index]).collect(),
        aggressive: (0..len)
            .map(|index| long_aggressive[index] || short_aggressive[index])
            .collect(),
    }
}

pub(crate) fn compute(series: &Series) -> Output {
    let result = wvf(series);
    let values = result
        .values
        .iter()
        .enumerate()
        .map(|(index, value)| value.map(|value| if result.highs[index] { -value } else { value }))
        .collect();
    let histogram = LineValues {
        role: LineRole::Histogram,
        values,
        style: LineStyle::Plot(PlotStyle::Histogram),
        color: PlotColor::Theme,
        width: Some(3.0),
        location: MarkerLocation::default(),
    };
    Output {
        pane: Pane::Separate,
        range: None,
        lines: vec![histogram],
        fills: Vec::new(),
        objects: ScriptObjects::default(),
    }
}
