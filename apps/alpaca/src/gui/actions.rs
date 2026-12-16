//! Top-bar action wiring.
//!
//! Keeping these connections out of `mod.rs` leaves the shell module room for
//! layout assembly without crossing the file-size limit.

use super::*;

pub(crate) fn wire(
    alerts_button: &Button,
    news_button: &Button,
    screener_button: &Button,
    heatmap_button: &Button,
    add_ticker: &Button,
    ctx: &WatchCtx,
) {
    {
        let ctx = ctx.clone();
        alerts_button.connect_clicked(move |_| {
            alerts_ui::open(&ctx.window, &ctx.state, &ctx.options);
        });
    }
    {
        let st = ctx.state.clone();
        let options = ctx.options.clone();
        let parent = ctx.window.clone();
        news_button.connect_clicked(move |_| {
            news_ui::open(&parent, &st, &options);
        });
    }
    screener_ui::wire(screener_button, ctx);
    {
        let ctx = ctx.clone();
        heatmap_button.connect_clicked(move |_| {
            heatmap::open(&ctx.window, &ctx);
        });
    }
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
