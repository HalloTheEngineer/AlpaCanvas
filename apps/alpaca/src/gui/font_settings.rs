//! Numeric font setting for prices and chart labels.

use super::*;

pub(crate) fn numeric_row(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let dropdown = DropDown::from_strings(&ui_state::NumericFont::ALL.map(|font| font.label()));
    dropdown.set_valign(gtk4::Align::Center);
    dropdown.set_selected(
        ui_state::NumericFont::ALL
            .iter()
            .position(|font| *font == state.borrow().numeric_font)
            .unwrap_or(1) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        dropdown.connect_selected_notify(move |dropdown| {
            let Some(numeric) = ui_state::NumericFont::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().numeric_font == numeric {
                return;
            }
            let scale = st.borrow().text_scale;
            let look = st.borrow().look;
            st.borrow_mut().numeric_font = numeric;
            fonts::set_numeric(numeric);
            theme::install(&theme::active(), scale, look);
            theme::queue_redraw();
            persist(&options, &st);
        });
    }
    settings::settings_row(
        "Numeric font",
        "Prices, percentages, tables, and chart labels. Match interface follows the Font preset; JetBrains Mono keeps fixed-width columns.",
        &dropdown,
    )
}
