//! Developer-only D-Bus actions for driving the UI during verification.
//!
//! Enabled with `ALPA_DEV_ACTIONS=1`; inert otherwise. They let screenshots and
//! end-to-end checks exercise real handlers without synthetic pointer input.

use crate::gui::search::SearchActivation;
use crate::gui::AppState;
use crate::gui::{developer, tabs};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{Application, ApplicationWindow};
use std::cell::RefCell;
use std::rc::Rc;

use self::helpers::{simple_action, string_action};
use alpa_theme::{Color, Token};
use std::path::Path;

mod ai;
mod appearance;
mod calendar;
mod chart;
mod heatmap_dev;
mod helpers;
mod indicator_actions;
mod movers;
mod news_actions;
mod overview_actions;
mod registry;
mod research_actions;
mod screener;
mod scroll;
mod search;
mod settings_ui;
mod status;
mod summary;
mod tab_actions;
mod ui;
pub(crate) mod watch;
pub(crate) use helpers::{
    clear_editor, clear_settings, register_editor, register_settings, set_settings_refresh,
};
use registry::StatusContext;
pub(crate) use search::{register_search, SearchHandle};
pub(crate) use ui::install_handles;
pub(crate) use ui::{register_ui, with_handles, with_ui, Handles};

thread_local! {
    static EDITOR: RefCell<Option<EditorHandle>> = const { RefCell::new(None) };
    static SETTINGS: RefCell<Option<gtk4::Window>> = const { RefCell::new(None) };
    static SETTINGS_STACK: RefCell<Option<gtk4::Stack>> = const { RefCell::new(None) };
    static SETTINGS_REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static SCREENER: RefCell<Option<SearchActivation>> = const { RefCell::new(None) };
    static HEATMAP: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static WATCH_PICKER: RefCell<Option<gtk4::MenuButton>> = const { RefCell::new(None) };
}

pub(crate) struct EditorHandle {
    pub window: gtk4::Window,
    pub set_token: Rc<dyn Fn(Token, Color)>,
    pub save: Rc<dyn Fn(&str)>,
    pub cancel: Rc<dyn Fn()>,
}

pub(crate) fn register_screener(activation: SearchActivation) {
    SCREENER.with(|slot| *slot.borrow_mut() = Some(activation));
}

pub(crate) fn register_heatmap(open: Rc<dyn Fn()>) {
    HEATMAP.with(|slot| *slot.borrow_mut() = Some(open));
}

/// Keep the watchlist picker reachable so screenshots can open it by name.
pub(crate) fn register_watch_picker(picker: &gtk4::MenuButton) {
    if !enabled() {
        return;
    }
    WATCH_PICKER.with(|slot| *slot.borrow_mut() = Some(picker.clone()));
}

pub(crate) fn enabled() -> bool {
    std::env::var("ALPA_DEV_ACTIONS").as_deref() == Ok("1")
}

pub(crate) fn install(
    app: &Application,
    window: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    if !enabled() {
        return;
    }
    eprintln!("AlpaCanvas developer actions enabled (ALPA_DEV_ACTIONS=1)");
    for feature in registry::features() {
        if let Some(register) = feature.actions {
            register(app);
        }
    }
    install_handles(Handles {
        window: window.clone(),
        state: state.clone(),
        options: options.clone(),
    });

    simple_action(app, "dev-open-devtools", || {
        with_handles(|handles| developer::open(&handles.window, &handles.state));
    });
    string_action(app, "dev-export-network", |value| {
        with_handles(|handles| {
            match handles
                .state
                .borrow()
                .core
                .network
                .export_jsonl(Path::new(value))
            {
                Ok(count) => eprintln!("network events exported: {count}"),
                Err(error) => tracing::warn!(%error, "network export failed"),
            }
        });
    });
    simple_action(app, "dev-close-window", || {
        with_handles(|handles| handles.window.close());
    });
    string_action(app, "dev-status", |value| {
        with_handles(|handles| {
            let context = StatusContext {
                state: &handles.state,
                window: &handles.window,
            };
            let status = status::build(&context);
            match serde_json::to_string_pretty(&status) {
                Ok(body) => {
                    if let Err(error) = std::fs::write(value, body) {
                        tracing::warn!(%error, path = %value, "dev-status write failed");
                    }
                }
                Err(error) => tracing::warn!(%error, "dev-status encode failed"),
            }
        });
    });
}
