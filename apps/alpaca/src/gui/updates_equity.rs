//! Portfolio and equity-history update handlers.

use crate::gui::app::Ui;
use crate::gui::custom_range::equity_reporting;
use crate::gui::state as ui_state;
use crate::gui::AppState;
use alpa_domain::{BenchmarkSeries, EquityRange, IntradayReporting, PortfolioHistory};
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn equity_loading(ui: &Ui, shared: &Rc<RefCell<AppState>>, range: EquityRange) {
    let mut state = shared.borrow_mut();
    if state.equity_view.range != range {
        return;
    }
    state.equity_view.loading = true;
    state.equity_view.error = None;
    let equity_view = state.viewport.view == ui_state::ChartView::Equity;
    let status = format!("Loading equity {}…", range.description());
    if equity_view {
        state.status = status.clone();
    }
    drop(state);
    if equity_view {
        ui.status.set_text(&status);
    }
    ui.equity_chart.queue_draw();
    ui.performance.populate(&shared.borrow());
}

pub(crate) fn equity(
    ui: &Ui,
    shared: &Rc<RefCell<AppState>>,
    range: EquityRange,
    history: PortfolioHistory,
    cached: bool,
) {
    let mut state = shared.borrow_mut();
    if state.equity_view.range != range
        || history.reporting != equity_reporting(state.equity_view.extended_hours)
    {
        return;
    }
    let count = history.points.len();
    let adjust = state.equity_view.adjust_cashflows;
    let extended_hours = history.reporting == IntradayReporting::ExtendedHours;
    let summary = history.summary(adjust);
    let updated = summary.latest_time;
    let high = summary
        .high
        .map(|value| alpa_chart::money(alpa_chart::to_f64(value)));
    let low = summary
        .low
        .map(|value| alpa_chart::money(alpa_chart::to_f64(value)));
    state.account.equity = Some(history);
    state.equity_view.loading = false;
    state.equity_view.error = None;
    let equity_view = state.viewport.view == ui_state::ChartView::Equity;
    let status = match updated {
        Some(time) => {
            let suffix = if cached { " · cached" } else { "" };
            let adjusted = if adjust { " · cashflow adjusted" } else { "" };
            let hours = if extended_hours { " · ext hours" } else { "" };
            let range = match (high, low) {
                (Some(high), Some(low)) => format!(" · H {high} · L {low}"),
                _ => String::new(),
            };
            format!(
                "{count} points{suffix}{adjusted}{hours}{range} · updated {} ET",
                alpa_chart::et_hms(time)
            )
        }
        None => format!("{count} points · no history"),
    };
    if equity_view {
        state.status = status.clone();
    }
    drop(state);
    if equity_view {
        ui.status.set_text(&status);
    }
    ui.equity_chart.queue_draw();
    ui.performance.populate(&shared.borrow());
}

pub(crate) fn equity_error(
    ui: &Ui,
    shared: &Rc<RefCell<AppState>>,
    range: EquityRange,
    message: String,
) {
    let mut state = shared.borrow_mut();
    if state.equity_view.range != range {
        return;
    }
    state.equity_view.loading = false;
    state.account.benchmark_loading = false;
    state.equity_view.error = Some(message.clone());
    let equity_view = state.viewport.view == ui_state::ChartView::Equity;
    if equity_view {
        state.status = message.clone();
    }
    drop(state);
    if equity_view {
        ui.status.set_text(&message);
    }
    ui.equity_chart.queue_draw();
    ui.performance.populate(&shared.borrow());
}

pub(crate) fn benchmark_loading(ui: &Ui, shared: &Rc<RefCell<AppState>>, range: EquityRange) {
    let mut state = shared.borrow_mut();
    if state.equity_view.range != range || !state.equity_view.benchmark {
        return;
    }
    state.account.benchmark_loading = true;
    state.account.benchmark_error = None;
    drop(state);
    ui.equity_chart.queue_draw();
    ui.performance.populate(&shared.borrow());
}

pub(crate) fn benchmark(
    ui: &Ui,
    shared: &Rc<RefCell<AppState>>,
    range: EquityRange,
    series: BenchmarkSeries,
) {
    let mut state = shared.borrow_mut();
    if state.equity_view.range != range || !state.equity_view.benchmark {
        return;
    }
    state.account.benchmark = Some(series);
    state.account.benchmark_loading = false;
    state.account.benchmark_error = None;
    drop(state);
    ui.equity_chart.queue_draw();
    ui.performance.populate(&shared.borrow());
}

pub(crate) fn benchmark_error(
    ui: &Ui,
    shared: &Rc<RefCell<AppState>>,
    range: EquityRange,
    message: String,
) {
    let mut state = shared.borrow_mut();
    if state.equity_view.range != range || !state.equity_view.benchmark {
        return;
    }
    state.account.benchmark_loading = false;
    state.account.benchmark_error = Some(message);
    drop(state);
    ui.equity_chart.queue_draw();
    ui.performance.populate(&shared.borrow());
}
