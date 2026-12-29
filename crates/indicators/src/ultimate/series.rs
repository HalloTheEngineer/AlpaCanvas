//! Series extraction and the small math kit shared by the Ultimate modules.
//!
//! Every helper mirrors the Pine function it replaces: SMA and EMA seed from
//! the first full window, RMA uses Wilder smoothing, and stdev is the
//! population deviation that ta.stdev returns by default.

use crate::calc::{
    FillValues, LineRole, LineStyle, LineValues, MarkerLocation, PlotColor, PlotStyle, ShapeStyle,
};
use alpa_domain::Bar;
use rust_decimal::prelude::ToPrimitive;
use std::collections::VecDeque;

pub(super) struct Series {
    pub close: Vec<f64>,
    pub high: Vec<f64>,
    pub low: Vec<f64>,
    pub open: Vec<f64>,
    pub hlc3: Vec<f64>,
    pub volume: Vec<f64>,
}

impl Series {
    pub(super) fn new(bars: &[Bar]) -> Self {
        let close = bars.iter().map(|bar| number(bar.close)).collect::<Vec<_>>();
        let high = bars.iter().map(|bar| number(bar.high)).collect::<Vec<_>>();
        let low = bars.iter().map(|bar| number(bar.low)).collect::<Vec<_>>();
        let open = bars.iter().map(|bar| number(bar.open)).collect::<Vec<_>>();
        let volume = bars.iter().map(|bar| bar.volume as f64).collect::<Vec<_>>();
        let hlc3 = (0..bars.len())
            .map(|index| (high[index] + low[index] + close[index]) / 3.0)
            .collect();
        Self {
            close,
            high,
            low,
            open,
            hlc3,
            volume,
        }
    }

    pub(super) fn len(&self) -> usize {
        self.close.len()
    }

    pub(super) fn ohlc4(&self) -> Vec<Option<f64>> {
        (0..self.len())
            .map(|index| {
                Some(
                    (self.open[index] + self.high[index] + self.low[index] + self.close[index])
                        / 4.0,
                )
            })
            .collect()
    }
}

pub(super) fn number(value: rust_decimal::Decimal) -> f64 {
    value.to_f64().unwrap_or(f64::NAN)
}

pub(super) fn as_options(source: &[f64]) -> Vec<Option<f64>> {
    source.iter().map(|value| Some(*value)).collect()
}

pub(super) fn sma(source: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = Vec::with_capacity(source.len());
    let mut window = VecDeque::with_capacity(period);
    let mut sum = 0.0;
    for &point in source {
        window.push_back(point);
        sum += point;
        if window.len() > period {
            if let Some(value) = window.pop_front() {
                sum -= value;
            }
        }
        let ready = window.len() == period && window.iter().all(|value| value.is_finite());
        out.push(ready.then_some(sum / period as f64));
    }
    out
}

pub(super) fn sma_opt(source: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = Vec::with_capacity(source.len());
    let mut window = VecDeque::with_capacity(period);
    let mut sum = 0.0;
    for point in source {
        window.push_back(*point);
        if let Some(value) = point {
            sum += value;
        }
        if window.len() > period {
            if let Some(Some(value)) = window.pop_front() {
                sum -= value;
            }
        }
        let ready = window.len() == period && window.iter().all(Option::is_some);
        out.push(ready.then_some(sum / period as f64));
    }
    out
}

pub(super) fn ema(source: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let alpha = 2.0 / (period as f64 + 1.0);
    let mut out = Vec::with_capacity(source.len());
    let mut seed = Vec::with_capacity(period);
    let mut value: Option<f64> = None;
    for &point in source {
        if !point.is_finite() {
            out.push(None);
            continue;
        }
        if let Some(previous) = value {
            let next = alpha * point + (1.0 - alpha) * previous;
            value = Some(next);
            out.push(Some(next));
        } else {
            seed.push(point);
            if seed.len() >= period {
                let seeded = seed.iter().sum::<f64>() / period as f64;
                value = Some(seeded);
                out.push(Some(seeded));
            } else {
                out.push(None);
            }
        }
    }
    out
}

pub(super) fn rma(source: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = Vec::with_capacity(source.len());
    let mut seed = Vec::with_capacity(period);
    let mut value: Option<f64> = None;
    for &point in source {
        if !point.is_finite() {
            out.push(None);
            continue;
        }
        if let Some(previous) = value {
            let next = (previous * (period as f64 - 1.0) + point) / period as f64;
            value = Some(next);
            out.push(Some(next));
        } else {
            seed.push(point);
            if seed.len() >= period {
                let seeded = seed.iter().sum::<f64>() / period as f64;
                value = Some(seeded);
                out.push(Some(seeded));
            } else {
                out.push(None);
            }
        }
    }
    out
}

pub(super) fn rsi(source: &[f64], period: usize) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = Vec::with_capacity(source.len());
    let mut previous: Option<f64> = None;
    let mut changes = 0;
    let mut seed_gain = 0.0;
    let mut seed_loss = 0.0;
    let mut average_gain: Option<f64> = None;
    let mut average_loss: Option<f64> = None;
    for &point in source {
        let Some(prior) = previous else {
            previous = Some(point);
            out.push(None);
            continue;
        };
        previous = Some(point);
        let change = point - prior;
        let gain = change.max(0.0);
        let loss = (-change).max(0.0);
        if average_gain.is_none() {
            seed_gain += gain;
            seed_loss += loss;
            changes += 1;
            if changes < period {
                out.push(None);
                continue;
            }
            average_gain = Some(seed_gain / period as f64);
            average_loss = Some(seed_loss / period as f64);
        } else {
            let period = period as f64;
            let gain = (average_gain.unwrap_or(0.0) * (period - 1.0) + gain) / period;
            let loss = (average_loss.unwrap_or(0.0) * (period - 1.0) + loss) / period;
            average_gain = Some(gain);
            average_loss = Some(loss);
        }
        let gain = average_gain.unwrap_or(0.0);
        let loss = average_loss.unwrap_or(0.0);
        let value = if loss <= f64::EPSILON {
            if gain <= f64::EPSILON {
                50.0
            } else {
                100.0
            }
        } else {
            100.0 - 100.0 / (1.0 + gain / loss)
        };
        out.push(Some(value));
    }
    out
}

fn rolling(source: &[Option<f64>], period: usize, max: bool) -> Vec<Option<f64>> {
    let period = period.max(1);
    let mut out = Vec::with_capacity(source.len());
    let mut window = VecDeque::with_capacity(period);
    for point in source {
        window.push_back(*point);
        if window.len() > period {
            window.pop_front();
        }
        let ready = window.len() == period && window.iter().all(Option::is_some);
        out.push(ready.then(|| {
            window
                .iter()
                .flatten()
                .copied()
                .reduce(if max { f64::max } else { f64::min })
                .unwrap_or(0.0)
        }));
    }
    out
}

pub(super) fn rolling_max(source: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    rolling(source, period, true)
}

pub(super) fn rolling_min(source: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    rolling(source, period, false)
}

pub(super) fn stdev(source: &[Option<f64>], period: usize) -> Vec<Option<f64>> {
    let means = sma_opt(source, period);
    let period = period.max(1);
    (0..source.len())
        .map(|index| {
            let mean = means[index]?;
            if index + 1 < period {
                return None;
            }
            let start = index + 1 - period;
            let window = &source[start..=index];
            if window.iter().any(Option::is_none) {
                return None;
            }
            let variance = window
                .iter()
                .flatten()
                .map(|value| (value - mean).powi(2))
                .sum::<f64>()
                / period as f64;
            Some(variance.sqrt())
        })
        .collect()
}

pub(super) fn true_ranges(series: &Series) -> Vec<f64> {
    (0..series.len())
        .map(|index| {
            let previous = if index == 0 {
                series.close[index]
            } else {
                series.close[index - 1]
            };
            (series.high[index] - series.low[index])
                .max((series.high[index] - previous).abs())
                .max((series.low[index] - previous).abs())
        })
        .collect()
}

pub(super) fn shifted(source: &[Option<f64>], offset: isize) -> Vec<Option<f64>> {
    let mut out = vec![None; source.len()];
    for (index, value) in source.iter().enumerate() {
        let target = index as isize + offset;
        if target >= 0 && (target as usize) < out.len() {
            out[target as usize] = *value;
        }
    }
    out
}

pub(super) fn cross_up(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<bool> {
    let mut out = vec![false; a.len().min(b.len())];
    for index in 1..out.len() {
        if let (Some(a0), Some(b0), Some(a1), Some(b1)) =
            (a[index - 1], b[index - 1], a[index], b[index])
        {
            out[index] = a0 <= b0 && a1 > b1;
        }
    }
    out
}

pub(super) fn cross_down(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<bool> {
    let mut out = vec![false; a.len().min(b.len())];
    for index in 1..out.len() {
        if let (Some(a0), Some(b0), Some(a1), Some(b1)) =
            (a[index - 1], b[index - 1], a[index], b[index])
        {
            out[index] = a0 >= b0 && a1 < b1;
        }
    }
    out
}

pub(super) fn line(role: u8, values: Vec<Option<f64>>, color: PlotColor, width: f64) -> LineValues {
    LineValues {
        role: LineRole::Plot(role),
        values,
        style: LineStyle::Plot(PlotStyle::Line),
        color,
        width: Some(width),
        location: MarkerLocation::default(),
    }
}

pub(super) fn shape(
    role: u8,
    signal: &[bool],
    color: PlotColor,
    style: ShapeStyle,
    location: MarkerLocation,
) -> LineValues {
    LineValues {
        role: LineRole::Shape(role),
        values: signal.iter().map(|set| set.then_some(1.0)).collect(),
        style: LineStyle::Shape(style),
        color,
        width: None,
        location,
    }
}

pub(super) fn fill(
    upper: Vec<Option<f64>>,
    lower: Vec<Option<f64>>,
    color: PlotColor,
) -> FillValues {
    FillValues {
        upper,
        lower,
        color,
    }
}
