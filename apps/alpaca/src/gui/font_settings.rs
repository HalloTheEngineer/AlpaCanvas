//! Numeric font setting for prices and chart labels.

use crate::gui::persist::persist;
use crate::gui::state as ui_state;
use crate::gui::{fonts, settings, theme, AppState};
use alpa_client::ResolveOptions;
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

/// A sample line rendered in a specific family for the settings dialogs.
pub(crate) fn preview_label(text: &str, family: Option<&str>) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("settings-font-preview");
    label.set_xalign(0.0);
    label.set_wrap(true);
    set_preview_family(&label, family);
    label
}

pub(crate) fn set_preview_family(label: &Label, family: Option<&str>) {
    let mut description = pango::FontDescription::new();
    description.set_family(family.unwrap_or("sans-serif"));
    description.set_size(13 * pango::SCALE);
    let attributes = pango::AttrList::new();
    attributes.insert(pango::AttrFontDesc::new(&description));
    label.set_attributes(Some(&attributes));
}

pub(crate) fn numeric_row(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let dropdown =
        crate::gui::widgets::custom_drop_down(&ui_state::NumericFont::ALL.map(|font| font.label()));
    dropdown.set_valign(gtk4::Align::Center);
    dropdown.set_selected(
        ui_state::NumericFont::ALL
            .iter()
            .position(|font| *font == state.borrow().settings.numeric_font)
            .unwrap_or(1) as u32,
    );
    let preview = preview_label(
        "AAPL 123.45 +1.23% · 1D 5m 15m",
        Some(fonts::numeric_family()),
    );
    let field = gtk4::Box::new(Orientation::Vertical, 4);
    field.append(&dropdown);
    field.append(&preview);
    {
        let st = state.clone();
        let options = options.clone();
        let preview = preview.clone();
        dropdown.connect_selected_notify(move |dropdown| {
            let Some(numeric) = ui_state::NumericFont::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().settings.numeric_font == numeric {
                return;
            }
            st.borrow_mut().settings.numeric_font = numeric;
            set_preview_family(&preview, Some(fonts::numeric_family()));
            theme::install_for(&theme::active(), &st.borrow());
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    settings::settings_row(
        "Numeric font",
        "Prices, percentages, tables, and chart labels. Match interface follows the Font preset; all bundled mono families keep fixed-width columns.",
        &field,
    )
}
