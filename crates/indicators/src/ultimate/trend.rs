//! Trend bias, candlestick entry triggers, quality legs, and the MTF gate.

use super::series::{ema, rsi, sma, Series};
use alpa_domain::Bar;

const BIAS_PERIOD: usize = 200;
const DIVERGENCE_RSI: usize = 14;
const DIVERGENCE_LEFT: usize = 3;
const DIVERGENCE_RIGHT: usize = 3;
const DIVERGENCE_WINDOW: usize = 5;
const STRETCH_RSI: usize = 2;
const STRETCH_LONG: f64 = 10.0;
const STRETCH_SHORT: f64 = 90.0;
const VOLUME_LENGTH: usize = 20;
const VOLUME_CAP: f64 = 2.0;
const MIN_VOLUME: f64 = 1e-10;
const HTF_SECONDS: i64 = 240 * 60;

pub(super) struct Entry {
    pub bull: Vec<bool>,
    pub bear: Vec<bool>,
    pub quality_long: Vec<bool>,
    pub quality_short: Vec<bool>,
}

pub(super) fn bias(series: &Series) -> Vec<Option<f64>> {
    ema(&series.close, BIAS_PERIOD)
}

fn pivot_low(source: &[Option<f64>], center: usize, left: usize, right: usize) -> Option<f64> {
    let value = source.get(center).copied().flatten()?;
    let start = center.checked_sub(left)?;
    let end = center.checked_add(right)?;
    if end >= source.len() {
        return None;
    }
    for (index, point) in source[start..=end].iter().enumerate() {
        if start + index == center {
            continue;
        }
        let other = (*point)?;
        if other <= value {
            return None;
        }
    }
    Some(value)
}

fn pivot_high(source: &[Option<f64>], center: usize, left: usize, right: usize) -> Option<f64> {
    let value = source.get(center).copied().flatten()?;
    let start = center.checked_sub(left)?;
    let end = center.checked_add(right)?;
    if end >= source.len() {
        return None;
    }
    for (index, point) in source[start..=end].iter().enumerate() {
        if start + index == center {
            continue;
        }
        let other = (*point)?;
        if other >= value {
            return None;
        }
    }
    Some(value)
}

pub(super) fn entry(series: &Series) -> Entry {
    let len = series.len();
    let rsi_divergence = rsi(&series.close, DIVERGENCE_RSI);
    let rsi_stretch = rsi(&series.close, STRETCH_RSI);
    let volume_average = sma(&series.volume, VOLUME_LENGTH);
    let mut previous_low: Option<(f64, f64)> = None;
    let mut previous_high: Option<(f64, f64)> = None;
    let mut bull_divergence_at: Option<usize> = None;
    let mut bear_divergence_at: Option<usize> = None;
    let mut quality_long = vec![false; len];
    let mut quality_short = vec![false; len];
    for index in 0..len {
        if index >= DIVERGENCE_RIGHT {
            let center = index - DIVERGENCE_RIGHT;
            if center >= DIVERGENCE_LEFT {
                if let Some(value) =
                    pivot_low(&rsi_divergence, center, DIVERGENCE_LEFT, DIVERGENCE_RIGHT)
                {
                    let current = (series.low[center], value);
                    if let Some((price, rsi)) = previous_low {
                        if current.0 < price && current.1 > rsi {
                            bull_divergence_at = Some(index);
                        }
                    }
                    previous_low = Some(current);
                }
                if let Some(value) =
                    pivot_high(&rsi_divergence, center, DIVERGENCE_LEFT, DIVERGENCE_RIGHT)
                {
                    let current = (series.high[center], value);
                    if let Some((price, rsi)) = previous_high {
                        if current.0 > price && current.1 < rsi {
                            bear_divergence_at = Some(index);
                        }
                    }
                    previous_high = Some(current);
                }
            }
        }
        let bull_fresh = bull_divergence_at.is_some_and(|at| index - at <= DIVERGENCE_WINDOW);
        let bear_fresh = bear_divergence_at.is_some_and(|at| index - at <= DIVERGENCE_WINDOW);
        let dip_long = rsi_stretch[index].is_some_and(|value| value <= STRETCH_LONG);
        let dip_short = rsi_stretch[index].is_some_and(|value| value >= STRETCH_SHORT);
        let capped = volume_average[index]
            .is_some_and(|average| series.volume[index] / average.max(MIN_VOLUME) >= VOLUME_CAP);
        quality_long[index] = bull_fresh && dip_long && !capped;
        quality_short[index] = bear_fresh && dip_short && !capped;
    }

    let mut bull = vec![false; len];
    let mut bear = vec![false; len];
    for index in 1..len {
        let previous_bear = series.close[index - 1] < series.open[index - 1];
        let previous_bull = series.close[index - 1] > series.open[index - 1];
        let engulf_up = previous_bear
            && series.close[index] > series.open[index]
            && series.open[index] <= series.close[index - 1]
            && series.close[index] >= series.open[index - 1]
            && series.close[index] > series.close[index - 1];
        let engulf_down = previous_bull
            && series.close[index] < series.open[index]
            && series.open[index] >= series.close[index - 1]
            && series.close[index] <= series.open[index - 1]
            && series.close[index] < series.close[index - 1];
        let body = (series.close[index] - series.open[index]).abs();
        let lower_wick = series.open[index].min(series.close[index]) - series.low[index];
        let upper_wick = series.high[index] - series.open[index].max(series.close[index]);
        let range = series.high[index] - series.low[index];
        let hammer = range > 0.0 && lower_wick >= 2.0 * body && upper_wick <= body;
        let shooting_star = range > 0.0 && upper_wick >= 2.0 * body && lower_wick <= body;
        bull[index] = engulf_up || hammer;
        bear[index] = engulf_down || shooting_star;
    }
    Entry {
        bull,
        bear,
        quality_long,
        quality_short,
    }
}

fn median_spacing_seconds(bars: &[Bar]) -> i64 {
    let mut gaps = bars
        .windows(2)
        .map(|window| (window[1].time - window[0].time).num_seconds().max(0))
        .filter(|gap| *gap > 0)
        .collect::<Vec<_>>();
    if gaps.is_empty() {
        return 0;
    }
    gaps.sort_unstable();
    gaps[gaps.len() / 2]
}

/// A 4-hour higher-timeframe gate using the bars already loaded.
///
/// On charts at or above four hours the gate is neutral: resampling cannot
/// produce a higher timeframe, and blocking every Strict entry would be
/// worse than skipping the leg.
pub(super) fn mtf_gate(series: &Series, bars: &[Bar]) -> (Vec<bool>, Vec<bool>) {
    let len = series.len();
    if len < 2 || median_spacing_seconds(bars) >= HTF_SECONDS {
        return (vec![true; len], vec![true; len]);
    }
    let buckets = bars
        .iter()
        .map(|bar| bar.time.timestamp().div_euclid(HTF_SECONDS))
        .collect::<Vec<_>>();
    let mut starts = Vec::new();
    let mut closes = Vec::new();
    for (index, bucket) in buckets.iter().enumerate() {
        if starts.last() != Some(bucket) {
            starts.push(*bucket);
            closes.push(series.close[index]);
        } else if let Some(last) = closes.last_mut() {
            *last = series.close[index];
        }
    }
    let averages = ema(&closes, BIAS_PERIOD);
    let mut bull = vec![false; len];
    let mut bear = vec![false; len];
    for index in 0..len {
        let Ok(position) = starts.binary_search(&buckets[index]) else {
            continue;
        };
        if position == 0 {
            continue;
        }
        let close = closes[position - 1];
        let Some(average) = averages[position - 1] else {
            continue;
        };
        bull[index] = close > average;
        bear[index] = close < average;
    }
    (bull, bear)
}
