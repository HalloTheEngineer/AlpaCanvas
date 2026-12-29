//! Equity chart hit testing.

use crate::gui::AppState;
use alpa_chart::{equity_layout, MeasurePoint};

pub(crate) fn measure_point_at(
    state: &AppState,
    width: f64,
    height: f64,
    x: f64,
    y: f64,
) -> Option<MeasurePoint> {
    let history = state.account.equity.as_ref()?;
    let expected_reporting = if state.equity_view.extended_hours {
        alpa_domain::IntradayReporting::ExtendedHours
    } else {
        alpa_domain::IntradayReporting::MarketHours
    };
    if history.range != state.equity_view.range || history.reporting != expected_reporting {
        return None;
    }
    let adjust = state.equity_view.adjust_cashflows;
    let points = history.points_for(adjust);
    let summary = history.summary(adjust);
    let base = summary.base.map(alpa_chart::to_f64);
    let daily = history.timeframe == "1D";
    let benchmark_values = if state.equity_view.benchmark {
        state
            .account
            .benchmark
            .as_ref()
            .map(|benchmark| benchmark.normalized_dollars(&points, daily))
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    let extra_values = benchmark_values
        .iter()
        .flatten()
        .copied()
        .collect::<Vec<_>>();
    let layout = equity_layout(
        &points,
        base,
        &extra_values,
        width,
        height,
        state.equity_view.range,
        daily,
    );
    if !layout.plot.contains(x, y) {
        return None;
    }
    let index = layout.index_at(x, y)?;
    let point = points.get(index)?;
    Some(MeasurePoint {
        time: point.time,
        value: layout.y_to_value(y),
    })
}
