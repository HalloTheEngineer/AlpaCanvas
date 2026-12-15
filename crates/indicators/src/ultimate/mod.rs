//! Native port of the Ultimate Indicator suite.
//!
//! The reference Pine script merges Supertrend, Ichimoku, Williams Vix Fix,
//! the trend-bias EMA, candlestick entry triggers, a higher-timeframe gate,
//! and the confluence layer. Each module keeps its reference defaults and
//! returns native lines, fills, and markers instead of Pine drawings.

mod confluence;
mod ichimoku;
mod series;
mod supertrend;
mod trend;
mod wvf;

use crate::calc::{Output, ScriptObjects};
use crate::config::IndicatorParams;
use alpa_domain::Bar;
use series::Series;

pub(crate) fn is_composite(params: &IndicatorParams) -> bool {
    matches!(
        params,
        IndicatorParams::Supertrend { .. }
            | IndicatorParams::Ichimoku
            | IndicatorParams::Wvf
            | IndicatorParams::Ultimate { .. }
    )
}

pub(crate) fn compute(params: &IndicatorParams, bars: &[Bar]) -> Output {
    let series = Series::new(bars);
    match params {
        IndicatorParams::Supertrend { period, multiplier } => {
            supertrend::compute(&series, *period, *multiplier)
        }
        IndicatorParams::Ichimoku => ichimoku::compute(&series),
        IndicatorParams::Wvf => wvf::compute(&series),
        IndicatorParams::Ultimate { strict } => confluence::compute(&series, bars, *strict),
        _ => Output {
            pane: params.pane(),
            range: None,
            lines: Vec::new(),
            fills: Vec::new(),
            objects: ScriptObjects::default(),
        },
    }
}

#[cfg(test)]
mod tests;
