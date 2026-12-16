//! GTK4 desktop shell: watchlist, account strip, and candlestick chart.

mod about;
mod alerts;
mod alerts_ui;
mod app;
mod chart_controls;
mod chart_series;
mod chart_settings;
mod chart_style;
mod chart_widget;
mod chrome;
mod custom_range;
mod dev_actions;
mod developer;
mod draw_rail;
mod drawing_actions;
mod drawings;
pub mod engine;
mod equity_widget;
mod font_settings;
mod fonts;
mod history;
mod indicator_editor;
mod indicator_inputs;
mod indicators_ui;
mod keybind_editor;
mod keybinds;
mod layout;
mod layout_chrome;
mod login;
mod logos;
mod look_settings;
mod news;
mod news_notify;
mod news_reader;
mod news_settings;
mod news_ui;
mod overview;
mod performance;
mod persist;
mod prefs;
mod screener;
mod screener_saved;
mod screener_ui;
mod screener_view;
mod search;
mod search_tv;
mod search_ui;
mod settings;
mod state;
mod table_pane;
mod table_tab;
mod tables;
#[cfg(test)]
mod tests;
mod theme;
mod theme_editor;
mod theme_settings;
mod timers;
mod topbar;
mod updates;
mod updates_equity;
mod updates_history;
mod watch_columns;
mod watch_panel;
mod watch_settings;
mod watchlist;
mod watchlist_dialogs;
mod watchlist_row;
mod watchlist_rows;
mod widgets;
use self::alerts::AlertStore;
use self::app::Ui;
pub use self::app::{AppState, GuiOptions, MeasureState, QuotePhase, QuoteState};
use self::app::{
    MoveWatch, NameAccept, NameValidator, OpenRightSlot, RemoveWatch, WatchRows,
    BOTTOM_PANEL_DEFAULT, CHART_MIN_WIDTH, LEFT_PANEL_DEFAULT, PANED_HANDLE_WIDTH, RAIL_WIDTH,
    RIGHT_PANEL_DEFAULT,
};
use self::chart_controls::ChartControls;
use self::custom_range::*;
use self::drawing_actions::*;
use self::drawings::{Drawing, DrawingDraft, DrawingDrag, DrawingStore, DrawingTool};
use self::engine::{Command, Snapshot, StreamState, Update};
use self::layout::LayoutParts;
use self::performance::{build_performance_panel, PerformanceWidgets};
use self::persist::*;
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
    Label, ListBox, ListBoxRow, Orientation, Paned, Stack, ToggleButton, WindowHandle,
};
use rust_decimal::Decimal;
use std::cell::{Cell as StdCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

#[derive(Clone)]
struct WatchListUi {
    list_box: ListBox,
    section: gtk4::Box,
    empty_label: Label,
    rail_button: ToggleButton,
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
    logos::set_provider(ui_state.logo_provider);
    watchlist_row::set_flash_enabled(ui_state.watch_flash);
    let initial_theme = theme::load(&resolve, &ui_state.theme);
    theme::install(&initial_theme, ui_state.text_scale, ui_state.look);

    let borderless = chrome::borderless();
    let window = ApplicationWindow::builder()
        .application(app)
        .title("AlpaCanvas")
        .default_width(1200)
        .default_height(760)
        .build();
    window.set_size_request(600, 560);
    window.set_decorated(!borderless);
    window.add_css_class("app-window");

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
    let (updates, commands) = engine::spawn(
        resolve,
        initial_symbol.clone(),
        initial_timeframe,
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
        selected: initial_symbol.clone(),
        network: network.clone(),
        clock: None,
        news: Vec::new(),
        news_errors: Vec::new(),
        news_loading: false,
        news_updated: None,
        news_read: news::NewsStore::load(&login_options),
        news_prefs: ui_state.news.clone(),
        news_notifier: news_notify::Notifier::default(),
        screener: screener::ScreenerState {
            provider: ui_state.screener_provider,
            ..Default::default()
        },
        screens: ui_state.screens.clone(),
        watchlists: ui_state.watchlists.clone(),
        timeframe: initial_timeframe,
        assets,
        positions: Vec::new(),
        orders: Vec::new(),
        positions_visible: true,
        bars: HashMap::new(),
        history: HashMap::new(),
        quotes: HashMap::new(),
        dirty_quotes: HashSet::new(),
        visible: 140,
        offset: 0,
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
        chart_extended_hours: ui_state.chart_extended_hours,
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
        equity_show_stats: ui_state.equity_show_stats,
        equity_percent_view: ui_state.equity_percent_view,
        equity_benchmark: ui_state.equity_benchmark,
        keybinds: ui_state.keybinds.clone(),
        theme: ui_state.theme.clone(),
        look: ui_state.look,
        font: ui_state.font,
        numeric_font: ui_state.numeric_font,
        logo_provider: ui_state.logo_provider,
        watch_columns: ui_state.watch_columns,
        watch_flash: ui_state.watch_flash,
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
        news_button,
        screener_button,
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
        watch_selector,
        watch_selector_body,
        add_ticker,
        watch_rail_entries,
        column_header,
        selected_watch_id,
        right_open,
        open_right_slot,
        close_right_slot,
        open_right_for_ctx,
        close_right_for_ctx,
        watch_panel,
    } = watch_panel::build_watch_panel(&state, next_watch_id);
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
        let st = state.clone();
        let chart_toggle = chart_view.clone();
        move || {
            let is_equity = st.borrow().view == ui_state::ChartView::Equity;
            if is_equity {
                chart_toggle.set_active(true);
            }
        }
    });

    let watch_ctx = WatchCtx {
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
        header_dot: watch_header_dot.clone(),
        header_label: watch_header_label.clone(),
        add_ticker: add_ticker.clone(),
        column_header,
        symbol_label: symbol_label.clone(),
        chart: chart.clone(),
        ensure_chart: ensure_chart.clone(),
        open_right: open_right_for_ctx.clone(),
        close_right: close_right_for_ctx,
        right_open: right_open.clone(),
    };
    watch_ctx.install_column_drags();

    {
        let ctx = watch_ctx.clone();
        alerts_button.connect_clicked(move |_| {
            alerts_ui::open(&ctx.window, &ctx.state, &ctx.options);
        });
    }
    {
        let st = state.clone();
        let options = login_options.clone();
        let parent = window.clone();
        news_button.connect_clicked(move |_| {
            news_ui::open(&parent, &st, &options);
        });
    }
    screener_ui::wire(&screener_button, &watch_ctx);
    {
        let ctx = watch_ctx.clone();
        add_ticker.connect_clicked(move |_| {
            let id = ctx.selected.get();
            ctx.add_current(id);
        });
    }
    for list in state.borrow().watchlists.clone() {
        watch_ctx.add_section(&list);
    }
    let initial_watch_id = selected_watch_id.get();
    watch_ctx.select_list(initial_watch_id, false);
    watch_ctx.sync();
    select_symbol_rows(&initial_symbol, &watches, &rows);
    let focus_watch: Rc<dyn Fn()> = Rc::new({
        let ctx = watch_ctx.clone();
        move || ctx.focus_first()
    });

    let LayoutParts {
        stack,
        error_body,
        positions_list,
        orders_list,
        positions_tab,
        orders_tab,
        table_title,
        table_tab,
        refresh_search,
        toggle_table,
        toggle_watchlist,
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
        &login_options,
        &rows,
        &focus_watch,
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

    let state_for_updates = state.clone();
    glib::spawn_future_local(async move {
        while let Ok(update) = updates.recv().await {
            handle_update(&ui, &state_for_updates, update);
        }
    });

    start_watch_flush(&state, &rows);
    start_tick_timer(
        &state,
        &TickWidgets {
            positions_list: positions_list_timer,
            chart: positions_chart_timer,
            connection: connection_timer,
        },
    );

    {
        let window_for_keys = window.clone();
        let search_for_keys = search.clone();
        let state_for_keys = state.clone();
        let options_for_keys = login_options.clone();
        let buttons_for_keys = tf_buttons.clone();
        let ranges_for_keys = range_buttons.clone();
        let chart_view_for_keys = chart_view.clone();
        let equity_view_for_keys = equity_view.clone();
        let chart_for_keys = key_chart;
        let equity_chart_for_keys = key_equity_chart;
        let draw_toggles_for_keys = draw_toggles.clone();
        let draw_rail_toggles_for_keys = draw_rail_toggles.clone();
        let draw_menu_for_keys = draw_menu.clone();
        let refresh_stack_for_keys = refresh_stack.clone();
        let refresh_spinner_for_keys = refresh_spinner.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let text_focus = keybinds::text_focus(&window_for_keys);
            let action = {
                let state = state_for_keys.borrow();
                keybinds::resolve(&state.keybinds, key, modifiers, text_focus, state.view)
            };
            let Some(action) = action else {
                return glib::Propagation::Proceed;
            };
            match action {
                keybinds::Action::Search => {
                    search_for_keys.grab_focus();
                    glib::Propagation::Stop
                }
                keybinds::Action::Settings => {
                    open_settings(&window_for_keys, &state_for_keys, &options_for_keys);
                    glib::Propagation::Stop
                }
                keybinds::Action::Refresh => {
                    spin_refresh(&refresh_stack_for_keys, &refresh_spinner_for_keys);
                    let mut state = state_for_keys.borrow_mut();
                    state.loading = true;
                    let _ = state.commands.try_send(Command::Refresh);
                    glib::Propagation::Stop
                }
                keybinds::Action::ToggleView => {
                    let is_equity = state_for_keys.borrow().view == ui_state::ChartView::Equity;
                    if is_equity {
                        chart_view_for_keys.set_active(true);
                    } else {
                        equity_view_for_keys.set_active(true);
                    }
                    glib::Propagation::Stop
                }
                keybinds::Action::Developer => {
                    developer::open(&window_for_keys, &state_for_keys);
                    glib::Propagation::Stop
                }
                keybinds::Action::Alerts => {
                    alerts_ui::open(&window_for_keys, &state_for_keys, &options_for_keys);
                    glib::Propagation::Stop
                }
                keybinds::Action::DrawMenu => {
                    draw_menu_for_keys.popup();
                    glib::Propagation::Stop
                }
                keybinds::Action::ToolCursor
                | keybinds::Action::ToolHorizontal
                | keybinds::Action::ToolTrend
                | keybinds::Action::ToolRectangle
                | keybinds::Action::ToolFibonacci => {
                    let tool = match action {
                        keybinds::Action::ToolHorizontal => DrawingTool::Horizontal,
                        keybinds::Action::ToolTrend => DrawingTool::Trend,
                        keybinds::Action::ToolRectangle => DrawingTool::Rectangle,
                        keybinds::Action::ToolFibonacci => DrawingTool::Fibonacci,
                        _ => DrawingTool::Cursor,
                    };
                    if let Some(button) = draw_toggles_for_keys.borrow().get(&tool) {
                        button.set_active(true);
                    }
                    if let Some(button) = draw_rail_toggles_for_keys.borrow().get(&tool) {
                        button.set_active(true);
                    }
                    glib::Propagation::Stop
                }
                keybinds::Action::Undo => {
                    let mut state = state_for_keys.borrow_mut();
                    if undo_drawing(&mut state) {
                        save_drawings_now(&options_for_keys, &state);
                    }
                    drop(state);
                    chart_for_keys.queue_draw();
                    glib::Propagation::Stop
                }
                keybinds::Action::Redo => {
                    let mut state = state_for_keys.borrow_mut();
                    if redo_drawing(&mut state) {
                        save_drawings_now(&options_for_keys, &state);
                    }
                    drop(state);
                    chart_for_keys.queue_draw();
                    glib::Propagation::Stop
                }
                keybinds::Action::DeleteDrawing => {
                    tracing::debug!("window delete key");
                    let mut state = state_for_keys.borrow_mut();
                    if delete_selected_drawing(&mut state) {
                        save_drawings_now(&options_for_keys, &state);
                        drop(state);
                        chart_for_keys.queue_draw();
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
                keybinds::Action::ClearInteraction => {
                    let mut state = state_for_keys.borrow_mut();
                    let draft = state.drawing_draft.take().is_some();
                    let measure = state.measure.take().is_some();
                    let selection = state.selected_drawing.take().is_some();
                    let tool_changed = state.drawing_tool != DrawingTool::Cursor;
                    if tool_changed {
                        state.drawing_tool = DrawingTool::Cursor;
                    }
                    drop(state);
                    if tool_changed {
                        if let Some(button) =
                            draw_toggles_for_keys.borrow().get(&DrawingTool::Cursor)
                        {
                            button.set_active(true);
                        }
                        if let Some(button) = draw_rail_toggles_for_keys
                            .borrow()
                            .get(&DrawingTool::Cursor)
                        {
                            button.set_active(true);
                        }
                        chart_for_keys.set_cursor_from_name(Some("default"));
                    }
                    let changed = draft || measure || selection || tool_changed;
                    if changed {
                        tracing::debug!(
                            draft,
                            measure,
                            selection,
                            tool_changed,
                            "cleared chart interaction"
                        );
                        chart_for_keys.queue_draw();
                        equity_chart_for_keys.queue_draw();
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
                keybinds::Action::FitChart => {
                    let mut state = state_for_keys.borrow_mut();
                    let bars_key = (state.selected.clone(), state.timeframe);
                    let len = chart_series::series(&state, &bars_key)
                        .map(|bars| bars.len())
                        .unwrap_or(0);
                    if len > 0 {
                        state.visible = chart_widget::fit_window(len);
                        state.offset = 0;
                        state.price_range = None;
                    }
                    drop(state);
                    chart_for_keys.queue_draw();
                    glib::Propagation::Stop
                }
                keybinds::Action::PaneToggleTable => toggle_table(),
                keybinds::Action::PaneToggleWatchlist => toggle_watchlist(),
                _ if action.timeframe().is_some() => {
                    if let Some(timeframe) = action.timeframe() {
                        if let Some((_, button)) = buttons_for_keys
                            .iter()
                            .find(|(value, _)| *value == timeframe)
                        {
                            button.set_active(true);
                        }
                    }
                    glib::Propagation::Stop
                }
                _ if action.portfolio_range().is_some() => {
                    if let Some(range) = action.portfolio_range() {
                        if let Some((_, button)) =
                            ranges_for_keys.iter().find(|(value, _)| *value == range)
                        {
                            button.set_active(true);
                        }
                    }
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        });
        window.add_controller(keys);
    }

    window.present();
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
