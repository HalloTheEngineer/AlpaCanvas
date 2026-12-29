//! Developer-only heatmap actions for automated verification.

use crate::gui::heatmap::{activate_tile, editor, select_source, HeatmapSource};

/// Developer action: switch the open heatmap window to a saved source id.
pub(crate) fn dev_select(id: &str) {
    let Some(window) = crate::gui::tabs::heatmap_view() else {
        return;
    };
    let store = window.store.borrow().clone();
    if let Some(source) = HeatmapSource::parse(id, &store) {
        select_source(&window, source);
    }
}

/// Developer action: activate the tile for a ticker or qualified symbol.
pub(crate) fn dev_activate(value: &str) {
    let Some(window) = crate::gui::tabs::heatmap_view() else {
        return;
    };
    let index = window.state.borrow().data.as_ref().and_then(|data| {
        data.tiles.iter().position(|tile| {
            tile.ticker.eq_ignore_ascii_case(value) || tile.symbol.eq_ignore_ascii_case(value)
        })
    });
    if let Some(index) = index {
        activate_tile(&window, index);
    }
}

/// Developer action: close the heatmap window.
pub(crate) fn dev_close() {
    crate::gui::tabs::close_heatmap();
}

/// Developer action: open the custom heatmap editor from the current map.
pub(crate) fn dev_open_editor() {
    if let Some(window) = crate::gui::tabs::heatmap_view() {
        editor::open_editor(&window, None);
    }
}
