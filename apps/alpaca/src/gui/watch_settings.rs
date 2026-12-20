//! Watchlist appearance settings.

use super::*;

pub(crate) fn appearance(state: &Rc<RefCell<AppState>>, options: &ResolveOptions) -> gtk4::Box {
    let flash = crate::gui::widgets::switch();
    flash.set_active(state.borrow().watch_flash);
    flash.set_valign(gtk4::Align::Center);
    {
        let st = state.clone();
        let options = options.clone();
        flash.connect_active_notify(move |control| {
            let enabled = control.is_active();
            if st.borrow().watch_flash == enabled {
                return;
            }
            st.borrow_mut().watch_flash = enabled;
            watchlist_row::set_flash_enabled(enabled);
            persist(&options, &st);
        });
    }
    settings::settings_row(
        "Watchlist animations",
        "Flash a row green or red when its price or percentage changes.",
        &flash,
    )
}
