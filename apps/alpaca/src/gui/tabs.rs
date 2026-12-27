//! Tab strip, view pages, and workspace restoration.

mod host;
mod launcher;
mod model;
mod pages;
mod strip;
mod workspace;

pub(crate) use host::{
    activate_by_title, cancel_recent, close_active, close_heatmap, close_overviews, ensure_chart,
    finish_recent, flush_before_close, heatmap_view, init, new_tab, next_tab, open_account,
    open_calendar, open_chart, open_heatmap, open_movers, open_news, open_overview, open_parameter,
    open_research, open_screener, previous_tab, reopen_closed, search_activation, tab_status,
    toggle_account, Shell,
};
