//! Incremental state for stateful technical builtins.

use crate::builtins::{decimal, finite};
use alpa_domain::Bar;
use std::collections::VecDeque;

pub(crate) enum BuiltinState {
    Rolling {
        period: usize,
        window: VecDeque<Option<f64>>,
        sum: f64,
        count: usize,
        total: bool,
    },
    Exponential {
        period: usize,
        alpha: f64,
        seed: f64,
        count: usize,
        current: Option<f64>,
    },
    Wma {
        period: usize,
        window: VecDeque<Option<f64>>,
    },
    Rsi {
        period: usize,
        previous: Option<f64>,
        changes: usize,
        seed_gain: f64,
        seed_loss: f64,
        average_gain: Option<f64>,
        average_loss: Option<f64>,
    },
    Extremum {
        period: usize,
        window: VecDeque<(usize, f64)>,
        last_none: Option<usize>,
        high: bool,
        index: usize,
    },
    Change {
        period: usize,
        history: VecDeque<Option<f64>>,
    },
    Stdev {
        period: usize,
        window: VecDeque<f64>,
        total: f64,
        total_squared: f64,
    },
    Barssince {
        since: Option<usize>,
    },
    Valuewhen {
        occurrence: usize,
        history: VecDeque<Option<f64>>,
    },
    Direction {
        period: usize,
        history: VecDeque<Option<f64>>,
        rising: bool,
    },
    Cross {
        over: bool,
        previous: Option<(Option<f64>, Option<f64>)>,
    },
    Atr {
        period: usize,
        previous_close: Option<f64>,
        changes: usize,
        seed: f64,
        value: Option<f64>,
    },
    Tr {
        previous_close: Option<f64>,
    },
}

impl BuiltinState {
    pub(crate) fn rolling(period: usize, total: bool) -> Self {
        Self::Rolling {
            period: period.max(1),
            window: VecDeque::with_capacity(period),
            sum: 0.0,
            count: 0,
            total,
        }
    }

    pub(crate) fn exponential(period: usize, alpha: f64) -> Self {
        Self::Exponential {
            period: period.max(1),
            alpha,
            seed: 0.0,
            count: 0,
            current: None,
        }
    }

    pub(crate) fn wma(period: usize) -> Self {
        Self::Wma {
            period: period.max(1),
            window: VecDeque::with_capacity(period),
        }
    }

    pub(crate) fn rsi(period: usize) -> Self {
        Self::Rsi {
            period: period.max(1),
            previous: None,
            changes: 0,
            seed_gain: 0.0,
            seed_loss: 0.0,
            average_gain: None,
            average_loss: None,
        }
    }

    pub(crate) fn extremum(period: usize, high: bool) -> Self {
        Self::Extremum {
            period: period.max(1),
            window: VecDeque::with_capacity(period),
            last_none: None,
            high,
            index: 0,
        }
    }

    pub(crate) fn change(period: usize) -> Self {
        Self::Change {
            period: period.max(1),
            history: VecDeque::with_capacity(period + 1),
        }
    }

    pub(crate) fn stdev(period: usize) -> Self {
        Self::Stdev {
            period: period.max(1),
            window: VecDeque::with_capacity(period),
            total: 0.0,
            total_squared: 0.0,
        }
    }

    pub(crate) fn barssince() -> Self {
        Self::Barssince { since: None }
    }

    pub(crate) fn valuewhen(occurrence: usize) -> Self {
        Self::Valuewhen {
            occurrence,
            history: VecDeque::with_capacity(occurrence + 1),
        }
    }

    pub(crate) fn direction(period: usize, rising: bool) -> Self {
        Self::Direction {
            period: period.max(1),
            history: VecDeque::with_capacity(period + 1),
            rising,
        }
    }

    pub(crate) fn cross(over: bool) -> Self {
        Self::Cross {
            over,
            previous: None,
        }
    }

    pub(crate) fn atr(period: usize) -> Self {
        Self::Atr {
            period: period.max(1),
            previous_close: None,
            changes: 0,
            seed: 0.0,
            value: None,
        }
    }

    pub(crate) fn tr() -> Self {
        Self::Tr {
            previous_close: None,
        }
    }

    pub(crate) fn period(&self) -> Option<usize> {
        match self {
            Self::Rolling { period, .. }
            | Self::Exponential { period, .. }
            | Self::Wma { period, .. }
            | Self::Rsi { period, .. }
            | Self::Extremum { period, .. }
            | Self::Change { period, .. }
            | Self::Stdev { period, .. }
            | Self::Direction { period, .. }
            | Self::Atr { period, .. } => Some(*period),
            Self::Valuewhen { occurrence, .. } => Some(*occurrence),
            Self::Barssince { .. } | Self::Cross { .. } | Self::Tr { .. } => None,
        }
    }

    pub(crate) fn step(
        &mut self,
        bar: &Bar,
        first: Option<f64>,
        second: Option<f64>,
    ) -> Option<f64> {
        let first = finite(first);
        let second = finite(second);
        match self {
            Self::Rolling {
                period,
                window,
                sum,
                count,
                total,
            } => {
                window.push_back(first);
                if let Some(value) = first {
                    *sum += value;
                    *count += 1;
                }
                if window.len() > *period {
                    if let Some(Some(value)) = window.pop_front() {
                        *sum -= value;
                        *count -= 1;
                    }
                }
                if window.len() == *period && *count == *period {
                    finite(Some(if *total { *sum } else { *sum / *period as f64 }))
                } else {
                    None
                }
            }
            Self::Exponential {
                period,
                alpha,
                seed,
                count,
                current,
            } => match first {
                None => {
                    if current.is_none() {
                        *seed = 0.0;
                        *count = 0;
                    }
                    None
                }
                Some(value) => {
                    if let Some(previous) = *current {
                        let next = *alpha * value + (1.0 - *alpha) * previous;
                        *current = Some(next);
                        finite(Some(next))
                    } else {
                        *seed += value;
                        *count += 1;
                        if *count >= *period {
                            let seeded = *seed / *period as f64;
                            *current = Some(seeded);
                            finite(Some(seeded))
                        } else {
                            None
                        }
                    }
                }
            },
            Self::Wma { period, window } => {
                window.push_back(first);
                if window.len() > *period {
                    window.pop_front();
                }
                if window.len() < *period || window.iter().any(Option::is_none) {
                    return None;
                }
                let weighted = window
                    .iter()
                    .enumerate()
                    .map(|(index, value)| value.unwrap_or(0.0) * (index + 1) as f64)
                    .sum::<f64>();
                let weight_sum = (*period * (*period + 1)) as f64 / 2.0;
                finite(Some(weighted / weight_sum))
            }
            Self::Rsi {
                period,
                previous,
                changes,
                seed_gain,
                seed_loss,
                average_gain,
                average_loss,
            } => {
                let Some(value) = first else {
                    *previous = None;
                    if average_gain.is_none() {
                        *changes = 0;
                        *seed_gain = 0.0;
                        *seed_loss = 0.0;
                    }
                    return None;
                };
                let Some(prior) = *previous else {
                    *previous = Some(value);
                    return None;
                };
                *previous = Some(value);
                let change = value - prior;
                let gain = change.max(0.0);
                let loss = (-change).max(0.0);
                if let (Some(gain_average), Some(loss_average)) = (*average_gain, *average_loss) {
                    let next_gain = (gain_average * (*period - 1) as f64 + gain) / *period as f64;
                    let next_loss = (loss_average * (*period - 1) as f64 + loss) / *period as f64;
                    *average_gain = Some(next_gain);
                    *average_loss = Some(next_loss);
                    finite(Some(rsi_value(next_gain, next_loss)))
                } else {
                    *seed_gain += gain;
                    *seed_loss += loss;
                    *changes += 1;
                    if *changes >= *period {
                        let gain_average = *seed_gain / *period as f64;
                        let loss_average = *seed_loss / *period as f64;
                        *average_gain = Some(gain_average);
                        *average_loss = Some(loss_average);
                        finite(Some(rsi_value(gain_average, loss_average)))
                    } else {
                        None
                    }
                }
            }
            Self::Extremum {
                period,
                window,
                last_none,
                high,
                index,
            } => {
                let current = *index;
                *index += 1;
                let Some(value) = first else {
                    *last_none = Some(current);
                    window.clear();
                    return None;
                };
                while let Some((_, back)) = window.back().copied() {
                    if (*high && back <= value) || (!*high && back >= value) {
                        window.pop_back();
                    } else {
                        break;
                    }
                }
                window.push_back((current, value));
                while let Some((front, _)) = window.front().copied() {
                    if front + *period <= current {
                        window.pop_front();
                    } else {
                        break;
                    }
                }
                let window_start = current.saturating_add(1).saturating_sub(*period);
                let blocked = last_none.is_some_and(|none| none >= window_start);
                if current + 1 >= *period && !blocked {
                    window.front().map(|(_, value)| *value)
                } else {
                    None
                }
            }
            Self::Change { period, history } => {
                history.push_back(first);
                if history.len() > *period + 1 {
                    history.pop_front();
                }
                if history.len() > *period {
                    match (
                        history.back().copied().flatten(),
                        history.front().copied().flatten(),
                    ) {
                        (Some(current), Some(previous)) => finite(Some(current - previous)),
                        _ => None,
                    }
                } else {
                    None
                }
            }
            Self::Stdev {
                period,
                window,
                total,
                total_squared,
            } => match first {
                Some(value) => {
                    window.push_back(value);
                    *total += value;
                    *total_squared += value * value;
                    if window.len() > *period {
                        if let Some(old) = window.pop_front() {
                            *total -= old;
                            *total_squared -= old * old;
                        }
                    }
                    if window.len() == *period {
                        let mean = *total / *period as f64;
                        let variance = (*total_squared / *period as f64 - mean * mean).max(0.0);
                        finite(Some(variance.sqrt()))
                    } else {
                        None
                    }
                }
                None => {
                    window.clear();
                    *total = 0.0;
                    *total_squared = 0.0;
                    None
                }
            },
            Self::Barssince { since } => {
                if first.is_some_and(|value| value > 0.0) {
                    *since = Some(0);
                    Some(0.0)
                } else if let Some(count) = *since {
                    let next = count + 1;
                    *since = Some(next);
                    Some(next as f64)
                } else {
                    None
                }
            }
            Self::Valuewhen {
                occurrence,
                history,
            } => {
                if first.is_some_and(|value| value > 0.0) {
                    history.push_front(second);
                    if history.len() > *occurrence + 1 {
                        history.pop_back();
                    }
                }
                history.get(*occurrence).copied().flatten()
            }
            Self::Direction {
                period,
                history,
                rising,
            } => {
                history.push_back(first);
                if history.len() > *period + 1 {
                    history.pop_front();
                }
                if history.len() <= *period {
                    return Some(0.0);
                }
                match (
                    history.back().copied().flatten(),
                    history.front().copied().flatten(),
                ) {
                    (Some(current), Some(previous)) => {
                        let is_direction = if *rising {
                            current > previous
                        } else {
                            current < previous
                        };
                        Some(if is_direction { 1.0 } else { 0.0 })
                    }
                    _ => Some(0.0),
                }
            }
            Self::Cross { over, previous } => {
                let current = (first, second);
                let output = match *previous {
                    None => None,
                    Some((left, right)) => match (current.0, current.1, left, right) {
                        (Some(left_now), Some(right_now), Some(left_prior), Some(right_prior)) => {
                            let crossed = if *over {
                                left_now > right_now && left_prior <= right_prior
                            } else {
                                left_now < right_now && left_prior >= right_prior
                            };
                            Some(if crossed { 1.0 } else { 0.0 })
                        }
                        _ => None,
                    },
                };
                *previous = Some(current);
                output
            }
            Self::Atr {
                period,
                previous_close,
                changes,
                seed,
                value,
            } => {
                let (Some(high), Some(low), Some(close)) =
                    (decimal(bar.high), decimal(bar.low), decimal(bar.close))
                else {
                    return None;
                };
                let Some(prior) = *previous_close else {
                    *previous_close = Some(close);
                    return None;
                };
                *previous_close = Some(close);
                let range = (high - low)
                    .max((high - prior).abs())
                    .max((low - prior).abs());
                if let Some(current) = *value {
                    let next = (current * (*period - 1) as f64 + range) / *period as f64;
                    *value = Some(next);
                    finite(Some(next))
                } else {
                    *seed += range;
                    *changes += 1;
                    if *changes >= *period {
                        let seeded = *seed / *period as f64;
                        *value = Some(seeded);
                        finite(Some(seeded))
                    } else {
                        None
                    }
                }
            }
            Self::Tr { previous_close } => {
                let (Some(high), Some(low), Some(close)) =
                    (decimal(bar.high), decimal(bar.low), decimal(bar.close))
                else {
                    return None;
                };
                let Some(prior) = *previous_close else {
                    *previous_close = Some(close);
                    return None;
                };
                *previous_close = Some(close);
                finite(Some(
                    (high - low)
                        .max((high - prior).abs())
                        .max((low - prior).abs()),
                ))
            }
        }
    }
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
