//! Price-chart toolbar, replay row, and chart stack assembly.

use crate::gui::{replay, volume_profile, AppState, PerformanceWidgets};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{DrawingArea, Label, Orientation, Stack};
use std::cell::RefCell;
use std::rc::Rc;

#[allow(clippy::too_many_arguments)]
pub(crate) fn build(
    state: &Rc<RefCell<AppState>>,
    chart: &DrawingArea,
    chart_stack: &Stack,
    performance: &PerformanceWidgets,
    price_controls: &gtk4::Box,
    equity_controls: &gtk4::Box,
    spacer: &gtk4::Box,
    hint: &Label,
    status: &Label,
    options: &ResolveOptions,
) -> gtk4::Box {
    let toolbar = gtk4::Box::new(Orientation::Horizontal, 6);
    toolbar.set_margin_top(8);
    toolbar.set_margin_bottom(4);
    toolbar.set_margin_start(8);
    toolbar.set_margin_end(8);
    toolbar.append(price_controls);
    toolbar.append(equity_controls);
    let volume_profile = volume_profile::controls::build(state, chart, options, status);
    toolbar.append(&volume_profile);
    toolbar.append(spacer);
    toolbar.append(hint);

    let chart_panel = gtk4::Box::new(Orientation::Vertical, 0);
    chart_panel.add_css_class("chart-panel");
    toolbar.add_css_class("chart-toolbar");
    hint.add_css_class("chart-hint");
    chart_panel.append(&toolbar);
    chart_panel.append(&replay::controls::build(state, chart, status));
    chart_panel.append(chart_stack);
    chart_panel.append(&performance.panel);
    chart_panel
}
