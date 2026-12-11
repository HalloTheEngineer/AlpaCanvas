//! Series functions used by the script evaluator.

use crate::Series;
use alpa_domain::Bar;
use rust_decimal::prelude::ToPrimitive;
use std::collections::VecDeque;

pub(crate) fn sma(source: &[Option<f64>], period: usize) -> Series {
    rolling(source, period, false)
}

pub(crate) fn sum(source: &[Option<f64>], period: usize) -> Series {
    rolling(source, period, true)
}

fn rolling(source: &[Option<f64>], period: usize, total: bool) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    let mut window = VecDeque::with_capacity(period);
    let mut value_sum = 0.0;
    let mut count = 0usize;
    for value in source {
        window.push_back(*value);
        if let Some(value) = value {
            if value.is_finite() {
                value_sum += value;
                count += 1;
            }
        }
        if window.len() > period {
            if let Some(Some(value)) = window.pop_front() {
                value_sum -= value;
                count -= 1;
            }
        }
        if window.len() == period && count == period {
            output.push(finite(Some(if total {
                value_sum
            } else {
                value_sum / period as f64
            })));
        } else {
            output.push(None);
        }
    }
    output
}

pub(crate) fn ema(source: &[Option<f64>], period: usize) -> Series {
    exponential(source, period, 2.0 / (period as f64 + 1.0))
}

pub(crate) fn rma(source: &[Option<f64>], period: usize) -> Series {
    exponential(source, period, 1.0 / period as f64)
}

fn exponential(source: &[Option<f64>], period: usize, alpha: f64) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    let mut seed = 0.0;
    let mut seed_count = 0usize;
    let mut current: Option<f64> = None;
    for value in source {
        let Some(value) = value.filter(|value| value.is_finite()) else {
            output.push(None);
            if current.is_none() {
                seed = 0.0;
                seed_count = 0;
            }
            continue;
        };
        if let Some(previous) = current {
            let next = alpha * value + (1.0 - alpha) * previous;
            current = Some(next);
            output.push(finite(Some(next)));
        } else {
            seed += value;
            seed_count += 1;
            if seed_count >= period {
                let seeded = seed / period as f64;
                current = Some(seeded);
                output.push(finite(Some(seeded)));
            } else {
                output.push(None);
            }
        }
    }
    output
}

pub(crate) fn wma(source: &[Option<f64>], period: usize) -> Series {
    let period = period.max(1);
    let weight_sum = (period * (period + 1)) as f64 / 2.0;
    let mut output = Vec::with_capacity(source.len());
    let mut window = VecDeque::with_capacity(period);
    for value in source {
        window.push_back(*value);
        if window.len() > period {
            window.pop_front();
        }
        if window.len() < period || window.iter().any(Option::is_none) {
            output.push(None);
            continue;
        }
        let weighted = window
            .iter()
            .enumerate()
            .map(|(index, value)| value.unwrap_or(0.0) * (index + 1) as f64)
            .sum::<f64>();
        output.push(finite(Some(weighted / weight_sum)));
    }
    output
}

pub(crate) fn rsi(source: &[Option<f64>], period: usize) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    let mut previous: Option<f64> = None;
    let mut changes = 0usize;
    let mut seed_gain = 0.0;
    let mut seed_loss = 0.0;
    let mut average_gain: Option<f64> = None;
    let mut average_loss: Option<f64> = None;
    for value in source {
        let Some(value) = value.filter(|value| value.is_finite()) else {
            output.push(None);
            previous = None;
            if average_gain.is_none() {
                changes = 0;
                seed_gain = 0.0;
                seed_loss = 0.0;
            }
            continue;
        };
        let Some(prior) = previous else {
            previous = Some(value);
            output.push(None);
            continue;
        };
        previous = Some(value);
        let change = value - prior;
        let gain = change.max(0.0);
        let loss = (-change).max(0.0);
        if let (Some(gain_average), Some(loss_average)) = (average_gain, average_loss) {
            let next_gain = (gain_average * (period - 1) as f64 + gain) / period as f64;
            let next_loss = (loss_average * (period - 1) as f64 + loss) / period as f64;
            average_gain = Some(next_gain);
            average_loss = Some(next_loss);
            output.push(finite(Some(rsi_value(next_gain, next_loss))));
        } else {
            seed_gain += gain;
            seed_loss += loss;
            changes += 1;
            if changes >= period {
                let gain_average = seed_gain / period as f64;
                let loss_average = seed_loss / period as f64;
                average_gain = Some(gain_average);
                average_loss = Some(loss_average);
                output.push(finite(Some(rsi_value(gain_average, loss_average))));
            } else {
                output.push(None);
            }
        }
    }
    output
}

fn rsi_value(gain: f64, loss: f64) -> f64 {
    if loss == 0.0 {
        if gain == 0.0 {
            50.0
        } else {
            100.0
        }
    } else {
        100.0 - 100.0 / (1.0 + gain / loss)
    }
}

/// True range for every bar: high - low, extended by the previous close.
/// The first bar has no previous close, so it is `na`.
pub(crate) fn true_range(bars: &[Bar]) -> Series {
    let mut output = Vec::with_capacity(bars.len());
    let mut previous_close: Option<f64> = None;
    for bar in bars {
        let (Some(high), Some(low), Some(close)) =
            (decimal(bar.high), decimal(bar.low), decimal(bar.close))
        else {
            output.push(None);
            continue;
        };
        match previous_close {
            None => output.push(None),
            Some(prior) => {
                let value = (high - low)
                    .max((high - prior).abs())
                    .max((low - prior).abs());
                output.push(finite(Some(value)));
            }
        }
        previous_close = Some(close);
    }
    output
}

pub(crate) fn atr(bars: &[Bar], period: usize) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(bars.len());
    let mut previous_close: Option<f64> = None;
    let mut changes = 0usize;
    let mut seed = 0.0;
    let mut value: Option<f64> = None;
    for bar in bars {
        let (Some(high), Some(low), Some(close)) =
            (decimal(bar.high), decimal(bar.low), decimal(bar.close))
        else {
            output.push(None);
            continue;
        };
        let Some(prior) = previous_close else {
            previous_close = Some(close);
            output.push(None);
            continue;
        };
        previous_close = Some(close);
        let true_range = (high - low)
            .max((high - prior).abs())
            .max((low - prior).abs());
        if let Some(current) = value {
            let next = (current * (period - 1) as f64 + true_range) / period as f64;
            value = Some(next);
            output.push(finite(Some(next)));
        } else {
            seed += true_range;
            changes += 1;
            if changes >= period {
                let seeded = seed / period as f64;
                value = Some(seeded);
                output.push(finite(Some(seeded)));
            } else {
                output.push(None);
            }
        }
    }
    output
}

pub(crate) fn highest(source: &[Option<f64>], period: usize) -> Series {
    extremum(source, period, true)
}

pub(crate) fn lowest(source: &[Option<f64>], period: usize) -> Series {
    extremum(source, period, false)
}

fn extremum(source: &[Option<f64>], period: usize, high: bool) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    let mut window: VecDeque<(usize, f64)> = VecDeque::new();
    let mut last_none: Option<usize> = None;
    for (index, value) in source.iter().enumerate() {
        let Some(value) = value.filter(|value| value.is_finite()) else {
            last_none = Some(index);
            window.clear();
            output.push(None);
            continue;
        };
        while let Some((_, back)) = window.back().copied() {
            if (high && back <= value) || (!high && back >= value) {
                window.pop_back();
            } else {
                break;
            }
        }
        window.push_back((index, value));
        while let Some((front, _)) = window.front().copied() {
            if front + period <= index {
                window.pop_front();
            } else {
                break;
            }
        }
        let window_start = index.saturating_add(1).saturating_sub(period);
        let blocked = last_none.is_some_and(|none| none >= window_start);
        if index + 1 >= period && !blocked {
            output.push(window.front().map(|(_, value)| *value));
        } else {
            output.push(None);
        }
    }
    output
}

pub(crate) fn change(source: &[Option<f64>], period: usize) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    for index in 0..source.len() {
        if index < period {
            output.push(None);
            continue;
        }
        output.push(match (source[index], source[index - period]) {
            (Some(current), Some(previous)) => finite(Some(current - previous)),
            _ => None,
        });
    }
    output
}

pub(crate) fn crossover(left: &[Option<f64>], right: &[Option<f64>]) -> Series {
    cross(left, right, true)
}

pub(crate) fn crossunder(left: &[Option<f64>], right: &[Option<f64>]) -> Series {
    cross(left, right, false)
}

fn cross(left: &[Option<f64>], right: &[Option<f64>], over: bool) -> Series {
    let length = left.len().min(right.len());
    let mut output = Vec::with_capacity(left.len());
    for index in 0..length {
        if index == 0 {
            output.push(None);
            continue;
        }
        output.push(
            match (left[index], right[index], left[index - 1], right[index - 1]) {
                (Some(left_now), Some(right_now), Some(left_prior), Some(right_prior)) => {
                    let crossed = if over {
                        left_now > right_now && left_prior <= right_prior
                    } else {
                        left_now < right_now && left_prior >= right_prior
                    };
                    Some(if crossed { 1.0 } else { 0.0 })
                }
                _ => None,
            },
        );
    }
    while output.len() < left.len() {
        output.push(None);
    }
    output
}

pub(crate) fn nz(source: &[Option<f64>], replacement: &[Option<f64>]) -> Series {
    source
        .iter()
        .enumerate()
        .map(|(index, value)| value.or_else(|| replacement.get(index).copied().flatten()))
        .collect()
}

pub(crate) fn na(source: &[Option<f64>]) -> Series {
    source
        .iter()
        .map(|value| Some(if value.is_some() { 0.0 } else { 1.0 }))
        .collect()
}

pub(crate) fn map_unary(source: &[Option<f64>], function: impl Fn(f64) -> f64) -> Series {
    source
        .iter()
        .map(|value| value.and_then(|value| finite(Some(function(value)))))
        .collect()
}

pub(crate) fn map_binary(
    left: &[Option<f64>],
    right: &[Option<f64>],
    function: impl Fn(f64, f64) -> f64,
) -> Series {
    left.iter()
        .zip(right)
        .map(|(left, right)| match (left, right) {
            (Some(left), Some(right)) => finite(Some(function(*left, *right))),
            _ => None,
        })
        .collect()
}

pub(crate) fn stdev(source: &[Option<f64>], period: usize) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    let mut window: VecDeque<f64> = VecDeque::with_capacity(period);
    let mut total = 0.0;
    let mut total_squared = 0.0;
    for value in source {
        match value.filter(|value| value.is_finite()) {
            Some(value) => {
                window.push_back(value);
                total += value;
                total_squared += value * value;
                if window.len() > period {
                    if let Some(old) = window.pop_front() {
                        total -= old;
                        total_squared -= old * old;
                    }
                }
            }
            None => {
                window.clear();
                total = 0.0;
                total_squared = 0.0;
            }
        }
        if window.len() == period {
            let mean = total / period as f64;
            let variance = (total_squared / period as f64 - mean * mean).max(0.0);
            output.push(finite(Some(variance.sqrt())));
        } else {
            output.push(None);
        }
    }
    output
}

pub(crate) fn barssince(condition: &[Option<f64>]) -> Series {
    let mut output = Vec::with_capacity(condition.len());
    let mut since: Option<usize> = None;
    for value in condition {
        if value.is_some_and(|value| value > 0.0) {
            since = Some(0);
            output.push(Some(0.0));
        } else if let Some(count) = since {
            let next = count + 1;
            since = Some(next);
            output.push(Some(next as f64));
        } else {
            output.push(None);
        }
    }
    output
}

pub(crate) fn valuewhen(
    condition: &[Option<f64>],
    source: &[Option<f64>],
    occurrence: usize,
) -> Series {
    let length = condition.len().min(source.len());
    let mut output = Vec::with_capacity(condition.len());
    let mut history: VecDeque<Option<f64>> = VecDeque::with_capacity(occurrence + 1);
    for index in 0..length {
        if condition[index].is_some_and(|value| value > 0.0) {
            history.push_front(source[index].filter(|value| value.is_finite()));
            if history.len() > occurrence + 1 {
                history.pop_back();
            }
        }
        output.push(history.get(occurrence).copied().flatten());
    }
    while output.len() < condition.len() {
        output.push(None);
    }
    output
}

pub(crate) fn rising(source: &[Option<f64>], period: usize) -> Series {
    direction(source, period, true)
}

pub(crate) fn falling(source: &[Option<f64>], period: usize) -> Series {
    direction(source, period, false)
}

fn direction(source: &[Option<f64>], period: usize, rising: bool) -> Series {
    let period = period.max(1);
    let mut output = Vec::with_capacity(source.len());
    for index in 0..source.len() {
        if index < period {
            output.push(Some(0.0));
            continue;
        }
        output.push(match (source[index], source[index - period]) {
            (Some(current), Some(previous)) => {
                let is_direction = if rising {
                    current > previous
                } else {
                    current < previous
                };
                Some(if is_direction { 1.0 } else { 0.0 })
            }
            _ => Some(0.0),
        });
    }
    output
}

pub(crate) fn decimal(value: rust_decimal::Decimal) -> Option<f64> {
    value.to_f64().filter(|value| value.is_finite())
}

pub(crate) fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite())
}
