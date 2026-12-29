//! Top-bar action wiring.
//!
//! Keeping these connections out of `mod.rs` leaves the shell module room for
//! layout assembly without crossing the file-size limit.

use crate::gui::watchlist::WatchCtx;
use crate::gui::{alerts_ui, dev_actions, heatmap, tabs};
use gtk4::prelude::*;
use gtk4::Button;
use std::rc::Rc;

pub(crate) fn wire(alerts_button: &Button, add_ticker: &Button, ctx: &WatchCtx) {
    {
        let ctx = ctx.clone();
        alerts_button.connect_clicked(move |_| {
            alerts_ui::open(&ctx.window, &ctx.state, &ctx.options);
        });
    }
    dev_actions::register_screener(tabs::search_activation(ctx));
    if dev_actions::enabled() {
        let ctx = ctx.clone();
        dev_actions::register_heatmap(Rc::new(move || heatmap::open(&ctx.window, &ctx)));
    }
    {
        let ctx = ctx.clone();
        add_ticker.connect_clicked(move |_| {
            let id = ctx.selected.get();
            ctx.add_current(id);
        });
    }
}
