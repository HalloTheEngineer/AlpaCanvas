//! drawing actions.

use crate::gui::{drawings, AppState};
use alpa_client::ResolveOptions;

pub(crate) fn save_drawings_now(options: &ResolveOptions, state: &AppState) {
    if let Err(error) = drawings::save(options, &state.drawings.store) {
        tracing::warn!(%error, "saving drawings failed");
    }
}

pub(crate) fn undo_drawing(state: &mut AppState) -> bool {
    let symbol = state.selection.symbol.clone();
    let timeframe = state.selection.timeframe;
    let changed = drawings::undo(
        &mut state.drawings.store,
        &symbol,
        timeframe,
        &mut state.drawings.undo,
        &mut state.drawings.redo,
    );
    if changed {
        state.drawings.selected = None;
        state.drawings.draft = None;
    }
    changed
}

pub(crate) fn redo_drawing(state: &mut AppState) -> bool {
    let symbol = state.selection.symbol.clone();
    let timeframe = state.selection.timeframe;
    let changed = drawings::redo(
        &mut state.drawings.store,
        &symbol,
        timeframe,
        &mut state.drawings.undo,
        &mut state.drawings.redo,
    );
    if changed {
        state.drawings.selected = None;
        state.drawings.draft = None;
    }
    changed
}

pub(crate) fn delete_selected_drawing(state: &mut AppState) -> bool {
    tracing::debug!(
        selected = state.drawings.selected,
        "delete selected drawing"
    );
    let Some(index) = state.drawings.selected else {
        return false;
    };
    let symbol = state.selection.symbol.clone();
    let timeframe = state.selection.timeframe;
    let before = state.drawings.store.get(&symbol, timeframe).to_vec();
    if index >= before.len() {
        state.drawings.selected = None;
        return false;
    }
    let mut next = before.clone();
    next.remove(index);
    drawings::remember(&mut state.drawings.undo, &mut state.drawings.redo, before);
    state.drawings.store.set(&symbol, timeframe, next);
    state.drawings.selected = None;
    true
}

pub(crate) fn style_selected_drawing(
    state: &mut AppState,
    color: Option<u8>,
    dashed: Option<bool>,
    width: Option<u8>,
) -> bool {
    let Some(index) = state.drawings.selected else {
        return false;
    };
    let symbol = state.selection.symbol.clone();
    let timeframe = state.selection.timeframe;
    let before = state.drawings.store.get(&symbol, timeframe).to_vec();
    let mut next = before.clone();
    let Some(drawing) = next.get_mut(index) else {
        return false;
    };
    drawing.apply_style(color, dashed, width);
    drawings::remember(&mut state.drawings.undo, &mut state.drawings.redo, before);
    state.drawings.store.set(&symbol, timeframe, next);
    true
}

pub(crate) fn clear_drawings(state: &mut AppState) -> bool {
    let symbol = state.selection.symbol.clone();
    let timeframe = state.selection.timeframe;
    let before = state.drawings.store.get(&symbol, timeframe).to_vec();
    if before.is_empty() {
        return false;
    }
    drawings::remember(&mut state.drawings.undo, &mut state.drawings.redo, before);
    state.drawings.store.set(&symbol, timeframe, Vec::new());
    state.drawings.selected = None;
    state.drawings.draft = None;
    true
}
