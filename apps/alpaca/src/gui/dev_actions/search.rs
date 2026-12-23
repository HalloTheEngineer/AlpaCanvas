//! Developer actions for the global asset-search modal.

use super::{simple_action, string_action};
use crate::gui::search::SearchCategory;
use gtk4::{glib, prelude::*};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone)]
pub(crate) struct SearchHandle {
    pub(crate) entry: gtk4::Entry,
    pub(crate) open: Rc<dyn Fn()>,
    pub(crate) close: Rc<dyn Fn()>,
    pub(crate) clear: Rc<dyn Fn()>,
    pub(crate) set_category: Rc<dyn Fn(SearchCategory)>,
    pub(crate) status: Rc<dyn Fn() -> serde_json::Value>,
}

thread_local! {
    static SEARCH: RefCell<Option<SearchHandle>> = const { RefCell::new(None) };
}

pub(crate) fn register_search(handle: SearchHandle) {
    SEARCH.with(|slot| *slot.borrow_mut() = Some(handle));
}

fn handle() -> Option<SearchHandle> {
    SEARCH.with(|slot| slot.borrow().clone())
}

pub(super) fn register(app: &gtk4::Application) {
    string_action(app, "dev-search", |value| {
        if let Some(handle) = handle() {
            (handle.open)();
            handle.entry.set_text(value);
            handle.entry.grab_focus();
        }
    });
    simple_action(app, "dev-activate-search", || {
        if let Some(handle) = handle() {
            glib::timeout_add_local_once(std::time::Duration::from_millis(1_500), move || {
                handle.entry.emit_by_name::<()>("activate", &[]);
            });
        }
    });
    simple_action(app, "dev-close-search", || {
        if let Some(handle) = handle() {
            (handle.close)();
        }
    });
    simple_action(app, "dev-clear-search", || {
        if let Some(handle) = handle() {
            (handle.clear)();
        }
    });
    string_action(app, "dev-search-category", |value| {
        if let (Some(handle), Some(category)) = (handle(), SearchCategory::parse(value)) {
            (handle.set_category)(category);
        }
    });
}

pub(super) fn status() -> serde_json::Value {
    SEARCH.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|search| (search.status)())
            .unwrap_or(serde_json::Value::Null)
    })
}
