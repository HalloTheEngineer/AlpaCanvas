//! Watchlist symbol unions and row selection helpers.

use super::*;

pub(crate) fn watchlist_union(lists: &[ui_state::Watchlist]) -> Vec<String> {
    let mut symbols = Vec::new();
    for list in lists {
        for symbol in &list.symbols {
            if !symbols.contains(symbol) {
                symbols.push(symbol.clone());
            }
        }
    }
    symbols
}

pub(crate) fn select_symbol_rows(
    symbol: &str,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let watches = watches.borrow();
    let rows = rows.borrow();
    for (id, ui) in watches.iter() {
        if let Some(entry) = rows.get(&(*id, symbol.to_string())) {
            ui.list_box.select_row(Some(&entry.row));
        } else {
            ui.list_box.unselect_all();
        }
    }
}
