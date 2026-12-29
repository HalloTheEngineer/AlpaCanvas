//! GTK4 desktop shell: watchlist, account strip, and candlestick chart.

mod about;
mod account_state;
mod actions;
mod ai_selector;
mod alerts;
mod alerts_ui;
mod alt_sources;
mod app;
mod calendar_rows;
mod calendar_state;
mod chart_controls;
mod chart_offset;
mod chart_prefs;
mod chart_selection;
mod chart_series;
mod chart_series_state;
mod chart_settings;
mod chart_style;
mod chart_widget;
mod chrome;
mod components;
mod core_state;
mod custom_range;
mod dev_actions;

/// Re-exported for the non-GUI research configuration, which must know whether
/// developer actions are on without exposing the whole module.
pub(crate) use dev_actions::enabled as dev_actions_enabled;
mod calendar;
mod calendar_dividends;
mod calendar_splits;
mod calendar_tables;
mod calendar_ui;
mod calendar_us;
mod chart_doc;
mod chart_events;
mod desktop_notify;
mod developer;
mod draw_rail;
mod drawing_actions;
mod drawings;
mod drawings_state;
pub mod engine;
mod equity_state;
mod equity_widget;
mod finance;
mod font_settings;
mod fonts;
mod heatmap;
mod history;
mod indicator_editor;
mod indicator_inputs;
mod indicators_ui;
mod keybind_editor;
mod keybinds;
mod layout;
mod layout_actions;
mod layout_chart;
mod layout_chrome;
mod layout_rows;
mod login;
mod logos;
mod look_settings;
mod markets_state;
mod motion;
mod motion_settings;
mod movers;
mod movers_ui;
mod news;
mod news_extract;
mod news_notify;
mod news_reader;
mod news_settings;
mod news_state;
mod news_ui;
mod overview;
mod performance;
mod persist;
mod prefs;
mod replay;
mod replay_state;
mod research;
mod screener;
mod screener_actions;
mod screener_provider;
mod screener_saved;
mod screener_table;
mod screener_ui;
mod screener_view;
mod scroll_motion;
mod search;
mod search_tv;
mod search_ui;
mod search_webull;
mod settings;
mod settings_state;
mod shell;
mod shortcuts;
mod state;
mod storage;
mod summary_ui;
mod symbol_filter;
mod table_pane;
mod table_tab;
mod tables;
mod tabs;
#[cfg(test)]
mod tests;
mod theme;
mod theme_editor;
mod theme_settings;
mod timers;
mod topbar;
mod ui_scale;
mod updates;
mod updates_bars;
mod updates_equity;
mod updates_history;
mod viewport_state;
mod volume_profile;
mod watch_columns;
mod watch_columns_menu;
mod watch_columns_values;
mod watch_dividends;
mod watch_drawer;
mod watch_earnings;
mod watch_panel;
mod watch_settings;
mod watch_snapshots;
mod watch_sort;
mod watch_sort_automatic;
mod watch_sort_data;
mod watch_sort_ui;
mod watchlist;
mod watchlist_dialogs;
mod watchlist_edit;
mod watchlist_motion;
mod watchlist_order;
mod watchlist_picker;
mod watchlist_row;
mod watchlist_rows;
mod watchlist_state;
mod widgets;
use self::alerts::AlertStore;
use self::app::{refresh_now, Ui};
pub use self::app::{AppState, GuiOptions, MeasureState, QuotePhase, QuoteState};
use self::app::{
    MoveWatch, NameAccept, NameValidator, OpenRightSlot, RemoveWatch, WatchDrag, WatchRows,
    CHART_MIN_WIDTH, PANED_HANDLE_WIDTH, RAIL_WIDTH, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH,
};
use self::chart_controls::ChartControls;
use self::custom_range::*;
use self::drawing_actions::*;
use self::drawings::DrawingTool;
use self::engine::{Command, Snapshot, StreamState, Update};
use self::layout::LayoutParts;
use self::performance::{build_performance_panel, PerformanceWidgets};
use self::persist::*;
use self::scroll_motion::scrolled_window as scroll_window;
use self::search::*;
use self::settings::{open_settings, section_label};
use self::state as ui_state;
use self::table_tab::*;
use self::tables::*;
use self::theme::app_icon_name;
use self::timers::{start_tick_timer, start_watch_flush, TickWidgets};
use self::topbar::Topbar;
use self::updates::*;
pub(crate) use self::watch_columns::WatchColumnHeader;
use self::watch_panel::WatchPanelParts;
use self::watchlist::*;
pub(crate) use self::watchlist_row::WatchRow;
use self::widgets::*;
use alpa_chart::MeasurePoint;
use alpa_client::{AssetCache, Backend, EnvSnapshot, Error, ResolveOptions};
use alpa_domain::{
    Asset, Bar, BenchmarkSeries, EquityRange, Feed, IntradayReporting, Market, MonthlyReturn,
    Order, OrderStatus, PortfolioHistory, PortfolioRange, Position, Timeframe,
};
use chrono::{Datelike, NaiveDate};
use gtk4::prelude::*;
use gtk4::{
    glib, pango, Application, ApplicationWindow, Button, DrawingArea, DropDown, Entry, Image,
    Label, ListBox, ListBoxRow, MenuButton, Orientation, Paned, Stack, ToggleButton, WindowHandle,
};
use rust_decimal::Decimal;
use std::cell::{Cell as StdCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone)]
pub(crate) struct WatchListUi {
    list_box: ListBox,
    motion: watchlist_motion::ListMotion,
    dragging: Rc<StdCell<bool>>,
    section: gtk4::Box,
    empty_label: Label,
    rail_button: ToggleButton,
    check: Option<Image>,
}

pub fn run(options: GuiOptions) -> Result<(), Error> {
    fonts::register();
    glib::set_prgname(Some("AlpaCanvas"));
    glib::set_application_name("AlpaCanvas");
    let resolve = ResolveOptions {
        profile: options.profile,
        config_dir: options.config_dir,
        backend: options.backend,
        env: EnvSnapshot::from_process(),
    };

    let open_login = options.open_login;
    let app = Application::builder()
        .application_id("markets.alphacanvas.AlpaCanvas")
        .build();
    app.connect_activate(move |app| shell::build(app, resolve.clone(), open_login));
    let _ = app.run_with_args(&["alpacanvas"]);
    Ok(())
}
