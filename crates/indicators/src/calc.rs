//! Pure indicator calculations and incremental state.
//!
//! Every calculator consumes bars in order and returns one point per output
//! line. `Incremental` keeps a snapshot of the state before the latest bar so
//! a forming bar can be replaced without recomputing the whole series.

use crate::config::{IndicatorParams, Pane};
use crate::ultimate;
use alpa_domain::Bar;
use chrono::NaiveDate;
use chrono_tz::America::New_York;
use rust_decimal::prelude::ToPrimitive;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineRole {
    Main,
    Signal,
    Histogram,
    Upper,
    Middle,
    Lower,
    /// A line produced by a script's plot() call, numbered from zero.
    Plot(u8),
    /// Markers produced by a script's plotshape() call, numbered from zero.
    Shape(u8),
    /// A horizontal level produced by a script's hline() call, numbered from zero.
    Level(u8),
    /// A translucent band from a script's bgcolor() call, drawn behind the
    /// other drawings. Its values are the band's lower edge; a missing value
    /// leaves the bar unshaded.
    Background,
}

/// A named color available to script plots and markers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlotColor {
    /// Use the indicator instance color, then the theme series colors.
    #[default]
    Theme,
    Red,
    Green,
    Blue,
    Orange,
    Yellow,
    Purple,
    Gray,
    Teal,
    White,
}

/// How a script plot is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlotStyle {
    #[default]
    Line,
    StepLine,
    Histogram,
    Cross,
    Circles,
}

/// How a horizontal level is drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HLineStyle {
    #[default]
    Solid,
    Dashed,
    Dotted,
}

/// A marker shape for plotshape().
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeStyle {
    Circle,
    Square,
    TriangleUp,
    TriangleDown,
    Cross,
}

/// Where a plotshape() marker sits relative to its bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MarkerLocation {
    #[default]
    AboveBar,
    BelowBar,
}

/// Drawing style for one output line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineStyle {
    Plot(PlotStyle),
    Shape(ShapeStyle),
    Level(HLineStyle),
}

impl Default for LineStyle {
    fn default() -> Self {
        Self::Plot(PlotStyle::Line)
    }
}

#[derive(Clone, Debug)]
pub struct LineValues {
    pub role: LineRole,
    pub values: Vec<Option<f64>>,
    pub style: LineStyle,
    pub color: PlotColor,
    pub width: Option<f64>,
    pub location: MarkerLocation,
}

impl LineValues {
    /// A plain line with the native defaults.
    pub fn new(role: LineRole, values: Vec<Option<f64>>) -> Self {
        Self {
            role,
            values,
            style: LineStyle::default(),
            color: PlotColor::default(),
            width: None,
            location: MarkerLocation::default(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct FillValues {
    pub upper: Vec<Option<f64>>,
    pub lower: Vec<Option<f64>>,
    pub color: PlotColor,
}

/// Where a script label's text sits relative to its point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LabelStyle {
    /// A plain label centred on the point, without a box.
    #[default]
    None,
    LabelUp,
    LabelDown,
    LabelLeft,
    LabelRight,
    LabelCenter,
}

/// A straight line drawn between two chart points by a script.
///
/// Coordinates are (bar index, price) pairs. The chart maps the bar index
/// through the visible window, so the line pans and zooms with the bars.
#[derive(Clone, Debug)]
pub struct ScriptLine {
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub color: Option<u32>,
    pub width: f64,
    pub style: HLineStyle,
}

/// A text label anchored to one chart point.
#[derive(Clone, Debug)]
pub struct ScriptLabel {
    pub point: (f64, f64),
    pub text: String,
    pub color: Option<u32>,
    pub text_color: Option<u32>,
    pub style: LabelStyle,
}

/// A rectangular box between two chart points.
#[derive(Clone, Debug)]
pub struct ScriptBox {
    pub start: (f64, f64),
    pub end: (f64, f64),
    pub border_color: Option<u32>,
    pub border_width: f64,
    pub border_style: HLineStyle,
    pub fill_color: Option<u32>,
}

/// Drawing objects produced by a script's line.new(), label.new(), and
/// box.new() calls. They are re-created on every evaluation and are not
/// persisted with the chart.
#[derive(Clone, Debug, Default)]
pub struct ScriptObjects {
    pub lines: Vec<ScriptLine>,
    pub labels: Vec<ScriptLabel>,
    pub boxes: Vec<ScriptBox>,
}

impl ScriptObjects {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.labels.is_empty() && self.boxes.is_empty()
    }
}

#[derive(Clone, Debug)]
pub struct Output {
    pub pane: Pane,
    pub range: Option<(f64, f64)>,
    pub lines: Vec<LineValues>,
    pub fills: Vec<FillValues>,
    pub objects: ScriptObjects,
}

impl Output {
    pub fn line(&self, role: LineRole) -> Option<&[Option<f64>]> {
        self.lines
            .iter()
            .find(|line| line.role == role)
            .map(|line| line.values.as_slice())
    }

    /// Lines that correspond to the editor's PLOTS rows.
    ///
    /// Marker and shape lines are excluded: they are drawn by the chart but
    /// are not editable plots, and counting them would shift every plot index.
    pub fn plot_lines(&self) -> impl Iterator<Item = &LineValues> {
        self.lines
            .iter()
            .filter(|line| !matches!(line.style, LineStyle::Shape(_)))
    }
}

#[derive(Clone)]
struct EmaState {
    period: usize,
    count: usize,
    seed: f64,
    value: Option<f64>,
}

impl EmaState {
    fn new(period: usize) -> Self {
        Self {
            period,
            count: 0,
            seed: 0.0,
            value: None,
        }
    }

    fn apply(&mut self, input: f64) -> Option<f64> {
        if let Some(value) = self.value {
            let alpha = 2.0 / (self.period as f64 + 1.0);
            let next = alpha * input + (1.0 - alpha) * value;
            self.value = Some(next);
            return Some(next);
        }
        self.count += 1;
        self.seed += input;
        if self.count == self.period {
            let value = self.seed / self.period as f64;
            self.value = Some(value);
            Some(value)
        } else {
            None
        }
    }
}

#[derive(Clone)]
enum Calculator {
    Sma {
        period: usize,
        window: VecDeque<f64>,
        sum: f64,
    },
    Ema(EmaState),
    Wma {
        period: usize,
        window: VecDeque<f64>,
    },
    Vwap {
        date: Option<NaiveDate>,
        price_volume: f64,
        volume: f64,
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
    Macd {
        fast: EmaState,
        slow: EmaState,
        signal: EmaState,
    },
    Bollinger {
        period: usize,
        deviations: f64,
        window: VecDeque<f64>,
        sum: f64,
        sum_squares: f64,
    },
    Atr {
        period: usize,
        previous_close: Option<f64>,
        changes: usize,
        seed: f64,
        value: Option<f64>,
    },
    VolumeMa {
        period: usize,
        window: VecDeque<f64>,
        sum: f64,
    },
    /// Script output is evaluated by the Pine engine, not by this calculator.
    Script,
}

impl Calculator {
    fn new(params: &IndicatorParams) -> Self {
        match params {
            IndicatorParams::Sma { period } => Self::Sma {
                period: *period,
                window: VecDeque::with_capacity(*period),
                sum: 0.0,
            },
            IndicatorParams::Ema { period } => Self::Ema(EmaState::new(*period)),
            IndicatorParams::Wma { period } => Self::Wma {
                period: *period,
                window: VecDeque::with_capacity(*period),
            },
            IndicatorParams::Vwap => Self::Vwap {
                date: None,
                price_volume: 0.0,
                volume: 0.0,
            },
            IndicatorParams::Rsi { period } => Self::Rsi {
                period: *period,
                previous: None,
                changes: 0,
                seed_gain: 0.0,
                seed_loss: 0.0,
                average_gain: None,
                average_loss: None,
            },
            IndicatorParams::Macd { fast, slow, signal } => Self::Macd {
                fast: EmaState::new(*fast),
                slow: EmaState::new(*slow),
                signal: EmaState::new(*signal),
            },
            IndicatorParams::Bollinger { period, deviations } => Self::Bollinger {
                period: *period,
                deviations: *deviations,
                window: VecDeque::with_capacity(*period),
                sum: 0.0,
                sum_squares: 0.0,
            },
            IndicatorParams::Atr { period } => Self::Atr {
                period: *period,
                previous_close: None,
                changes: 0,
                seed: 0.0,
                value: None,
            },
            IndicatorParams::VolumeMa { period } => Self::VolumeMa {
                period: *period,
                window: VecDeque::with_capacity(*period),
                sum: 0.0,
            },
            IndicatorParams::Supertrend { .. }
            | IndicatorParams::Ichimoku
            | IndicatorParams::Wvf
            | IndicatorParams::Ultimate { .. }
            | IndicatorParams::Script { .. } => Self::Script,
        }
    }

    fn apply(&mut self, bar: &Bar) -> Vec<Option<f64>> {
        let close = decimal(bar.close);
        match self {
            Self::Sma {
                period,
                window,
                sum,
            } => {
                window.push_back(close);
                *sum += close;
                if window.len() > *period {
                    if let Some(value) = window.pop_front() {
                        *sum -= value;
                    }
                }
                vec![(window.len() == *period).then_some(*sum / *period as f64)]
            }
            Self::Ema(state) => vec![state.apply(close)],
            Self::Wma { period, window } => {
                window.push_back(close);
                if window.len() > *period {
                    window.pop_front();
                }
                if window.len() < *period {
                    return vec![None];
                }
                let mut weighted = 0.0;
                let mut weights = 0.0;
                for (index, value) in window.iter().enumerate() {
                    let weight = (index + 1) as f64;
                    weighted += value * weight;
                    weights += weight;
                }
                vec![Some(weighted / weights)]
            }
            Self::Vwap {
                date,
                price_volume,
                volume,
            } => {
                let bar_date = bar.time.with_timezone(&New_York).date_naive();
                if date != &Some(bar_date) {
                    *date = Some(bar_date);
                    *price_volume = 0.0;
                    *volume = 0.0;
                }
                let high = decimal(bar.high);
                let low = decimal(bar.low);
                let typical = (high + low + close) / 3.0;
                let bar_volume = bar.volume as f64;
                *price_volume += typical * bar_volume;
                *volume += bar_volume;
                vec![(*volume > 0.0).then_some(*price_volume / *volume)]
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
                let Some(prior) = *previous else {
                    *previous = Some(close);
                    return vec![None];
                };
                *previous = Some(close);
                let change = close - prior;
                let gain = change.max(0.0);
                let loss = (-change).max(0.0);
                if average_gain.is_none() {
                    *seed_gain += gain;
                    *seed_loss += loss;
                    *changes += 1;
                    if *changes < *period {
                        return vec![None];
                    }
                    *average_gain = Some(*seed_gain / *period as f64);
                    *average_loss = Some(*seed_loss / *period as f64);
                } else {
                    let period = *period as f64;
                    let gain = (average_gain.unwrap_or(0.0) * (period - 1.0) + gain) / period;
                    let loss = (average_loss.unwrap_or(0.0) * (period - 1.0) + loss) / period;
                    *average_gain = Some(gain);
                    *average_loss = Some(loss);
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
                vec![Some(value)]
            }
            Self::Macd { fast, slow, signal } => {
                let fast = fast.apply(close);
                let slow = slow.apply(close);
                let macd = match (fast, slow) {
                    (Some(fast), Some(slow)) => Some(fast - slow),
                    _ => None,
                };
                let signal_value = macd.and_then(|value| signal.apply(value));
                let histogram = match (macd, signal_value) {
                    (Some(macd), Some(signal)) => Some(macd - signal),
                    _ => None,
                };
                vec![macd, signal_value, histogram]
            }
            Self::Bollinger {
                period,
                deviations,
                window,
                sum,
                sum_squares,
            } => {
                window.push_back(close);
                *sum += close;
                *sum_squares += close * close;
                if window.len() > *period {
                    if let Some(value) = window.pop_front() {
                        *sum -= value;
                        *sum_squares -= value * value;
                    }
                }
                if window.len() < *period {
                    return vec![None, None, None];
                }
                let mean = *sum / *period as f64;
                let variance = (*sum_squares / *period as f64 - mean * mean).max(0.0);
                let deviation = variance.sqrt();
                vec![
                    Some(mean + *deviations * deviation),
                    Some(mean),
                    Some(mean - *deviations * deviation),
                ]
            }
            Self::Atr {
                period,
                previous_close,
                changes,
                seed,
                value,
            } => {
                let Some(prior) = *previous_close else {
                    *previous_close = Some(close);
                    return vec![None];
                };
                *previous_close = Some(close);
                let high = decimal(bar.high);
                let low = decimal(bar.low);
                let true_range = (high - low)
                    .max((high - prior).abs())
                    .max((low - prior).abs());
                if value.is_none() {
                    *seed += true_range;
                    *changes += 1;
                    if *changes < *period {
                        return vec![None];
                    }
                    *value = Some(*seed / *period as f64);
                } else {
                    let period = *period as f64;
                    let next = (value.unwrap_or(0.0) * (period - 1.0) + true_range) / period;
                    *value = Some(next);
                }
                vec![*value]
            }
            Self::Script => vec![None],
            Self::VolumeMa {
                period,
                window,
                sum,
            } => {
                let volume = bar.volume as f64;
                window.push_back(volume);
                *sum += volume;
                if window.len() > *period {
                    if let Some(value) = window.pop_front() {
                        *sum -= value;
                    }
                }
                vec![(window.len() == *period).then_some(*sum / *period as f64)]
            }
        }
    }
}

fn decimal(value: rust_decimal::Decimal) -> f64 {
    value.to_f64().unwrap_or(f64::NAN)
}

fn line_roles(params: &IndicatorParams) -> Vec<LineRole> {
    match params {
        IndicatorParams::Macd { .. } => vec![LineRole::Main, LineRole::Signal, LineRole::Histogram],
        IndicatorParams::Bollinger { .. } => {
            vec![LineRole::Upper, LineRole::Middle, LineRole::Lower]
        }
        IndicatorParams::Script { .. } => vec![LineRole::Plot(0)],
        _ => vec![LineRole::Main],
    }
}

fn fixed_range(params: &IndicatorParams) -> Option<(f64, f64)> {
    match params {
        IndicatorParams::Rsi { .. } => Some((0.0, 100.0)),
        _ => None,
    }
}

/// Incremental calculator for one indicator instance.
#[derive(Clone)]
pub struct Incremental {
    params: IndicatorParams,
    state: State,
}

#[derive(Clone)]
enum State {
    Series {
        calculator: Calculator,
        before_last: Option<Calculator>,
        lines: Vec<LineValues>,
    },
    Composite {
        bars: Vec<Bar>,
        output: Output,
    },
}

impl Incremental {
    pub fn new(params: &IndicatorParams, bars: &[Bar]) -> Self {
        if ultimate::is_composite(params) {
            return Self {
                params: params.clone(),
                state: State::Composite {
                    bars: bars.to_vec(),
                    output: ultimate::compute(params, bars),
                },
            };
        }
        let mut calculator = Calculator::new(params);
        let mut before_last = None;
        let mut lines = line_roles(params)
            .into_iter()
            .map(|role| LineValues::new(role, Vec::with_capacity(bars.len())))
            .collect::<Vec<_>>();
        for bar in bars {
            before_last = Some(calculator.clone());
            let point = calculator.apply(bar);
            for (line, value) in lines.iter_mut().zip(point) {
                line.values.push(value);
            }
        }
        Self {
            params: params.clone(),
            state: State::Series {
                calculator,
                before_last,
                lines,
            },
        }
    }

    pub fn append(&mut self, bar: &Bar) {
        let Self { params, state } = self;
        match state {
            State::Series {
                calculator,
                before_last,
                lines,
            } => {
                *before_last = Some(calculator.clone());
                let point = calculator.apply(bar);
                for (line, value) in lines.iter_mut().zip(point) {
                    line.values.push(value);
                }
            }
            State::Composite { bars, output } => {
                bars.push(bar.clone());
                *output = ultimate::compute(params, bars);
            }
        }
    }

    /// Replace the last bar in place. This is the live-trade path.
    pub fn replace_last(&mut self, bar: &Bar) {
        let Self { params, state } = self;
        match state {
            State::Series {
                calculator,
                before_last,
                lines,
            } => {
                let Some(before) = before_last.clone() else {
                    *before_last = Some(calculator.clone());
                    let point = calculator.apply(bar);
                    for (line, value) in lines.iter_mut().zip(point) {
                        line.values.push(value);
                    }
                    return;
                };
                *calculator = before;
                let point = calculator.apply(bar);
                for (line, value) in lines.iter_mut().zip(point) {
                    if let Some(last) = line.values.last_mut() {
                        *last = value;
                    } else {
                        line.values.push(value);
                    }
                }
            }
            State::Composite { bars, output } => {
                if let Some(last) = bars.last_mut() {
                    *last = bar.clone();
                } else {
                    bars.push(bar.clone());
                }
                *output = ultimate::compute(params, bars);
            }
        }
    }

    pub fn output(&self) -> Output {
        match &self.state {
            State::Series { lines, .. } => Output {
                pane: self.params.pane(),
                range: fixed_range(&self.params),
                lines: lines.clone(),
                fills: Vec::new(),
                objects: ScriptObjects::default(),
            },
            State::Composite { output, .. } => output.clone(),
        }
    }
}

/// Compute a complete series in one pass.
pub fn compute(params: &IndicatorParams, bars: &[Bar]) -> Output {
    Incremental::new(params, bars).output()
}
