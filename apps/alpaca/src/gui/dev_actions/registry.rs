//! One entry per feature for the developer harness: the actions it registers
//! and the slice of \`dev-status\` it contributes.
//!
//! \`install\` and the status writer walk this table, so adding a feature means
//! adding a module and one line here rather than another arm in each central
//! function.

use super::{
    ai, appearance, calendar, chart, heatmap_dev, indicator_actions, movers, news_actions,
    overview_actions, research_actions, screener, scroll, search, settings_ui, summary,
    tab_actions, tabs, watch,
};
use crate::gui::{news_ui, overview, research, scroll_motion, widgets, AppState};
use gtk4::{Application, ApplicationWindow};
use std::cell::RefCell;
use std::rc::Rc;
/// What a status contributor may read: the app state, the window it is drawn
/// in, and the resolved options the feature was built with.
pub(super) struct StatusContext<'a> {
    pub state: &'a Rc<RefCell<AppState>>,
    pub window: &'a ApplicationWindow,
}

/// One key of the \`dev-status\` document.
pub(super) type StatusEntry = (&'static str, serde_json::Value);

pub(super) struct Feature {
    pub id: &'static str,
    /// Registers this feature's developer actions.
    pub actions: Option<fn(&Application)>,
    /// Returns this feature's part of \`dev-status\`.
    pub status: Option<fn(&StatusContext) -> Vec<StatusEntry>>,
}

/// Every feature the harness can drive. The order is the order keys land in
/// \`dev-status\`, which no check depends on.
pub(super) fn features() -> Vec<Feature> {
    vec![
        Feature {
            id: "chart",
            actions: Some(chart::register),
            status: Some(chart::status),
        },
        Feature {
            id: "watchlist",
            actions: Some(watch::register),
            status: Some(watch_status),
        },
        Feature {
            id: "news",
            actions: Some(news_actions::register),
            status: Some(news_status),
        },
        Feature {
            id: "research",
            actions: Some(research_actions::register),
            status: Some(research_status),
        },
        Feature {
            id: "screener",
            actions: Some(screener::install),
            status: Some(screener_status),
        },
        Feature {
            id: "movers",
            actions: Some(movers::install),
            status: Some(movers_status),
        },
        Feature {
            id: "calendar",
            actions: Some(calendar::install),
            status: Some(calendar_status),
        },
        Feature {
            id: "summary",
            actions: Some(summary::install),
            status: Some(summary_status),
        },
        Feature {
            id: "settings",
            actions: Some(settings_ui::register),
            status: Some(appearance::status),
        },
        Feature {
            id: "appearance",
            actions: Some(appearance::register),
            status: None,
        },
        Feature {
            id: "indicators",
            actions: Some(indicator_actions::register),
            status: None,
        },
        Feature {
            id: "tabs",
            actions: Some(tab_actions::register),
            status: None,
        },
        Feature {
            id: "ai_settings",
            actions: Some(ai::register),
            status: None,
        },
        Feature {
            id: "search",
            actions: Some(search::register),
            status: Some(search_status),
        },
        Feature {
            id: "scroll",
            actions: Some(scroll::register),
            status: Some(scroll_status),
        },
        Feature {
            id: "overview",
            actions: Some(overview_actions::register),
            status: Some(overview_status),
        },
        Feature {
            id: "heatmap",
            actions: Some(heatmap_dev::register),
            status: Some(heatmap_status),
        },
    ]
}

fn watch_status(ctx: &StatusContext) -> Vec<StatusEntry> {
    let mut entries = vec![
        ("watch_sort", crate::gui::watch_sort_ui::dev_status()),
        (
            "watch_earnings",
            crate::gui::watch_earnings::status_json(ctx.state),
        ),
        (
            "watch_snapshots",
            crate::gui::watch_snapshots::status_json(ctx.state),
        ),
        (
            "watch_columns",
            crate::gui::watch_columns_values::status_json(&ctx.state.borrow()),
        ),
        (
            "watch_dividends",
            crate::gui::watch_dividends::status_json(ctx.state),
        ),
    ];
    entries.push(("watch_drawer", watch::drawer_status(ctx)));
    entries
}

fn news_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    vec![("news", news_ui::dev_status())]
}

fn research_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    vec![("research", research::dev_status())]
}

fn screener_status(ctx: &StatusContext) -> Vec<StatusEntry> {
    let state = ctx.state.borrow();
    vec![("screener", screener::status(&state))]
}

fn movers_status(ctx: &StatusContext) -> Vec<StatusEntry> {
    let state = ctx.state.borrow();
    vec![("movers", movers::status(&state))]
}

fn calendar_status(ctx: &StatusContext) -> Vec<StatusEntry> {
    let state = ctx.state.borrow();
    vec![("calendar", calendar::status(&state))]
}

fn summary_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    vec![("summary", summary::status())]
}

fn search_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    vec![
        ("asset_search", search::status()),
        ("webull_listing", webull_listing(_ctx)),
    ]
}

/// The listing the app actually selected, which row activation sets. A symbol
/// alone does not prove the listing was kept.
fn webull_listing(ctx: &StatusContext) -> serde_json::Value {
    let state = ctx.state.borrow();
    serde_json::json!({
        "selected": crate::gui::search_webull::listing_for(&state.selection.symbol)
            .map(|listing| serde_json::json!({
                "symbol": listing.symbol,
                "ticker_id": listing.ticker_id,
                "exchange": listing.exchange,
            })),
    })
}

fn scroll_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    vec![
        ("dropdowns", widgets::scroll_dev_status()),
        ("scroll_motion", scroll_motion::dev_status()),
    ]
}

fn overview_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    vec![("overview", overview::dev_status())]
}

fn heatmap_status(_ctx: &StatusContext) -> Vec<StatusEntry> {
    let Some(window) = tabs::heatmap_view() else {
        return Vec::new();
    };
    vec![(
        "heatmap",
        serde_json::json!({
            "zoom": window.zoom.get(),
            "pan": window.pan.get(),
        }),
    )]
}
