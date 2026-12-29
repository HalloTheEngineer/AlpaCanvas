//! Table row activation wiring, kept out of the main layout module.

use crate::gui::watchlist::activate_symbol;
use crate::gui::AppState;
use crate::gui::{WatchListUi, WatchRows};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{DrawingArea, Label, ListBox};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[allow(clippy::too_many_arguments)]
pub(crate) fn install(
    positions_list: &ListBox,
    orders_list: &ListBox,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
    options: &ResolveOptions,
) {
    for list in [positions_list, orders_list] {
        list.set_tooltip_text(Some(
            "Click to show on a Chart\nMiddle-click to open a new Chart tab",
        ));
        let st = state.clone();
        let ensure = ensure_chart.clone();
        let label = symbol_label.clone();
        let area = chart.clone();
        let options = options.clone();
        let watches = watches.clone();
        let rows = rows.clone();
        list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            activate_symbol(
                &symbol, &st, &label, &area, &ensure, &watches, &rows, &options,
            );
        });
    }

    for list in [positions_list, orders_list] {
        let watches = watches.clone();
        let rows = rows.clone();
        crate::gui::widgets::on_list_middle_click(list, move |row| {
            let symbol = row.widget_name().to_string();
            if !symbol.is_empty() {
                super::watchlist_rows::activate_symbol_in_new_tab(&symbol, &watches, &rows);
            }
        });
    }
}
