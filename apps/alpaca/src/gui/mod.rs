//! GTK4 desktop shell: watchlist, account strip, and candlestick chart.

mod about;
mod actions;
mod ai_selector;
mod alerts;
mod alerts_ui;
mod alt_sources;
mod app;
mod calendar_rows;
mod chart_controls;
mod chart_offset;
mod chart_series;
mod chart_settings;
mod chart_style;
mod chart_widget;
mod chrome;
mod components;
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
pub mod engine;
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
mod motion;
mod motion_settings;
mod movers;
mod movers_ui;
mod news;
mod news_extract;
mod news_notify;
mod news_reader;
mod news_settings;
mod news_ui;
mod overview;
mod performance;
mod persist;
mod prefs;
mod replay;
mod research;
mod screener;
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
mod shortcuts;
mod state;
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
mod watchlist_motion;
mod watchlist_order;
mod watchlist_picker;
mod watchlist_row;
mod watchlist_rows;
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
use self::drawings::{Drawing, DrawingDraft, DrawingDrag, DrawingStore, DrawingTool};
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
use self::volume_profile::VolumeProfileSession;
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
    app.connect_activate(move |app| build(app, resolve.clone(), open_login));
    let _ = app.run_with_args(&["alpacanvas"]);
    Ok(())
}

fn build(app: &Application, resolve: ResolveOptions, open_login: bool) {
    gtk4::Window::set_default_icon_name("markets.alphacanvas.AlpaCanvas");

    let ui_state = ui_state::load(&resolve);
    fonts::set(ui_state.font);
    fonts::set_numeric(ui_state.numeric_font);
    fonts::set_apply_all(ui_state.font_apply_all);
    logos::set_provider(ui_state.logo_provider);
    watchlist_row::set_flash_enabled(ui_state.watch_flash);
    let initial_theme = theme::load(&resolve, &ui_state.theme);
    theme::install(
        &initial_theme,
        ui_state.text_scale,
        ui_state.ui_scale,
        ui_state.look,
    );

    let borderless = chrome::borderless();
    let start_maximized = ui_state.layout.window_maximized;
    let window = ApplicationWindow::builder()
        .application(app)
        .title("AlpaCanvas")
        .default_width(ui_state.layout.window_width)
        .default_height(ui_state.layout.window_height)
        .build();
    let (minimum_width, minimum_height) =
        chrome::scaled_size(window.upcast_ref(), WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
    window.set_size_request(minimum_width, minimum_height);
    window.set_decorated(!borderless);
    window.add_css_class("app-window");
    motion_settings::apply_hover(&window, ui_state.motion.hover);
    scroll_motion::set_enabled(ui_state.motion.scroll);

    let initial_symbol = ui_state.selected.clone();
    let initial_timeframe = ui_state.timeframe;
    let initial_view = ui_state.view;
    let initial_range = ui_state.equity_range;

    let login_options = resolve.clone();
    let dev_options = resolve.clone();
    let assets = AssetCache::discover()
        .load()
        .map(|cached| cached.assets)
        .unwrap_or_default();
    let drawings = drawings::load(&login_options);
    let alerts = alerts::load(&login_options);
    let initial_tv_account = crate::tv_session::load(&resolve)
        .ok()
        .flatten()
        .map(|session| session.label());
    let network = std::sync::Arc::new(alpa_client::NetworkMonitor::new());
    let selected_listing =
        search_webull::listing_for(&initial_symbol).map(|listing| listing.ticker_id);
    let (chart_selection_generation, selection_changes) = tokio::sync::watch::channel(0);
    let (updates, commands) = engine::spawn(
        resolve.clone(),
        engine::ChartSelection {
            symbol: initial_symbol.clone(),
            timeframe: initial_timeframe,
            fallback: engine::FallbackSelection {
                listing: selected_listing,
                generation: 0,
            },
            invalidate_cached_bars: false,
        },
        selection_changes,
        ui_state.feed,
        ui_state.market_data,
        ui_state.refresh_secs,
        ui_state.account_refresh_secs,
        ui_state.quote_refresh_secs,
        ui_state.chart_extended_hours,
        ui_state.news.clone(),
        network.tap(),
    );
    let next_watch_id = ui_state
        .watchlists
        .iter()
        .map(|list| list.id + 1)
        .max()
        .unwrap_or(0);
    let state = Rc::new(RefCell::new(AppState {
        options: resolve.clone(),
        selected: initial_symbol.clone(),
        selected_listing,
        chart_listings: selected_listing
            .map(|listing| (initial_symbol.clone(), listing))
            .into_iter()
            .collect(),
        chart_selection_generation,
        network: network.clone(),
        clock: None,
        news: Vec::new(),
        news_errors: Vec::new(),
        news_loading: false,
        news_generation: 0,
        news_updated: None,
        news_read: news::NewsStore::load(&login_options),
        news_prefs: ui_state.news.clone(),
        news_notifier: news_notify::Notifier::default(),
        screener: screener::ScreenerState {
            provider: ui_state.screener_provider,
            ..Default::default()
        },
        movers: movers::MoversState::default(),
        screens: ui_state.screens.clone(),
        watchlists: ui_state.watchlists.clone(),
        watch_sort: ui_state.watch_sort,
        watch_metrics: crate::gui::watch_sort::WatchMetricState::default(),
        watch_earnings: crate::gui::watch_earnings::EarningsState::default(),
        watch_dividends: crate::gui::watch_dividends::DividendState::default(),
        calendar_us: crate::gui::calendar_us::CalendarUsState::default(),
        calendar_splits: crate::gui::calendar_splits::SplitsState::default(),
        calendar_dividends: crate::gui::calendar_dividends::DividendsState::default(),
        chart_events: crate::gui::chart_events::ChartEvents::default(),
        watch_snapshots: crate::gui::watch_snapshots::SnapshotsState::default(),
        fallback_series: HashSet::new(),
        timeframe: initial_timeframe,
        assets,
        positions: Vec::new(),
        orders: Vec::new(),
        positions_visible: true,
        bars: HashMap::new(),
        replay: None,
        replay_armed: false,
        replay_generation: 0,
        volume_profile: VolumeProfileSession::default(),
        history: HashMap::new(),
        quotes: HashMap::new(),
        dirty_quotes: HashSet::new(),
        visible: 140,
        offset: chart_offset::latest(ui_state.chart_candle_offset),
        hover: None,
        measure: None,
        drawings,
        alerts,
        drawing_tool: DrawingTool::Cursor,
        drawing_draft: None,
        drawing_drag: None,
        selected_drawing: None,
        drawing_undo: Vec::new(),
        drawing_redo: Vec::new(),
        commands,
        status: "starting…".to_string(),
        loading: true,
        feed: ui_state.feed,
        market_data: ui_state.market_data,
        local_fundamentals: ui_state.local_fundamentals,
        tv_account: initial_tv_account,
        refresh_secs: ui_state.refresh_secs,
        account_refresh_secs: ui_state.account_refresh_secs,
        quote_refresh_secs: ui_state.quote_refresh_secs,
        auto_scale: ui_state.chart_auto_scale,
        log_scale: ui_state.chart_log_scale,
        motion: ui_state.motion,
        view_anim: None,
        momentum: None,
        range_blend: None,
        series_fade: std::cell::RefCell::new(None),
        last_auto_range: std::cell::Cell::new(None),
        last_draw_key: std::cell::RefCell::new(None),
        chart_extended_hours: ui_state.chart_extended_hours,
        chart_candle_offset: ui_state.chart_candle_offset,
        chart_style: ui_state.chart_style,
        chart_bars: HashMap::new(),
        price_range: None,
        equity_stream: StreamState::Connecting,
        crypto_stream: StreamState::Connecting,
        view: initial_view,
        equity_range: initial_range,
        equity_adjust_cashflows: ui_state.equity_adjust_cashflows,
        equity_extended_hours: ui_state.equity_extended_hours,
        text_scale: ui_state.text_scale,
        font_apply_all: ui_state.font_apply_all,
        ui_scale: ui_state.ui_scale,
        equity_show_stats: ui_state.equity_show_stats,
        equity_percent_view: ui_state.equity_percent_view,
        equity_benchmark: ui_state.equity_benchmark,
        keybinds: ui_state.keybinds.clone(),
        recent_tab_switching: ui_state.recent_tab_switching,
        theme: ui_state.theme.clone(),
        look: ui_state.look,
        font: ui_state.font,
        numeric_font: ui_state.numeric_font,
        logo_provider: ui_state.logo_provider,
        watch_columns: ui_state.watch_columns.clone(),
        watch_flash: ui_state.watch_flash,
        layout: ui_state.layout.clone(),
        indicators: ui_state.indicators.clone(),
        equity: None,
        benchmark: None,
        benchmark_loading: false,
        benchmark_error: None,
        equity_loading: false,
        equity_error: None,
        equity_hover: None,
    }));

    dev_actions::install(app, &window, &state, &dev_options);
    news_notify::set_app(app);
    news_notify::install_timer(&state);

    {
        let commands = state.borrow().commands.clone();
        window.connect_is_active_notify(move |window| {
            let _ = commands.try_send(Command::SetActive(window.is_active()));
        });
    }

    let chart = chart_widget::build(state.clone(), login_options.clone());
    let equity_chart = equity_widget::build(state.clone());

    let chart_stack = Stack::new();
    chart_stack.add_named(&chart, Some("price"));
    chart_stack.add_named(&equity_chart, Some("equity"));
    let not_found = Label::new(None);
    not_found.add_css_class("chart-not-found");
    not_found.set_wrap(true);
    not_found.set_justify(gtk4::Justification::Center);
    not_found.set_halign(gtk4::Align::Center);
    not_found.set_valign(gtk4::Align::Center);
    not_found.set_hexpand(true);
    not_found.set_vexpand(true);
    chart_stack.add_named(&not_found, Some("not-found"));
    chart_stack.set_visible_child_name(if initial_view == ui_state::ChartView::Equity {
        "equity"
    } else {
        "price"
    });
    chart_stack.set_hexpand(true);
    chart_stack.set_vexpand(true);
    let performance = build_performance_panel();

    let (equity_box, equity) = stat("EQUITY");
    let (pl_box, day_pl) = stat("DAY P&L");
    let (bp_box, buying_power) = stat("BUYING POWER");
    let (positions_box, positions) = stat("POSITIONS");
    let (market_box, market) = stat("MARKET");

    let strip = gtk4::Box::new(Orientation::Horizontal, 28);
    strip.add_css_class("stats-strip");
    strip.set_margin_top(10);
    strip.set_margin_bottom(10);
    strip.set_margin_start(18);
    strip.set_margin_end(18);
    strip.append(&equity_box);
    strip.append(&pl_box);
    strip.append(&bp_box);
    strip.append(&positions_box);
    strip.append(&market_box);

    let Topbar {
        topbar,
        subtitle,
        badge,
        warning,
        connection,
        search,
        refresh,
        refresh_stack,
        refresh_spinner,
        alerts_button,
        sign_in,
        settings_button,
        devtools_button,
    } = topbar::build_topbar(
        &window,
        borderless,
        ui_state.refresh_secs,
        ui_state.account_refresh_secs,
        Market::from_symbol(&initial_symbol),
        ui_state.look,
        &strip,
    );

    let WatchPanelParts {
        rows,
        watches,
        watch_body,
        next_id,
        status,
        watch_header_dot,
        watch_header_label,
        watch_header_name,
        watch_selector,
        watch_selector_body,
        add_ticker,
        watch_rail_entries,
        column_header,
        sort_controls,
        selected_watch_id,
        right_open,
        open_right_slot,
        close_right_slot,
        open_right_for_ctx,
        close_right_for_ctx,
        watch_panel,
        watch_scroll,
    } = watch_panel::build_watch_panel(&state, next_watch_id);
    dev_actions::register_watch_picker(&watch_selector);
    let chart_controls = chart_controls::build_chart_controls(
        state.clone(),
        chart.clone(),
        equity_chart.clone(),
        login_options.clone(),
        performance.clone(),
        chart_stack.clone(),
        window.clone(),
        &initial_symbol,
        initial_timeframe,
        initial_view,
        initial_range,
    );
    let ChartControls {
        symbol_label,
        view_box,
        price_controls,
        equity_controls,
        hint,
        spacer,
        tf_buttons,
        range_buttons,
        chart_view,
        equity_view,
        draw_toggles,
        draw_rail_toggles,
        draw_menu,
        draw_rail,
    } = chart_controls;
    let ensure_chart: Rc<dyn Fn()> = Rc::new({
        let chart_toggle = chart_view.clone();
        move || {
            tabs::ensure_chart();
            chart_toggle.set_active(true);
        }
    });

    let watch_ctx = Rc::new(WatchCtx {
        state: state.clone(),
        watches: watches.clone(),
        rows: rows.clone(),
        watch_body: watch_body.clone(),
        rail_entries: watch_rail_entries.clone(),
        selector_mode: ui_state.look == ui_state::Look::TradingView,
        options: login_options.clone(),
        status: status.clone(),
        window: window.clone(),
        next_id: next_id.clone(),
        selected: selected_watch_id.clone(),
        selecting_list: Rc::new(StdCell::new(false)),
        dragging: Rc::new(StdCell::new(false)),
        list_drag: Rc::new(RefCell::new(watchlist_order::DragState::default())),
        header_dot: watch_header_dot.clone(),
        header_label: watch_header_label.clone(),
        header_name: watch_header_name.clone(),
        picker: watch_selector.clone(),
        add_ticker: add_ticker.clone(),
        column_header,
        sort_controls: sort_controls.clone(),
        symbol_label: symbol_label.clone(),
        chart: chart.clone(),
        ensure_chart: ensure_chart.clone(),
        open_right: open_right_for_ctx.clone(),
        close_right: close_right_for_ctx,
        right_open: right_open.clone(),
    });
    watch_ctx.install_column_drags();
    watch_columns_values::install_metrics_paint({
        let ctx = watch_ctx.clone();
        Rc::new(move || watch_columns_values::paint_metrics(&ctx.rows, &ctx.state.borrow()))
    });
    watch_columns_values::install_apply({
        let ctx = watch_ctx.clone();
        Rc::new(move |columns| ctx.apply_columns(columns))
    });

    actions::wire(&alerts_button, &add_ticker, &watch_ctx);
    watch_sort_ui::wire(&watch_ctx);
    for list in state.borrow().watchlists.clone() {
        watch_ctx.add_section(&list);
    }
    let initial_watch_id = selected_watch_id.get();
    watch_ctx.select_list(initial_watch_id, false);
    watchlist_picker::install(&watch_ctx);
    watchlist_order::register_dev(&watch_ctx);
    watch_ctx.sync();
    select_symbol_rows(&initial_symbol, &watches, &rows);
    watch_sort_data::install(&state, &login_options, &watches, &sort_controls);
    watch_earnings::install(&state, &rows, &watches);
    watch_dividends::install(&state);
    let focus_watch: Rc<dyn Fn()> = Rc::new({
        let ctx = watch_ctx.clone();
        move || ctx.focus_first()
    });

    let LayoutParts {
        stack,
        workspace,
        tab_slot,
        error_body,
        positions_list,
        orders_list,
        positions_tab,
        orders_tab,
        table_title,
        table_tab,
        refresh_search,
        open_search,
        toggle_table,
        toggle_watchlist,
        restore_layout,
        set_account_active,
        ..
    } = layout::build_layout(
        &state,
        &window,
        borderless,
        &chart_stack,
        &performance,
        &view_box,
        &price_controls,
        &equity_controls,
        &spacer,
        &hint,
        &watch_panel,
        &watch_scroll,
        &watch_rail_entries,
        &watch_selector,
        &watch_selector_body,
        &draw_rail,
        ui_state.look,
        &right_open,
        &open_right_slot,
        &close_right_slot,
        &watch_ctx,
        &watches,
        &selected_watch_id,
        &status,
        &strip,
        &ensure_chart,
        &symbol_label,
        &chart,
        &equity_chart,
        &login_options,
        &rows,
        &refresh_stack,
        &refresh_spinner,
        &refresh,
        &topbar,
        &search,
        &sign_in,
        &settings_button,
        &devtools_button,
    );
    let key_chart = chart.clone();
    let key_equity_chart = equity_chart.clone();
    let positions_list_timer = positions_list.clone();
    let positions_chart_timer = chart.clone();
    let connection_timer = connection.clone();
    let ui = Ui {
        chart,
        equity_chart,
        subtitle,
        symbol_label,
        badge,
        equity,
        day_pl,
        buying_power,
        positions,
        market,
        status,
        stack,
        chart_stack: chart_stack.clone(),
        not_found,
        error_body,
        positions_list,
        orders_list,
        positions_tab,
        orders_tab,
        table_title: table_title.clone(),
        table_tab: table_tab.clone(),
        connection,
        warning,
        performance,
        refresh_search,
        options: login_options.clone(),
    };

    alerts_ui::install_earnings_reminders(&state, &ui.status, &ui.options);
    dev_actions::register_ui(&ui);
    let state_for_updates = state.clone();
    glib::spawn_future_local(async move {
        while let Ok(update) = updates.recv().await {
            handle_update(&ui, &state_for_updates, update);
        }
    });

    start_watch_flush(&state, &rows, &watches);
    start_tick_timer(
        &state,
        &TickWidgets {
            positions_list: positions_list_timer,
            chart: positions_chart_timer,
            connection: connection_timer,
        },
    );

    shortcuts::install(shortcuts::Handles {
        window: window.clone(),
        state: state.clone(),
        options: login_options.clone(),
        open_search,
        timeframe_buttons: tf_buttons.clone(),
        range_buttons: range_buttons.clone(),
        chart: key_chart,
        equity_chart: key_equity_chart,
        draw_toggles,
        draw_rail_toggles,
        draw_menu,
        refresh_stack,
        refresh_spinner,
        toggle_table,
        toggle_watchlist,
    });

    tabs::init(tabs::Shell {
        ctx: watch_ctx.as_ref().clone(),
        ctx_owner: watch_ctx.clone(),
        stack: workspace,
        strip_slot: tab_slot,
        chart_view,
        equity_view,
        timeframe_buttons: tf_buttons.clone(),
        set_account_active,
    });

    {
        let st = state.clone();
        let opts = login_options.clone();
        window.connect_maximized_notify(move |window| {
            st.borrow_mut().layout.window_maximized = window.is_maximized();
            persist::schedule(&opts, &st);
        });
    }
    {
        let st = state.clone();
        let opts = login_options.clone();
        window.connect_realize(move |window| {
            let Some(surface) = window.surface() else {
                return;
            };
            let width_window = window.clone();
            let width_state = st.clone();
            let width_options = opts.clone();
            surface.connect_width_notify(move |surface| {
                if width_window.is_maximized() || width_window.is_fullscreen() {
                    return;
                }
                width_state.borrow_mut().layout.window_width = surface.width();
                persist::schedule(&width_options, &width_state);
            });
            let height_window = window.clone();
            let height_state = st.clone();
            let height_options = opts.clone();
            surface.connect_height_notify(move |surface| {
                if height_window.is_maximized() || height_window.is_fullscreen() {
                    return;
                }
                height_state.borrow_mut().layout.window_height = surface.height();
                persist::schedule(&height_options, &height_state);
            });
        });
    }

    window.present();
    let restore = restore_layout.clone();
    if start_maximized {
        window.maximize();
        glib::timeout_add_local_once(std::time::Duration::from_millis(200), move || restore());
    } else {
        glib::idle_add_local_once(move || restore());
    }
    developer::maybe_open_on_startup(&window, &state);
    {
        let focus_watch = focus_watch.clone();
        glib::idle_add_local_once(move || focus_watch());
    }

    if open_login {
        let commands = state.borrow().commands.clone();
        login::open(&window, login_options, commands);
    }
}
