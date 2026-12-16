//! Developer-only heatmap actions for automated verification.

use super::*;

/// Developer action: switch the open heatmap window to a saved source id.
pub(crate) fn dev_select(id: &str) {
    OPEN.with(|slot| {
        let Some(window) = slot.borrow().clone() else {
            return;
        };
        let store = window.store.borrow().clone();
        if let Some(source) = HeatmapSource::parse(id, &store) {
            select_source(&window, source);
        }
    });
}

/// Developer action: activate the tile for a ticker or qualified symbol.
pub(crate) fn dev_activate(value: &str) {
    OPEN.with(|slot| {
        let Some(window) = slot.borrow().clone() else {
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
    });
}

/// Developer action: close the heatmap window.
pub(crate) fn dev_close() {
    let window = OPEN.with(|slot| slot.borrow().clone());
    if let Some(window) = window {
        window.window.close();
    }
}

/// Developer action: open the custom heatmap editor from the current map.
pub(crate) fn dev_open_editor() {
    OPEN.with(|slot| {
        if let Some(window) = slot.borrow().clone() {
            editor::open_editor(&window, None);
        }
    });
}
