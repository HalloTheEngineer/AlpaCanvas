//! Opening and closing the screener tab.

use super::*;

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
