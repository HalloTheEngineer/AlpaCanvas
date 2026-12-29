//! Developer actions and status for the Settings window and the appearance
//! settings that apply straight to the shell.

use super::helpers::{apply_theme, editor, refresh_settings};
use super::registry::{StatusContext, StatusEntry};
use super::{
    simple_action, string_action, with_handles, SETTINGS, SETTINGS_REFRESH, SETTINGS_STACK,
};
use crate::gui::persist::persist;
use crate::gui::{chrome, settings, theme, theme_editor, ui_state};
use alpa_theme::{Color, Token};
use gtk4::prelude::*;
use std::path::Path;
use std::rc::Rc;

/// The Settings window and the appearance scales a screenshot check reads.
pub(super) fn status(ctx: &StatusContext) -> Vec<StatusEntry> {
    let (font, numeric_font, scale, font_apply_all, ui_scale) = {
        let state = ctx.state.borrow();
        (
            state.settings.font.as_str(),
            state.settings.numeric_font.as_str(),
            state.settings.text_scale,
            state.settings.font_apply_all,
            state.settings.ui_scale,
        )
    };
    let settings_open = SETTINGS.with(|slot| slot.borrow().is_some());
    let settings_page = SETTINGS_STACK.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|stack| settings::current_page(stack))
    });
    vec![
        (
            "settings",
            serde_json::json!({
                "open": settings_open,
                "page": settings_page,
                "search": settings::settings_search::dev_status(),
                "ai": settings::ai::dev_status(),
            }),
        ),
        ("font", serde_json::json!(font)),
        ("numeric_font", serde_json::json!(numeric_font)),
        ("text_scale", serde_json::json!(scale)),
        ("font_apply_all", serde_json::json!(font_apply_all)),
        ("ui_scale", serde_json::json!(ui_scale)),
    ]
}

pub(super) fn register(app: &gtk4::Application) {
    string_action(app, "dev-set-font", |value| {
        let Some(preset) = ui_state::FontPreset::parse(value) else {
            tracing::warn!(%value, "unknown font preset");
            return;
        };
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.settings.font == preset {
                    return;
                }
                state.settings.font = preset;
            }
            theme::install_for(&theme::active(), &handles.state.borrow());
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
            refresh_settings();
        });
    });
    string_action(app, "dev-set-font-apply-all", |value| {
        let enabled = !matches!(value.trim(), "off" | "false" | "0");
        with_handles(|handles| {
            handles.state.borrow_mut().settings.font_apply_all = enabled;
            theme::install_for(&theme::active(), &handles.state.borrow());
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
        });
    });
    string_action(app, "dev-set-ui-scale", |value| {
        let Ok(scale) = value.trim().parse::<u16>() else {
            tracing::warn!(%value, "invalid UI scale");
            return;
        };
        if !ui_state::UI_SCALES.contains(&scale) {
            tracing::warn!(%value, "unsupported UI scale");
            return;
        }
        with_handles(|handles| {
            handles.state.borrow_mut().settings.ui_scale = scale;
            theme::install_for(&theme::active(), &handles.state.borrow());
            let (width, height) = chrome::scaled_size(
                handles.window.upcast_ref(),
                crate::gui::app::WINDOW_MIN_WIDTH,
                crate::gui::app::WINDOW_MIN_HEIGHT,
            );
            handles.window.set_size_request(width, height);
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
        });
    });
    string_action(app, "dev-set-numeric-font", |value| {
        let Some(numeric) = ui_state::NumericFont::parse(value) else {
            tracing::warn!(%value, "unknown numeric font");
            return;
        };
        with_handles(|handles| {
            {
                let mut state = handles.state.borrow_mut();
                if state.settings.numeric_font == numeric {
                    return;
                }
                state.settings.numeric_font = numeric;
            }
            theme::install_for(&theme::active(), &handles.state.borrow());
            theme::queue_redraw();
            persist(&handles.options, &handles.state);
            refresh_settings();
        });
    });
    string_action(app, "dev-open-theme-editor", |value| {
        with_handles(|handles| {
            let refresh = SETTINGS_REFRESH
                .with(|slot| slot.borrow().clone())
                .unwrap_or_else(|| Rc::new(|| {}));
            let id = value.trim();
            let edit = if id.is_empty() || id == "new" {
                None
            } else {
                Some(id)
            };
            theme_editor::open(
                &handles.window,
                &handles.state,
                &handles.options,
                edit,
                refresh,
            );
        });
    });
    string_action(app, "dev-set-token", |value| {
        let Some((token, color)) = value.split_once('=') else {
            tracing::warn!(%value, "dev-set-token expects token=#rrggbb");
            return;
        };
        let Some(token) = Token::from_id(token.trim()) else {
            tracing::warn!(%value, "unknown theme token");
            return;
        };
        let color = match Color::parse(color.trim()) {
            Ok(color) => color,
            Err(error) => {
                tracing::warn!(%error, "invalid theme color");
                return;
            }
        };
        let Some(handle) = editor() else {
            tracing::warn!("dev-set-token needs an open theme editor");
            return;
        };
        (handle.set_token)(token, color);
    });
    string_action(app, "dev-save-theme", |value| {
        if let Some(handle) = editor() {
            (handle.save)(value.trim());
        }
    });
    simple_action(app, "dev-cancel-editor", || {
        if let Some(handle) = editor() {
            (handle.cancel)();
        }
    });
    simple_action(app, "dev-close-editor", || {
        if let Some(handle) = editor() {
            handle.window.close();
        }
    });
    string_action(app, "dev-set-theme", |value| {
        with_handles(|handles| apply_theme(&handles.options, &handles.state, value.trim()));
    });
    string_action(app, "dev-import-theme", |value| {
        with_handles(
            |handles| match theme::import_file(&handles.options, Path::new(value)) {
                Ok(id) => apply_theme(&handles.options, &handles.state, &id),
                Err(error) => tracing::warn!(%error, path = %value, "theme import failed"),
            },
        );
    });
    string_action(app, "dev-export-theme", |value| {
        with_handles(|handles| {
            let id = handles.state.borrow().settings.theme.clone();
            match theme::export_file(&handles.options, &id, Path::new(value)) {
                Ok(()) => tracing::info!(path = %value, "theme exported"),
                Err(error) => tracing::warn!(%error, path = %value, "theme export failed"),
            }
        });
    });
    string_action(app, "dev-export-active", |value| {
        match theme::active().to_toml() {
            Ok(body) => {
                if let Err(error) = std::fs::write(value, body) {
                    tracing::warn!(%error, path = %value, "active theme export failed");
                }
            }
            Err(error) => tracing::warn!(%error, "active theme export failed"),
        }
    });
}
