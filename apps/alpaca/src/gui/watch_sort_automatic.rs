//! Automatic watchlist re-sorts driven by quotes and metric snapshots.

use crate::gui::watch_sort_ui;
use crate::gui::{watch_sort, watchlist_motion, AppState, WatchListUi};
use gtk4::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// Invalidate live sorting without disturbing an unchanged visible list.
/// Actual order changes reuse the explicit-sort FLIP transition.
pub(crate) fn invalidate(
    state: &Rc<RefCell<AppState>>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
) {
    let dragging = watches.borrow().values().any(|ui| ui.dragging.get());
    let immediate = {
        let state = state.borrow();
        state.watchlist.sort.field == watch_sort::WatchSortField::Manual
            || !watchlist_motion::enabled(&state)
    } || dragging;
    if immediate {
        watch_sort_ui::invalidate(watches);
        return;
    }

    let before = watchlist_motion::capture(watches);
    for ui in watches.borrow().values() {
        // Hidden pages have no meaningful visual starting position. Cancel any
        // older page motion and apply their new logical order immediately.
        if !ui.list_box.is_mapped() {
            watchlist_motion::cancel(&ui.list_box, &ui.motion);
        }
        // Do not cancel here: animate_sorted leaves unchanged lists alone, so
        // an unrelated quote flush cannot interrupt an ongoing row swap.
        ui.list_box.invalidate_sort();
    }
    watchlist_motion::animate_sorted(watches, before);
}
