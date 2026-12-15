//! Ichimoku Kinko Hyo: the five lines, the Kumo cloud, and the two signals.

use super::series::{
    as_options, cross_down, cross_up, fill, line, rolling_max, rolling_min, shape, shifted, Series,
};
use crate::calc::{
    FillValues, LineValues, MarkerLocation, Output, PlotColor, ScriptObjects, ShapeStyle,
};
use crate::config::Pane;

pub(super) const TENKAN: usize = 9;
pub(super) const KIJUN: usize = 26;
pub(super) const SENKOU_B: usize = 52;
pub(super) const DISPLACEMENT: usize = 26;

pub(super) struct Cloud {
    pub tenkan: Vec<Option<f64>>,
    pub kijun: Vec<Option<f64>>,
    /// Cloud values at the bar they are drawn on, already displaced forward.
    pub span_a: Vec<Option<f64>>,
    pub span_b: Vec<Option<f64>>,
    pub chikou: Vec<Option<f64>>,
    pub bull: Vec<bool>,
    pub bear: Vec<bool>,
    /// 1 above the cloud, -1 below it, 0 inside.
    pub regime: Vec<i8>,
}

fn midpoint(high: &[f64], low: &[f64], period: usize) -> Vec<Option<f64>> {
    let highs = rolling_max(&as_options(high), period);
    let lows = rolling_min(&as_options(low), period);
    highs
        .iter()
        .zip(&lows)
        .map(|(high, low)| high.zip(*low).map(|(high, low)| (high + low) / 2.0))
        .collect()
}

fn average(a: &[Option<f64>], b: &[Option<f64>]) -> Vec<Option<f64>> {
    a.iter()
        .zip(b)
        .map(|(a, b)| a.zip(*b).map(|(a, b)| (a + b) / 2.0))
        .collect()
}

pub(super) fn cloud(series: &Series) -> Cloud {
    let len = series.len();
    let tenkan = midpoint(&series.high, &series.low, TENKAN);
    let kijun = midpoint(&series.high, &series.low, KIJUN);
    let raw_span_a = average(&tenkan, &kijun);
    let raw_span_b = midpoint(&series.high, &series.low, SENKOU_B);
    let span_a = shifted(&raw_span_a, DISPLACEMENT as isize);
    let span_b = shifted(&raw_span_b, DISPLACEMENT as isize);
    let chikou = shifted(&as_options(&series.close), -(DISPLACEMENT as isize));

    let tenkan_up = cross_up(&tenkan, &kijun);
    let tenkan_down = cross_down(&tenkan, &kijun);
    let kumo_up = cross_up(&raw_span_a, &raw_span_b);
    let kumo_down = cross_down(&raw_span_a, &raw_span_b);
    let mut bull = vec![false; len];
    let mut bear = vec![false; len];
    let mut regime = vec![0_i8; len];
    for index in 0..len {
        bull[index] = tenkan_up[index] || kumo_up[index];
        bear[index] = tenkan_down[index] || kumo_down[index];
        if let (Some(a), Some(b)) = (span_a[index], span_b[index]) {
            let top = a.max(b);
            let bottom = a.min(b);
            regime[index] = if series.close[index] > top {
                1
            } else if series.close[index] < bottom {
                -1
            } else {
                0
            };
        }
    }
    Cloud {
        tenkan,
        kijun,
        span_a,
        span_b,
        chikou,
        bull,
        bear,
        regime,
    }
}

pub(super) fn lines(cloud: &Cloud) -> (Vec<LineValues>, Vec<FillValues>) {
    let len = cloud.span_a.len();
    let mut bull_upper = vec![None; len];
    let mut bull_lower = vec![None; len];
    let mut bear_upper = vec![None; len];
    let mut bear_lower = vec![None; len];
    for index in 0..len {
        if let (Some(a), Some(b)) = (cloud.span_a[index], cloud.span_b[index]) {
            if a > b {
                bull_upper[index] = Some(a);
                bull_lower[index] = Some(b);
            } else if b > a {
                bear_upper[index] = Some(b);
                bear_lower[index] = Some(a);
            }
        }
    }
    let lines = vec![
        line(0, cloud.tenkan.clone(), PlotColor::Blue, 2.0),
        line(1, cloud.kijun.clone(), PlotColor::Red, 2.0),
        line(2, cloud.span_a.clone(), PlotColor::Green, 1.5),
        line(3, cloud.span_b.clone(), PlotColor::Red, 1.5),
        line(4, cloud.chikou.clone(), PlotColor::Purple, 1.0),
        shape(
            0,
            &cloud.bull,
            PlotColor::Green,
            ShapeStyle::TriangleUp,
            MarkerLocation::BelowBar,
        ),
        shape(
            1,
            &cloud.bear,
            PlotColor::Red,
            ShapeStyle::TriangleDown,
            MarkerLocation::AboveBar,
        ),
    ];
    let fills = vec![
        fill(bull_upper, bull_lower, PlotColor::Green),
        fill(bear_upper, bear_lower, PlotColor::Red),
    ];
    (lines, fills)
}

pub(crate) fn compute(series: &Series) -> Output {
    let cloud = cloud(series);
    let (lines, fills) = lines(&cloud);
    Output {
        pane: Pane::Overlay,
        range: None,
        lines,
        fills,
        objects: ScriptObjects::default(),
    }
}
