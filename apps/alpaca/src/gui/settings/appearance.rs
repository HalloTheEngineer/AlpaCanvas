//! Interface appearance, fonts, theme, layout, and motion settings.

use crate::gui::persist::persist;
use crate::gui::state as ui_state;
use crate::gui::{
    chrome, font_settings, logos, look_settings, motion_settings, theme, theme_settings,
    watch_settings, AppState,
};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{ApplicationWindow, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

use super::{section_label, settings_row};

pub(crate) fn build(
    parent: &ApplicationWindow,
    dialog: &gtk4::Window,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.append(&section_label("TEXT & FONTS"));
    let scale_dd = crate::gui::widgets::custom_drop_down(&["100%", "110%", "125%", "150%"]);
    scale_dd.set_valign(gtk4::Align::Center);
    let current_scale = state.borrow().settings.text_scale;
    let scale_index = ui_state::TEXT_SCALES
        .iter()
        .position(|value| *value == current_scale)
        .unwrap_or(0);
    scale_dd.set_selected(scale_index as u32);
    {
        let st = state.clone();
        let options = options.clone();
        scale_dd.connect_selected_notify(move |dropdown| {
            let Some(scale) = ui_state::TEXT_SCALES
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.settings.text_scale == scale {
                return;
            }
            state.settings.text_scale = scale;
            drop(state);
            theme::install_for(&theme::active(), &st.borrow());
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Text size",
        "Scales interface and drawing text immediately, independently of UI scale.",
        &scale_dd,
    ));

    let ui_labels = ui_state::UI_SCALES
        .iter()
        .map(|scale| format!("{scale}%"))
        .collect::<Vec<_>>();
    let ui_refs = ui_labels.iter().map(String::as_str).collect::<Vec<_>>();
    let ui_scale_dd = crate::gui::widgets::custom_drop_down(&ui_refs);
    ui_scale_dd.set_valign(gtk4::Align::Center);
    ui_scale_dd.set_selected(
        ui_state::UI_SCALES
            .iter()
            .position(|scale| *scale == state.borrow().settings.ui_scale)
            .unwrap_or(0) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        let parent = parent.clone();
        ui_scale_dd.connect_selected_notify(move |dropdown| {
            let Some(scale) = ui_state::UI_SCALES
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            {
                let mut state = st.borrow_mut();
                if state.settings.ui_scale == scale {
                    return;
                }
                state.settings.ui_scale = scale;
            }
            theme::install_for(&theme::active(), &st.borrow());
            let (width, height) = chrome::scaled_size(
                parent.upcast_ref(),
                crate::gui::app::WINDOW_MIN_WIDTH,
                crate::gui::app::WINDOW_MIN_HEIGHT,
            );
            parent.set_size_request(width, height);
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "UI scale",
        "Scales controls, spacing, icons, dialogs, and chart rendering. Text size stays independent.",
        &ui_scale_dd,
    ));

    let font_dd = crate::gui::widgets::custom_drop_down(
        &ui_state::FontPreset::ALL.map(|preset| preset.label()),
    );
    font_dd.set_valign(gtk4::Align::Center);
    font_dd.set_selected(
        ui_state::FontPreset::ALL
            .iter()
            .position(|preset| *preset == state.borrow().settings.font)
            .unwrap_or(0) as u32,
    );
    let family = state.borrow().settings.font.ui_family();
    let font_preview = font_settings::preview_label("Markets now · AlpaCanvas 123", family);
    let font_field = gtk4::Box::new(Orientation::Vertical, 4);
    font_field.append(&font_dd);
    font_field.append(&font_preview);
    {
        let st = state.clone();
        let options = options.clone();
        let preview = font_preview.clone();
        font_dd.connect_selected_notify(move |dropdown| {
            let Some(preset) = ui_state::FontPreset::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().settings.font == preset {
                return;
            }
            {
                let mut state = st.borrow_mut();
                state.settings.font = preset;
            }
            font_settings::set_preview_family(&preview, preset.ui_family());
            theme::install_for(&theme::active(), &st.borrow());
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Font",
        "Choose the interface family. Optionally apply it everywhere except numeric text.",
        &font_field,
    ));

    let apply_all = crate::gui::widgets::switch();
    apply_all.set_active(state.borrow().settings.font_apply_all);
    {
        let st = state.clone();
        let options = options.clone();
        apply_all.connect_active_notify(move |control| {
            let enabled = control.is_active();
            {
                let mut state = st.borrow_mut();
                if state.settings.font_apply_all == enabled {
                    return;
                }
                state.settings.font_apply_all = enabled;
            }
            theme::install_for(&theme::active(), &st.borrow());
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    let apply_all_row = settings_row(
        "Apply font to all text",
        "Use the Font family across app-owned text. Numeric font remains independent.",
        &apply_all,
    );
    apply_all_row.add_css_class("settings-child-row");
    body.append(&apply_all_row);
    body.append(&font_settings::numeric_row(state, options));

    body.append(&section_label("LOGOS & WATCHLIST"));

    let logo_dd = crate::gui::widgets::custom_drop_down(
        &ui_state::LogoProvider::ALL.map(|provider| provider.label()),
    );
    logo_dd.set_valign(gtk4::Align::Center);
    logo_dd.set_selected(
        ui_state::LogoProvider::ALL
            .iter()
            .position(|provider| *provider == state.borrow().settings.logo_provider)
            .unwrap_or(0) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        logo_dd.connect_selected_notify(move |dropdown| {
            let Some(provider) = ui_state::LogoProvider::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().settings.logo_provider == provider {
                return;
            }
            {
                let mut state = st.borrow_mut();
                state.settings.logo_provider = provider;
            }
            logos::set_provider(provider);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Ticker logos",
        "Elbstream returns PNG logos. TradingView resolves ticker logoids and caches its SVG logos locally.",
        &logo_dd,
    ));

    body.append(&watch_settings::appearance(state, options));

    let (theme_section, refresh_theme) = theme_settings::appearance(parent, dialog, state, options);
    body.append(&look_settings::appearance(state, options, refresh_theme));
    body.append(&theme_section);
    body.append(&motion_settings::appearance(state, options, parent));

    body
}
