//! Table row activation wiring, kept out of the main layout module.

use super::*;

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
}
