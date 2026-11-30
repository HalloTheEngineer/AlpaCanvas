//! drawing actions.

use super::*;

pub(crate) fn save_drawings_now(options: &ResolveOptions, state: &AppState) {
    if let Err(error) = drawings::save(options, &state.drawings) {
        tracing::warn!(%error, "saving drawings failed");
    }
}

pub(crate) fn undo_drawing(state: &mut AppState) -> bool {
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let changed = drawings::undo(
        &mut state.drawings,
        &symbol,
        timeframe,
        &mut state.drawing_undo,
        &mut state.drawing_redo,
    );
    if changed {
        state.selected_drawing = None;
        state.drawing_draft = None;
    }
    changed
}

pub(crate) fn redo_drawing(state: &mut AppState) -> bool {
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let changed = drawings::redo(
        &mut state.drawings,
        &symbol,
        timeframe,
        &mut state.drawing_undo,
        &mut state.drawing_redo,
    );
    if changed {
        state.selected_drawing = None;
        state.drawing_draft = None;
    }
    changed
}

pub(crate) fn delete_selected_drawing(state: &mut AppState) -> bool {
    tracing::debug!(selected = state.selected_drawing, "delete selected drawing");
    let Some(index) = state.selected_drawing else {
        return false;
    };
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let before = state.drawings.get(&symbol, timeframe).to_vec();
    if index >= before.len() {
        state.selected_drawing = None;
        return false;
    }
    let mut next = before.clone();
    next.remove(index);
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    state.drawings.set(&symbol, timeframe, next);
    state.selected_drawing = None;
    true
}

pub(crate) fn style_selected_drawing(
    state: &mut AppState,
    color: Option<u8>,
    dashed: Option<bool>,
    width: Option<u8>,
) -> bool {
    let Some(index) = state.selected_drawing else {
        return false;
    };
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let before = state.drawings.get(&symbol, timeframe).to_vec();
    let mut next = before.clone();
    let Some(drawing) = next.get_mut(index) else {
        return false;
    };
    drawing.apply_style(color, dashed, width);
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    state.drawings.set(&symbol, timeframe, next);
    true
}

pub(crate) fn clear_drawings(state: &mut AppState) -> bool {
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let before = state.drawings.get(&symbol, timeframe).to_vec();
    if before.is_empty() {
        return false;
    }
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    state.drawings.set(&symbol, timeframe, Vec::new());
    state.selected_drawing = None;
    state.drawing_draft = None;
    true
}
