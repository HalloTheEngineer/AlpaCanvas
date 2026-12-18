//! Interface appearance, fonts, theme, layout, and motion settings.

use super::super::*;
use super::{section_label, settings_row};

pub(crate) fn build(
    parent: &ApplicationWindow,
    dialog: &gtk4::Window,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.append(&section_label("TEXT & FONTS"));
    let scale_dd = DropDown::from_strings(&["100%", "110%", "125%", "150%"]);
    scale_dd.set_valign(gtk4::Align::Center);
    let current_scale = state.borrow().text_scale;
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
            if state.text_scale == scale {
                return;
            }
            state.text_scale = scale;
            drop(state);
            theme::install(&theme::active(), scale, st.borrow().look);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Text size",
        "Scales app text immediately. Icons and chart drawing labels keep their fixed size.",
        &scale_dd,
    ));

    let font_dd = DropDown::from_strings(&ui_state::FontPreset::ALL.map(|preset| preset.label()));
    font_dd.set_valign(gtk4::Align::Center);
    font_dd.set_selected(
        ui_state::FontPreset::ALL
            .iter()
            .position(|preset| *preset == state.borrow().font)
            .unwrap_or(0) as u32,
    );
    let family = state.borrow().font.ui_family();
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
            if st.borrow().font == preset {
                return;
            }
            let scale = st.borrow().text_scale;
            let look = st.borrow().look;
            {
                let mut state = st.borrow_mut();
                state.font = preset;
            }
            fonts::set(preset);
            font_settings::set_preview_family(&preview, preset.ui_family());
            theme::install(&theme::active(), scale, look);
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Font",
        "Bundled fonts apply immediately to interface text and symbols. The sample updates with the chosen family.",
        &font_field,
    ));
    body.append(&font_settings::numeric_row(state, options));

    body.append(&section_label("LOGOS & WATCHLIST"));

    let logo_dd =
        DropDown::from_strings(&ui_state::LogoProvider::ALL.map(|provider| provider.label()));
    logo_dd.set_valign(gtk4::Align::Center);
    logo_dd.set_selected(
        ui_state::LogoProvider::ALL
            .iter()
            .position(|provider| *provider == state.borrow().logo_provider)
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
            if st.borrow().logo_provider == provider {
                return;
            }
            {
                let mut state = st.borrow_mut();
                state.logo_provider = provider;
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
