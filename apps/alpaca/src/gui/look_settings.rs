//! Look settings: the default shell or the compact TradingView-style shell.

use crate::gui::persist::persist;
use crate::gui::state as ui_state;
use crate::gui::AppState;
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use gtk4::{Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

use crate::gui::settings::{section_label, settings_row};
use crate::gui::theme;

pub(crate) fn appearance(
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    refresh_theme: Rc<dyn Fn()>,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.append(&section_label("LAYOUT"));

    let labels = ui_state::Look::ALL.map(|look| look.label());
    let look_dd = crate::gui::widgets::custom_drop_down(&labels);
    look_dd.set_valign(gtk4::Align::Center);
    look_dd.set_selected(
        ui_state::Look::ALL
            .iter()
            .position(|look| *look == state.borrow().settings.look)
            .unwrap_or(0) as u32,
    );
    let note = Label::new(Some(
        "TradingView-style uses a compact top bar, drawing rail, right watchlist, and bottom positions panel.",
    ));
    note.add_css_class("settings-row-detail");
    note.set_xalign(0.0);
    note.set_wrap(true);

    {
        let st = state.clone();
        let options = options.clone();
        let note = note.clone();
        look_dd.connect_selected_notify(move |dropdown| {
            let Some(next) = ui_state::Look::ALL
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            if st.borrow().settings.look == next {
                return;
            }
            {
                let mut state = st.borrow_mut();
                state.settings.look = next;
                if next == ui_state::Look::TradingView {
                    state.settings.theme = "tradingview".to_string();
                }
            }
            let theme = theme::load(&options, &st.borrow().settings.theme);
            theme::install_for(&theme, &st.borrow());
            theme::queue_redraw();
            persist(&options, &st);
            refresh_theme();
            note.set_text(if next == ui_state::Look::TradingView {
                "TradingView-style uses a compact top bar, drawing rail, right watchlist, and bottom positions panel. Restart AlpaCanvas to apply the new layout."
            } else {
                "Classic keeps the side rails and the left positions panel. Restart AlpaCanvas to apply the new layout."
            });
        });
    }

    body.append(&settings_row(
        "Layout",
        "Appearance and widget placement. Theme colors and sizing apply immediately; the shell is chosen when the app starts.",
        &look_dd,
    ));
    body.append(&note);
    body
}
