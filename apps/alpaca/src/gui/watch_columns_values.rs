//! The watchlist's metric columns: their values, the refresh hook that fills
//! them, and the developer status snapshot for the table's layout.

use crate::gui::app::WatchRows;
use crate::gui::state as ui_state;
use crate::gui::watchlist_row;
use crate::gui::AppState;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use super::watch_columns::WatchColumnHeader;
use ui_state::WatchColumn;

/// Fill the metric columns from the watchlist metric snapshot.
pub(crate) fn paint_metrics(rows: &WatchRows, state: &AppState) {
    for entry in rows.borrow().values() {
        paint_row(entry, state);
    }
}

fn paint_row(entry: &watchlist_row::WatchRow, state: &AppState) {
    let metric = state.watchlist.metrics.rows.get(&entry.symbol);
    entry.set_metric(
        WatchColumn::Volume,
        &alpa_domain::format_amount(metric.and_then(|row| row.volume)),
    );
    entry.set_metric(
        WatchColumn::AverageVolume,
        &alpa_domain::format_amount(metric.and_then(|row| row.average_volume)),
    );
    entry.set_metric(
        WatchColumn::RelativeVolume,
        &alpa_domain::format_number(metric.and_then(|row| row.relative_volume)),
    );
    entry.set_metric(
        WatchColumn::MarketCap,
        &alpa_domain::format_amount(metric.and_then(|row| row.market_cap)),
    );
}

thread_local! {
    /// The metric refresh finishes off the watchlist, so it asks the panel to
    /// repaint instead of reaching across modules.
    static METRICS_PAINT: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    /// The live header and rows, read by the developer status snapshot.
    pub(crate) static PROBE: RefCell<Option<(WatchColumnHeader, WatchRows)>> = const { RefCell::new(None) };
}

pub(crate) fn install_metrics_paint(paint: Rc<dyn Fn()>) {
    METRICS_PAINT.with(|slot| *slot.borrow_mut() = Some(paint));
}

/// Called when the watchlist metrics land.
pub(crate) fn metrics_changed() {
    let paint = METRICS_PAINT.with(|slot| slot.borrow().clone());
    if let Some(paint) = paint {
        paint();
    }
}

/// The developer status snapshot: what the saved preferences ask for and what
/// the header and first row actually show.
pub(crate) fn status_json(state: &AppState) -> serde_json::Value {
    let columns = &state.settings.watch_columns;
    let keys = |list: &[WatchColumn]| list.iter().map(|column| column.key()).collect::<Vec<_>>();
    let (header, row, volume_rows) = PROBE.with(|slot| {
        let slot = slot.borrow();
        match slot.as_ref() {
            Some((header, rows)) => {
                let rows = rows.borrow();
                (
                    grid_headers(&header.grid),
                    rows.values().next().map(row_keys).unwrap_or_default(),
                    // Rows whose volume cell received a value from the metric
                    // snapshot, which proves the column is more than a heading.
                    rows.values()
                        .filter(|entry| {
                            entry
                                .cells
                                .get(&WatchColumn::Volume)
                                .is_some_and(|cell| cell.text() != "—")
                        })
                        .count(),
                )
            }
            None => (Vec::new(), Vec::new(), 0),
        }
    });
    let geometry = PROBE.with(|slot| {
        let slot = slot.borrow();
        let Some((header, _)) = slot.as_ref() else {
            return serde_json::Value::Null;
        };
        let Some(window) = header.bar.root().and_downcast::<gtk4::Window>() else {
            return serde_json::Value::Null;
        };
        let Some(bar) = header.bar.compute_bounds(&window) else {
            return serde_json::Value::Null;
        };
        serde_json::json!({
            "bar": {
                "x": f64::from(bar.x()),
                "y": f64::from(bar.y()),
                "width": f64::from(bar.width()),
                "height": f64::from(bar.height()),
            },
            "cells": header
                .cell_centers()
                .into_iter()
                .map(|(column, x, y)| {
                    serde_json::json!({ "key": column.key(), "x": x, "y": y })
                })
                .collect::<Vec<_>>(),
        })
    });
    serde_json::json!({
        "order": keys(&columns.order()),
        "geometry": geometry,
        "visible": keys(&columns.visible()),
        "hidden": keys(&columns.hidden),
        "needs_metrics": columns.needs_metrics(),
        "menu": crate::gui::watch_columns_menu::menu_open(),
        "header": header,
        "row": row,
        "volume_rows": volume_rows,
    })
}

/// The columns attached to the first row, read from the grid itself so the
/// snapshot proves the widgets moved and not just the preference.
fn row_keys(entry: &watchlist_row::WatchRow) -> Vec<&'static str> {
    let mut keys = Vec::new();
    let mut index = 1;
    while let Some(child) = entry.grid.child_at(index, 0) {
        let column = entry
            .cells
            .iter()
            .find(|(_, cell)| cell.upcast_ref::<gtk4::Widget>() == &child)
            .map(|(column, _)| column.key());
        if let Some(column) = column {
            keys.push(column);
        }
        index += 1;
    }
    keys
}

/// The heading text of each attached cell, read from the grid itself so the
/// snapshot proves the widgets moved and not just the preference.
fn grid_headers(grid: &gtk4::Grid) -> Vec<String> {
    let mut headers = Vec::new();
    let mut index = 1;
    while let Some(child) = grid.child_at(index, 0) {
        if let Some(label) = child.downcast_ref::<gtk4::Label>() {
            headers.push(label.text().to_string());
        }
        index += 1;
    }
    headers
}

/// Applies one column configuration to the live table.
type ColumnApply = Rc<dyn Fn(ui_state::WatchColumns)>;

thread_local! {
    /// The panel's column handler, so a developer action changes the table the
    /// same way the header menu does.
    static APPLY: RefCell<Option<ColumnApply>> = const { RefCell::new(None) };
}

pub(crate) fn install_apply(apply: ColumnApply) {
    APPLY.with(|slot| *slot.borrow_mut() = Some(apply));
}

/// Developer action: change the saved columns and show the result.
///
/// One or more `;`-separated operations: `show=volume`, `hide=change`,
/// `order=volume,last,change`, `move=volume:first`, `reset`.
pub(crate) fn dev_apply(state: &Rc<RefCell<AppState>>, spec: &str) -> bool {
    let mut columns = state.borrow().settings.watch_columns.clone();
    for part in spec.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if part == "reset" {
            columns.reset_columns();
            continue;
        }
        let Some((key, value)) = part.split_once('=') else {
            return false;
        };
        match key.trim() {
            "show" | "hide" => {
                let hidden = key.trim() == "hide";
                for name in value.split(',') {
                    let Some(column) = WatchColumn::parse(name) else {
                        return false;
                    };
                    columns.set_hidden(column, hidden);
                }
            }
            "order" => {
                let mut order = Vec::new();
                for name in value.split(',') {
                    let Some(column) = WatchColumn::parse(name) else {
                        return false;
                    };
                    if column == WatchColumn::Symbol || order.contains(&column) {
                        return false;
                    }
                    order.push(column);
                }
                if order.is_empty() {
                    return false;
                }
                columns.order = order;
            }
            "move" => {
                let Some((name, target)) = value.split_once(':') else {
                    return false;
                };
                let Some(column) = WatchColumn::parse(name) else {
                    return false;
                };
                let before = match target.trim() {
                    "first" => columns.order().first().copied(),
                    "last" => None,
                    name => match WatchColumn::parse(name) {
                        Some(target) if target != WatchColumn::Symbol => Some(target),
                        _ => return false,
                    },
                };
                columns.move_column(column, before);
            }
            _ => return false,
        }
    }
    if columns == state.borrow().settings.watch_columns {
        return true;
    }
    let apply = APPLY.with(|slot| slot.borrow().clone());
    match apply {
        Some(apply) => {
            apply(columns);
            true
        }
        None => false,
    }
}
