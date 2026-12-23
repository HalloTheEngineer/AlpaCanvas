//! Watchlist symbol unions and row selection helpers.

use super::*;
use crate::gui::chart_offset;

pub(crate) fn apply_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    options: &ResolveOptions,
) {
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    if symbol.contains(':') {
        let allowed = state.borrow().market_data == ui_state::MarketDataSource::TradingView;
        if !allowed {
            state.borrow_mut().status =
                format!("{symbol} needs the TradingView market-data source");
            return;
        }
    }
    ensure_chart();
    let mut st = state.borrow_mut();
    if st.selected == symbol {
        return;
    }
    super::replay::exit_context(&mut st);
    st.selected = symbol.clone();
    st.offset = chart_offset::latest(st.chart_candle_offset);
    crate::gui::chart_widget::cancel_motion(&mut st);
    st.price_range = None;
    st.measure = None;
    st.drawing_draft = None;
    st.selected_drawing = None;
    st.drawing_undo.clear();
    st.drawing_redo.clear();
    st.loading = true;
    let timeframe = st.timeframe;
    let _ = st.commands.try_send(Command::Select {
        symbol: symbol.clone(),
        timeframe,
    });
    drop(st);
    super::watchlist::sync_watchlist(state);
    symbol_label.set_text(&symbol);
    symbol_label.set_tooltip_text(Some(&symbol));
    chart.queue_draw();
    persist(options, state);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn activate_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
    options: &ResolveOptions,
) {
    apply_symbol(symbol, state, symbol_label, chart, ensure_chart, options);
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    select_symbol_rows(&symbol, watches, rows);
}

/// Open a symbol in a workspace Chart tab instead of rebinding the current one.
pub(crate) fn activate_symbol_in_new_tab(
    symbol: &str,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    if super::tabs::open_chart(&symbol) {
        select_symbol_rows(&symbol, watches, rows);
    }
}

pub(crate) fn install_new_tab_middle_click(
    list: &ListBox,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let watches = watches.clone();
    let rows = rows.clone();
    crate::gui::widgets::on_list_middle_click(list, move |row| {
        let symbol = row.widget_name().to_string();
        if !symbol.is_empty() {
            activate_symbol_in_new_tab(&symbol, &watches, &rows);
        }
    });
}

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
