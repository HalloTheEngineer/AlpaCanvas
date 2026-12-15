//! Supertrend: ATR bands, the trend flip, and the active band line.

use super::series::{fill, line, rma, shape, true_ranges, Series};
use crate::calc::{
    FillValues, LineValues, MarkerLocation, Output, PlotColor, ScriptObjects, ShapeStyle,
};
use crate::config::Pane;

pub(super) struct Bands {
    /// 1 while the trend is up, -1 while it is down.
    pub trend: Vec<i8>,
    /// The active up band, only on bullish bars.
    pub up: Vec<Option<f64>>,
    /// The active down band, only on bearish bars.
    pub down: Vec<Option<f64>>,
    pub buy: Vec<bool>,
    pub sell: Vec<bool>,
}

pub(super) fn bands(series: &Series, period: usize, multiplier: f64) -> Bands {
    let atr = rma(&true_ranges(series), period.max(1));
    let len = series.len();
    let mut trend = vec![1_i8; len];
    let mut up = vec![None; len];
    let mut down = vec![None; len];
    let mut buy = vec![false; len];
    let mut sell = vec![false; len];
    let mut last_up: Option<f64> = None;
    let mut last_down: Option<f64> = None;
    for index in 0..len {
        let Some(atr) = atr[index] else {
            trend[index] = if index == 0 { 1 } else { trend[index - 1] };
            continue;
        };
        let source = (series.high[index] + series.low[index]) / 2.0;
        let distance = multiplier * atr;
        let mut up_value = source - distance;
        let mut down_value = source + distance;
        if index > 0 {
            let previous_up = last_up.unwrap_or(up_value);
            if series.close[index - 1] > previous_up {
                up_value = up_value.max(previous_up);
            }
            let previous_down = last_down.unwrap_or(down_value);
            if series.close[index - 1] < previous_down {
                down_value = down_value.min(previous_down);
            }
        }
        let prior = if index == 0 { 1 } else { trend[index - 1] };
        let previous_up = last_up.unwrap_or(up_value);
        let previous_down = last_down.unwrap_or(down_value);
        let next = if prior == -1 && series.close[index] > previous_down {
            1
        } else if prior == 1 && series.close[index] < previous_up {
            -1
        } else {
            prior
        };
        trend[index] = next;
        if next == 1 {
            up[index] = Some(up_value);
        } else {
            down[index] = Some(down_value);
        }
        if index > 0 {
            buy[index] = next == 1 && trend[index - 1] == -1;
            sell[index] = next == -1 && trend[index - 1] == 1;
        }
        last_up = Some(up_value);
        last_down = Some(down_value);
    }
    Bands {
        trend,
        up,
        down,
        buy,
        sell,
    }
}

pub(super) fn lines(series: &Series, bands: &Bands) -> (Vec<LineValues>, Vec<FillValues>) {
    let anchor = series.ohlc4();
    let lines = vec![
        line(0, bands.up.clone(), PlotColor::Teal, 2.0),
        line(1, bands.down.clone(), PlotColor::Purple, 2.0),
        shape(
            0,
            &bands.buy,
            PlotColor::Teal,
            ShapeStyle::TriangleUp,
            MarkerLocation::BelowBar,
        ),
        shape(
            1,
            &bands.sell,
            PlotColor::Purple,
            ShapeStyle::TriangleDown,
            MarkerLocation::AboveBar,
        ),
    ];
    let fills = vec![
        fill(anchor.clone(), bands.up.clone(), PlotColor::Green),
        fill(anchor, bands.down.clone(), PlotColor::Red),
    ];
    (lines, fills)
}

pub(crate) fn compute(series: &Series, period: usize, multiplier: f64) -> Output {
    let bands = bands(series, period, multiplier);
    let (lines, fills) = lines(series, &bands);
    Output {
        pane: Pane::Overlay,
        range: None,
        lines,
        fills,
        objects: ScriptObjects::default(),
    }
}
