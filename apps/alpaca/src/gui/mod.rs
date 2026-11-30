//! GTK4 desktop shell: watchlist, account strip, and candlestick chart.

mod about;
mod alerts;
mod alerts_ui;
mod app;
mod chart_controls;
mod chart_widget;
mod chrome;
mod custom_range;
mod drawing_actions;
mod drawings;
pub mod engine;
mod equity_widget;
mod layout;
mod login;
mod logos;
mod performance;
mod persist;
mod search;
mod search_ui;
mod settings;
mod state;
mod table_tab;
mod tables;
#[cfg(test)]
mod tests;
mod theme;
mod topbar;
mod updates;
mod watch_panel;
mod watchlist;
mod watchlist_dialogs;
mod widgets;
use self::alerts::AlertStore;
pub use self::app::{GuiOptions, MeasureState, QuoteState};
use self::app::{
    MoveWatch, NameAccept, NameValidator, OpenRightSlot, RemoveWatch, WatchRows, CHART_MIN_WIDTH,
    LEFT_PANEL_DEFAULT, PANED_HANDLE_WIDTH, RAIL_WIDTH, RIGHT_PANEL_DEFAULT,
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
use self::theme::{app_icon_name, install_css};
use self::topbar::Topbar;
use self::updates::*;
use self::watch_panel::WatchPanelParts;
use self::watchlist::*;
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
    glib, pango, Application, ApplicationWindow, Button, DrawingArea, DropDown, Image, Label,
    ListBox, ListBoxRow, Orientation, Paned, Stack, ToggleButton, WindowHandle,
};
use rust_decimal::Decimal;
use std::cell::{Cell as StdCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
pub struct AppState {
    pub selected: String,
    pub watchlists: Vec<ui_state::Watchlist>,
    pub timeframe: Timeframe,
    pub assets: Vec<Asset>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub positions_visible: bool,
    pub bars: HashMap<(String, Timeframe), Vec<Bar>>,
    pub quotes: HashMap<String, QuoteState>,
    pub dirty_quotes: HashSet<String>,
    pub visible: usize,
    pub offset: usize,
    pub hover: Option<(f64, f64)>,
    pub measure: Option<MeasureState>,
    pub drawings: DrawingStore,
    pub alerts: AlertStore,
    pub drawing_tool: DrawingTool,
    pub drawing_draft: Option<DrawingDraft>,
    pub drawing_drag: Option<DrawingDrag>,
    pub selected_drawing: Option<usize>,
    pub drawing_undo: Vec<Vec<Drawing>>,
    pub drawing_redo: Vec<Vec<Drawing>>,
    pub commands: async_channel::Sender<Command>,
    pub status: String,
    pub loading: bool,
    pub feed: Feed,
    pub refresh_secs: u64,
    pub account_refresh_secs: u64,
    pub quote_refresh_secs: u64,
    pub auto_scale: bool,
    pub price_range: Option<(f64, f64)>,
    pub equity_stream: StreamState,
    pub crypto_stream: StreamState,
    pub view: ui_state::ChartView,
    pub equity_range: EquityRange,
    pub equity_adjust_cashflows: bool,
    pub equity_extended_hours: bool,
    pub text_scale: u16,
    pub equity_show_stats: bool,
    pub equity_percent_view: bool,
    pub equity_benchmark: bool,
    pub equity: Option<PortfolioHistory>,
    pub benchmark: Option<BenchmarkSeries>,
    pub benchmark_loading: bool,
    pub benchmark_error: Option<String>,
    pub equity_loading: bool,
    pub equity_error: Option<String>,
    pub equity_hover: Option<(f64, f64)>,
}

#[derive(Clone)]
struct WatchRow {
    row: ListBoxRow,
    symbol: String,
    price: Label,
    change: Label,
    prev_close: StdCell<Option<Decimal>>,
}

struct WatchListUi {
    list_box: ListBox,
    section: gtk4::Box,
    empty_label: Label,
    rail_button: ToggleButton,
}

struct Ui {
    chart: DrawingArea,
    equity_chart: DrawingArea,
    subtitle: Label,
    symbol_label: Label,
    badge: Label,
    equity: Label,
    day_pl: Label,
    buying_power: Label,
    positions: Label,
    market: Label,
    status: Label,
    stack: Stack,
    chart_stack: Stack,
    not_found: Label,
    error_body: Label,
    positions_list: ListBox,
    orders_list: ListBox,
    positions_tab: ToggleButton,
    orders_tab: ToggleButton,
    table_title: Label,
    table_tab: Rc<StdCell<TableTab>>,
    connection: Label,
    warning: Label,
    performance: PerformanceWidgets,
    refresh_search: Rc<dyn Fn()>,
    options: ResolveOptions,
}

pub fn run(options: GuiOptions) -> Result<(), Error> {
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
    if let Some(settings) = gtk4::Settings::default() {
        settings.set_gtk_application_prefer_dark_theme(true);
    }
    gtk4::Window::set_default_icon_name("markets.alphacanvas.AlpaCanvas");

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

    let ui_state = ui_state::load(&resolve);
    install_css(ui_state.text_scale);
    let initial_symbol = ui_state.selected.clone();
    let initial_timeframe = ui_state.timeframe;
    let initial_view = ui_state.view;
    let initial_range = ui_state.equity_range;

    let login_options = resolve.clone();
    let assets = AssetCache::discover()
        .load()
        .map(|cached| cached.assets)
        .unwrap_or_default();
    let drawings = drawings::load(&login_options);
    let alerts = alerts::load(&login_options);
    let (updates, commands) = engine::spawn(
        resolve,
        initial_symbol.clone(),
        initial_timeframe,
        ui_state.feed,
        ui_state.refresh_secs,
        ui_state.account_refresh_secs,
        ui_state.quote_refresh_secs,
    );
    let next_watch_id = ui_state
        .watchlists
        .iter()
        .map(|list| list.id + 1)
        .max()
        .unwrap_or(0);
    let state = Rc::new(RefCell::new(AppState {
        selected: initial_symbol.clone(),
        watchlists: ui_state.watchlists.clone(),
        timeframe: initial_timeframe,
        assets,
        positions: Vec::new(),
        orders: Vec::new(),
        positions_visible: true,
        bars: HashMap::new(),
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
        refresh_secs: ui_state.refresh_secs,
        account_refresh_secs: ui_state.account_refresh_secs,
        quote_refresh_secs: ui_state.quote_refresh_secs,
        auto_scale: ui_state.chart_auto_scale,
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
        equity: None,
        benchmark: None,
        benchmark_loading: false,
        benchmark_error: None,
        equity_loading: false,
        equity_error: None,
        equity_hover: None,
    }));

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
    } = topbar::build_topbar(
        &window,
        borderless,
        ui_state.refresh_secs,
        ui_state.account_refresh_secs,
        Market::from_symbol(&initial_symbol),
    );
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

    let WatchPanelParts {
        rows,
        watches,
        watch_body,
        next_id,
        status,
        watch_header_dot,
        watch_header_label,
        add_ticker,
        watch_rail_entries,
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
        draw_menu,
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
        options: login_options.clone(),
        status: status.clone(),
        window: window.clone(),
        next_id: next_id.clone(),
        selected: selected_watch_id.clone(),
        header_dot: watch_header_dot.clone(),
        header_label: watch_header_label.clone(),
        add_ticker: add_ticker.clone(),
        symbol_label: symbol_label.clone(),
        chart: chart.clone(),
        ensure_chart: ensure_chart.clone(),
        open_right: open_right_for_ctx.clone(),
        close_right: close_right_for_ctx,
        right_open: right_open.clone(),
    };

    {
        let ctx = watch_ctx.clone();
        alerts_button.connect_clicked(move |_| {
            alerts_ui::open(&ctx.window, &ctx.state, &ctx.options);
        });
    }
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

    {
        let state = state.clone();
        let rows = rows.clone();
        glib::timeout_add_local(std::time::Duration::from_millis(150), move || {
            flush_watch_quotes(&state, &rows);
            glib::ControlFlow::Continue
        });
    }

    {
        let state = state.clone();
        let list = positions_list_timer;
        let chart = positions_chart_timer;
        let connection = connection_timer;
        glib::timeout_add_seconds_local(1, move || {
            if refresh_position_prices(&state) {
                let positions = state.borrow().positions.clone();
                update_positions_list(&list, &positions);
                chart.queue_draw();
            }
            let (status, refresh_secs, account_secs, market) = {
                let state = state.borrow();
                (
                    connection_status(&state),
                    state.refresh_secs,
                    state.account_refresh_secs,
                    Market::from_symbol(&state.selected),
                )
            };
            set_connection(&connection, &status, refresh_secs, account_secs, market);
            glib::ControlFlow::Continue
        });
    }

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
        let draw_menu_for_keys = draw_menu.clone();
        let refresh_stack_for_keys = refresh_stack.clone();
        let refresh_spinner_for_keys = refresh_spinner.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            let ctrl = modifiers.contains(gtk4::gdk::ModifierType::CONTROL_MASK);
            let shift = modifiers.contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let text_focus = gtk4::prelude::GtkWindowExt::focus(&window_for_keys)
                .is_some_and(|widget| widget.is::<gtk4::Editable>());

            if ctrl && (key == gtk4::gdk::Key::f || key == gtk4::gdk::Key::F) {
                search_for_keys.grab_focus();
                return glib::Propagation::Stop;
            }
            if ctrl && key == gtk4::gdk::Key::comma {
                open_settings(&window_for_keys, &state_for_keys, &options_for_keys);
                return glib::Propagation::Stop;
            }
            if (ctrl && key == gtk4::gdk::Key::r) || key == gtk4::gdk::Key::F5 {
                spin_refresh(&refresh_stack_for_keys, &refresh_spinner_for_keys);
                let mut state = state_for_keys.borrow_mut();
                state.loading = true;
                let _ = state.commands.try_send(Command::Refresh);
                return glib::Propagation::Stop;
            }
            if key == gtk4::gdk::Key::F1 {
                open_settings(&window_for_keys, &state_for_keys, &options_for_keys);
                return glib::Propagation::Stop;
            }
            if ctrl && key == gtk4::gdk::Key::e {
                let is_equity = state_for_keys.borrow().view == ui_state::ChartView::Equity;
                if is_equity {
                    chart_view_for_keys.set_active(true);
                } else {
                    equity_view_for_keys.set_active(true);
                }
                return glib::Propagation::Stop;
            }
            if text_focus {
                return glib::Propagation::Proceed;
            }

            if key == gtk4::gdk::Key::a || key == gtk4::gdk::Key::A {
                alerts_ui::open(&window_for_keys, &state_for_keys, &options_for_keys);
                return glib::Propagation::Stop;
            }
            if (key == gtk4::gdk::Key::d || key == gtk4::gdk::Key::D)
                && state_for_keys.borrow().view == ui_state::ChartView::Chart
            {
                draw_menu_for_keys.popup();
                return glib::Propagation::Stop;
            }

            let tool = match key {
                gtk4::gdk::Key::v | gtk4::gdk::Key::V => Some(DrawingTool::Cursor),
                gtk4::gdk::Key::h | gtk4::gdk::Key::H => Some(DrawingTool::Horizontal),
                gtk4::gdk::Key::t | gtk4::gdk::Key::T => Some(DrawingTool::Trend),
                gtk4::gdk::Key::r | gtk4::gdk::Key::R => Some(DrawingTool::Rectangle),
                gtk4::gdk::Key::b | gtk4::gdk::Key::B => Some(DrawingTool::Fibonacci),
                _ => None,
            };
            if let Some(tool) = tool {
                if state_for_keys.borrow().view == ui_state::ChartView::Chart {
                    if let Some(button) = draw_toggles_for_keys.borrow().get(&tool) {
                        button.set_active(true);
                    }
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }

            if ctrl && key == gtk4::gdk::Key::z {
                let mut state = state_for_keys.borrow_mut();
                let changed = if shift {
                    redo_drawing(&mut state)
                } else {
                    undo_drawing(&mut state)
                };
                if changed {
                    save_drawings_now(&options_for_keys, &state);
                }
                drop(state);
                chart_for_keys.queue_draw();
                return glib::Propagation::Stop;
            }
            if ctrl && key == gtk4::gdk::Key::y {
                let mut state = state_for_keys.borrow_mut();
                if redo_drawing(&mut state) {
                    save_drawings_now(&options_for_keys, &state);
                }
                drop(state);
                chart_for_keys.queue_draw();
                return glib::Propagation::Stop;
            }
            if key == gtk4::gdk::Key::Delete {
                tracing::debug!("window delete key");
                let mut state = state_for_keys.borrow_mut();
                if delete_selected_drawing(&mut state) {
                    save_drawings_now(&options_for_keys, &state);
                    drop(state);
                    chart_for_keys.queue_draw();
                    return glib::Propagation::Stop;
                }
            }
            if key == gtk4::gdk::Key::Escape {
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
                    if let Some(button) = draw_toggles_for_keys.borrow().get(&DrawingTool::Cursor) {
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
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }

            let equity_view_active = state_for_keys.borrow().view == ui_state::ChartView::Equity;
            if !equity_view_active && (key == gtk4::gdk::Key::f || key == gtk4::gdk::Key::F) {
                let mut state = state_for_keys.borrow_mut();
                let bars_key = (state.selected.clone(), state.timeframe);
                let len = state.bars.get(&bars_key).map(Vec::len).unwrap_or(0);
                if len > 0 {
                    state.visible = chart_widget::fit_window(len);
                    state.offset = 0;
                    state.price_range = None;
                }
                drop(state);
                chart_for_keys.queue_draw();
                return glib::Propagation::Stop;
            }
            if equity_view_active {
                let range = match key {
                    gtk4::gdk::Key::_1 => Some(PortfolioRange::Day),
                    gtk4::gdk::Key::_2 => Some(PortfolioRange::Week),
                    gtk4::gdk::Key::_3 => Some(PortfolioRange::Month),
                    gtk4::gdk::Key::_4 => Some(PortfolioRange::Quarter),
                    gtk4::gdk::Key::_5 => Some(PortfolioRange::Year),
                    gtk4::gdk::Key::_6 => Some(PortfolioRange::All),
                    _ => None,
                };
                if let Some(range) = range {
                    if let Some((_, button)) =
                        ranges_for_keys.iter().find(|(value, _)| *value == range)
                    {
                        button.set_active(true);
                    }
                    return glib::Propagation::Stop;
                }
            } else {
                let timeframe = match key {
                    gtk4::gdk::Key::_1 => Some(Timeframe::Min1),
                    gtk4::gdk::Key::_2 => Some(Timeframe::Min5),
                    gtk4::gdk::Key::_3 => Some(Timeframe::Min15),
                    gtk4::gdk::Key::_4 => Some(Timeframe::Hour1),
                    gtk4::gdk::Key::_5 => Some(Timeframe::Day1),
                    _ => None,
                };
                if let Some(timeframe) = timeframe {
                    if let Some((_, button)) = buttons_for_keys
                        .iter()
                        .find(|(value, _)| *value == timeframe)
                    {
                        button.set_active(true);
                    }
                    return glib::Propagation::Stop;
                }
            }
            if key == gtk4::gdk::Key::slash {
                search_for_keys.grab_focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        window.add_controller(keys);
    }

    window.present();
    {
        let focus_watch = focus_watch.clone();
        glib::idle_add_local_once(move || focus_watch());
    }

    if open_login {
        let commands = state.borrow().commands.clone();
        login::open(&window, login_options, commands);
    }
}
