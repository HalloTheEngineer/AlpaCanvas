//! Watchlist appearance settings.

use crate::gui::persist::persist;
use crate::gui::{settings, watchlist_row, AppState};
use alpa_client::ResolveOptions;
use gtk4::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn appearance(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let flash = crate::gui::widgets::switch();
    flash.set_active(state.borrow().settings.watch_flash);
    flash.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let options = options.clone();
        flash.connect_active_notify(move |control| {
            let enabled = control.is_active();
            if st.borrow().settings.watch_flash == enabled {
                return;
            }
            st.borrow_mut().settings.watch_flash = enabled;
            watchlist_row::set_flash_enabled(enabled);
            persist(&options, &st);
        });
    }
    settings::settings_row(
        "Quote change flashes",
        "Flash a row green or red when its price or percentage changes.",
        &flash,
    )
}
