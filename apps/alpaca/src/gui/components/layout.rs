//! Layout primitives: clearing, responsive flows, metrics, and detail grids.

use super::text::{classes, label};
use gtk4::prelude::*;
use gtk4::{pango, Align, Box as GtkBox, FlowBox, Grid, Label, Orientation};

/// Remove every child from a container.
pub(crate) fn clear(container: &GtkBox) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
}

/// Responsive flow that reflows instead of forcing horizontal scrolling.
pub(crate) fn flow(max_columns: u32) -> FlowBox {
    let widget = FlowBox::new();
    widget.add_css_class("ui-flow");
    widget.set_selection_mode(gtk4::SelectionMode::None);
    widget.set_column_spacing(10);
    widget.set_row_spacing(10);
    widget.set_homogeneous(true);
    widget.set_min_children_per_line(1);
    widget.set_max_children_per_line(max_columns);
    widget.set_hexpand(true);
    widget
}

/// Flow with one extra screen-specific class for diagnostics or styling.
pub(crate) fn flow_class(max_columns: u32, extra: &str) -> FlowBox {
    let widget = flow(max_columns);
    classes(&widget, extra);
    widget
}

/// Attach a flow child so cards stretch to their column width.
pub(crate) fn flow_append(flow: &FlowBox, child: &GtkBox) {
    let index = flow.observe_children().n_items();
    flow.append(child);
    if let Some(item) = flow.child_at_index(index as i32) {
        item.add_css_class("ui-flow-child");
        item.set_hexpand(true);
        item.set_halign(Align::Fill);
    }
}

/// Compact label-over-value tile.
pub(crate) fn metric_tile(name: &str, value: &str) -> GtkBox {
    let tile = GtkBox::new(Orientation::Vertical, 3);
    tile.add_css_class("ui-metric-tile");
    tile.set_hexpand(true);
    tile.append(&label(name, "ui-metric-label"));
    let value_label = label(value, "ui-metric-value");
    value_label.add_css_class("ui-number");
    value_label.set_selectable(true);
    value_label.set_ellipsize(pango::EllipsizeMode::End);
    value_label.set_tooltip_text(Some(value));
    tile.append(&value_label);
    tile
}

/// Fixed-width metric grid used where reflow is not desired.
pub(crate) fn metric_tiles(rows: &[(&str, String)]) -> Grid {
    let grid = Grid::new();
    grid.add_css_class("ui-metric-grid");
    grid.set_column_spacing(8);
    grid.set_row_spacing(8);
    grid.set_column_homogeneous(true);
    grid.set_hexpand(true);
    for (index, (name, value)) in rows.iter().enumerate() {
        grid.attach(
            &metric_tile(name, value),
            (index % 2) as i32,
            (index / 2) as i32,
            1,
            1,
        );
    }
    grid
}

/// Reflowing metric tiles.
pub(crate) fn metric_flow(rows: &[(&str, String)], max_columns: u32) -> FlowBox {
    let widget = flow_class(max_columns, "ui-metric-flow");
    for (name, value) in rows {
        let tile = metric_tile(name, value);
        tile.set_size_request(200, -1);
        flow_append(&widget, &tile);
    }
    widget
}

/// Two-column key/value grid.
pub(crate) fn detail_grid(rows: &[(&str, String)]) -> Grid {
    let grid = Grid::new();
    grid.add_css_class("ui-detail-grid");
    grid.set_column_spacing(14);
    grid.set_row_spacing(9);
    grid.set_hexpand(true);
    for (index, (name, value)) in rows.iter().enumerate() {
        let key = label(name, "ui-detail-label");
        key.set_wrap(true);
        key.set_hexpand(true);
        let value_label: Label = label(value, "ui-detail-value");
        value_label.set_xalign(1.0);
        value_label.set_halign(Align::End);
        value_label.set_hexpand(true);
        value_label.set_selectable(true);
        value_label.set_ellipsize(pango::EllipsizeMode::End);
        value_label.set_tooltip_text(Some(value));
        grid.attach(&key, 0, index as i32, 1, 1);
        grid.attach(&value_label, 1, index as i32, 1, 1);
    }
    grid
}
