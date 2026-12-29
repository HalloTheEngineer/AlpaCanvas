//! Live-preview scrolling for the TradingView watchlist picker.

use crate::gui::watchlist::WatchCtx;
use gtk4::prelude::*;
use std::rc::Rc;

use super::watchlist_row::watchlist_color;

fn show_preview(ctx: &WatchCtx, id: u64, name: &str) {
    let color = watchlist_color(id);
    ctx.header_dot.set_markup(&format!(
        "<span foreground=\"{color}\" size=\"large\">●</span>"
    ));
    ctx.header_name.set_text(name);
    ctx.picker.set_tooltip_text(Some(&format!(
        "Switch watchlist ({name})
Scroll to cycle lists"
    )));
}

pub(crate) fn install(ctx: &Rc<WatchCtx>) {
    if !ctx.selector_mode {
        return;
    }
    ctx.picker.set_widget_name("watchlist-picker");
    let weak = Rc::downgrade(ctx);
    let choice = Rc::new(move |delta: f64| {
        let ctx = weak.upgrade()?;
        let state = ctx.state.borrow();
        let current = state
            .watchlist
            .lists
            .iter()
            .position(|list| list.id == ctx.selected.get())?;
        let next = crate::gui::widgets::cycle_index(current, state.watchlist.lists.len(), delta)
            .unwrap_or(current);
        state
            .watchlist
            .lists
            .get(next)
            .map(|list| (list.id, list.name.clone()))
    });

    let weak = Rc::downgrade(ctx);
    let preview_choice = choice.clone();
    let preview = move |delta: f64| {
        let Some(ctx) = weak.upgrade() else {
            return false;
        };
        if delta != 0.0
            && ctx
                .picker
                .popover()
                .is_some_and(|popover| popover.is_visible())
        {
            return false;
        }
        if let Some((id, name)) = preview_choice(delta) {
            show_preview(&ctx, id, &name);
            return true;
        }
        false
    };
    let weak = Rc::downgrade(ctx);
    let commit = move |delta: f64| {
        let Some(ctx) = weak.upgrade() else {
            return;
        };
        if ctx
            .picker
            .popover()
            .is_some_and(|popover| popover.is_visible())
        {
            return;
        }
        if let Some((id, _)) = choice(delta) {
            if id != ctx.selected.get() {
                ctx.select_list(id, true);
            }
        }
    };
    let cycle = crate::gui::widgets::scroll_to_cycle(&ctx.picker, preview, commit);
    ctx.picker
        .connect_notify_local(Some("active"), move |picker, _| {
            if picker.property::<bool>("active") {
                cycle.cancel();
            }
        });
}
