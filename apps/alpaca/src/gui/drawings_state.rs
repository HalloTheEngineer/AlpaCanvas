//! Drawing state for the chart: the saved store, the active tool, the draft
//! being placed, and the undo/redo history.

use crate::gui::drawings::{Drawing, DrawingDraft, DrawingDrag, DrawingStore, DrawingTool};

#[derive(Default)]
pub struct DrawingsState {
    /// Drawings saved per symbol and timeframe.
    pub store: DrawingStore,
    pub tool: DrawingTool,
    pub draft: Option<DrawingDraft>,
    pub drag: Option<DrawingDrag>,
    /// Index of the selected drawing in the current series.
    pub selected: Option<usize>,
    pub undo: Vec<Vec<Drawing>>,
    pub redo: Vec<Vec<Drawing>>,
}
