//! Opening and closing the screener tab.

use crate::gui::search::SearchActivation;
use crate::gui::{screener, tabs, AppState};
use alpa_client::ResolveOptions;
use gtk4::ApplicationWindow;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn close_panel(state: &Rc<RefCell<AppState>>) {
    screener::set_refresh(None);
    screener::invalidate(state);
}

/// Open the screener as a workspace tab.
pub(crate) fn open(
    _parent: &ApplicationWindow,
    _state: &Rc<RefCell<AppState>>,
    _activation: &SearchActivation,
    _options: &ResolveOptions,
) {
    tabs::open_screener();
}
