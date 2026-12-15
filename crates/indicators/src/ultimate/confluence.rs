//! The merged Ultimate overlay: Supertrend, Ichimoku, bias, and the
//! confluence pills that combine the modules.

use super::ichimoku;
use super::series::{line, shape, Series};
use super::supertrend;
use super::trend;
use super::wvf;
use crate::calc::{MarkerLocation, Output, PlotColor, ScriptObjects, ShapeStyle};
use crate::config::Pane;
use alpa_domain::Bar;

const SUPERTREND_PERIOD: usize = 14;
const SUPERTREND_MULTIPLIER: f64 = 3.5;
const PING_WINDOW: usize = 5;

pub(super) fn compute(series: &Series, bars: &[Bar], strict: bool) -> Output {
    let supertrend = supertrend::bands(series, SUPERTREND_PERIOD, SUPERTREND_MULTIPLIER);
    let cloud = ichimoku::cloud(series);
    let wvf = wvf::wvf(series);
    let entry = trend::entry(series);
    let bias = trend::bias(series);
    let (mtf_bull, mtf_bear) = trend::mtf_gate(series, bars);
    let len = series.len();

    let mut low_ping = vec![false; len];
    let mut high_ping = vec![false; len];
    for index in 0..len {
        let ping = wvf.filtered[index] || wvf.aggressive[index];
        low_ping[index] = !wvf.highs[index] && ping;
        high_ping[index] = wvf.highs[index] && ping;
    }
    let mut last_low = None;
    let mut last_high = None;
    let mut low_fresh = vec![false; len];
    let mut high_fresh = vec![false; len];
    for index in 0..len {
        if low_ping[index] {
            last_low = Some(index);
        }
        if high_ping[index] {
            last_high = Some(index);
        }
        low_fresh[index] = last_low.is_some_and(|at| index - at <= PING_WINDOW);
        high_fresh[index] = last_high.is_some_and(|at| index - at <= PING_WINDOW);
    }

    let mut confluence_long = vec![false; len];
    let mut confluence_short = vec![false; len];
    let mut state = vec![false; len];
    let mut all_long = vec![false; len];
    let mut all_short = vec![false; len];
    for index in 0..len {
        confluence_long[index] =
            cloud.regime[index] == 1 && supertrend.trend[index] == 1 && low_fresh[index];
        confluence_short[index] =
            cloud.regime[index] == -1 && supertrend.trend[index] == -1 && high_fresh[index];
        state[index] = confluence_long[index] || confluence_short[index];
        let rising = state[index] && (index == 0 || !state[index - 1]);
        all_long[index] = rising && confluence_long[index];
        all_short[index] = rising && confluence_short[index];
    }

    let mut entry_long = vec![false; len];
    let mut entry_short = vec![false; len];
    let mut entry_long_tag = vec![false; len];
    let mut entry_short_tag = vec![false; len];
    for index in 0..len {
        let long_ok = if strict {
            confluence_long[index]
                && bias[index].is_some_and(|bias| series.close[index] > bias)
                && entry.quality_long[index]
                && mtf_bull[index]
        } else {
            confluence_long[index]
        };
        let short_ok = if strict {
            confluence_short[index]
                && bias[index].is_some_and(|bias| series.close[index] < bias)
                && entry.quality_short[index]
                && mtf_bear[index]
        } else {
            confluence_short[index]
        };
        entry_long[index] = entry.bull[index] && long_ok;
        entry_short[index] = entry.bear[index] && short_ok;
        let active = entry_long[index] || entry_short[index];
        let previous = index > 0 && (entry_long[index - 1] || entry_short[index - 1]);
        let tag = active && !previous;
        entry_long_tag[index] = tag && entry_long[index];
        entry_short_tag[index] = tag && entry_short[index];
    }

    let mut filtered_long = vec![false; len];
    let mut filtered_short = vec![false; len];
    let mut aggressive_long = vec![false; len];
    let mut aggressive_short = vec![false; len];
    for index in 0..len {
        let suppressed = state[index] || entry_long[index] || entry_short[index];
        filtered_long[index] = wvf.filtered[index] && !wvf.highs[index] && !suppressed;
        filtered_short[index] = wvf.filtered[index] && wvf.highs[index] && !suppressed;
        aggressive_long[index] = wvf.aggressive[index] && !wvf.highs[index] && !suppressed;
        aggressive_short[index] = wvf.aggressive[index] && wvf.highs[index] && !suppressed;
    }

    let (mut lines, mut fills) = supertrend::lines(series, &supertrend);
    let (ichimoku_lines, ichimoku_fills) = ichimoku::lines(&cloud);
    lines.extend(ichimoku_lines);
    fills.extend(ichimoku_fills);
    lines.push(line(10, bias, PlotColor::Orange, 2.0));
    lines.push(shape(
        10,
        &all_long,
        PlotColor::Yellow,
        ShapeStyle::Square,
        MarkerLocation::BelowBar,
    ));
    lines.push(shape(
        11,
        &all_short,
        PlotColor::Yellow,
        ShapeStyle::Square,
        MarkerLocation::AboveBar,
    ));
    lines.push(shape(
        12,
        &entry_long_tag,
        PlotColor::Teal,
        ShapeStyle::Cross,
        MarkerLocation::BelowBar,
    ));
    lines.push(shape(
        13,
        &entry_short_tag,
        PlotColor::Teal,
        ShapeStyle::Cross,
        MarkerLocation::AboveBar,
    ));
    lines.push(shape(
        14,
        &filtered_long,
        PlotColor::Yellow,
        ShapeStyle::Circle,
        MarkerLocation::BelowBar,
    ));
    lines.push(shape(
        15,
        &filtered_short,
        PlotColor::Yellow,
        ShapeStyle::Circle,
        MarkerLocation::AboveBar,
    ));
    lines.push(shape(
        16,
        &aggressive_long,
        PlotColor::Purple,
        ShapeStyle::Circle,
        MarkerLocation::BelowBar,
    ));
    lines.push(shape(
        17,
        &aggressive_short,
        PlotColor::Purple,
        ShapeStyle::Circle,
        MarkerLocation::AboveBar,
    ));

    Output {
        pane: Pane::Overlay,
        range: None,
        lines,
        fills,
        objects: ScriptObjects::default(),
    }
}
