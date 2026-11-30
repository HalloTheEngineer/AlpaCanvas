//! GTK4 desktop shell: watchlist, account strip, and candlestick chart.

mod about;
mod alerts;
mod alerts_ui;
mod chart_widget;
mod chrome;
mod drawings;
pub mod engine;
mod equity_widget;
mod login;
mod logos;
mod state;

use self::alerts::AlertStore;
use self::drawings::{Drawing, DrawingDraft, DrawingDrag, DrawingStore, DrawingTool};
use self::engine::{Command, Snapshot, StreamState, Update};
use self::state as ui_state;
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

const LEFT_PANEL_DEFAULT: i32 = 348;
const RIGHT_PANEL_DEFAULT: i32 = 240;
const CHART_MIN_WIDTH: i32 = 500;
const RAIL_WIDTH: i32 = 44;
const PANED_HANDLE_WIDTH: i32 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TableTab {
    Positions,
    Orders,
}

const fn short_timeframe(timeframe: Timeframe) -> &'static str {
    match timeframe {
        Timeframe::Min1 => "1m",
        Timeframe::Min5 => "5m",
        Timeframe::Min15 => "15m",
        Timeframe::Hour1 => "1h",
        Timeframe::Day1 => "1D",
        _ => "1D",
    }
}

impl TableTab {
    const fn title(self) -> &'static str {
        match self {
            Self::Positions => "POSITIONS",
            Self::Orders => "ORDERS",
        }
    }

    const fn page(self) -> &'static str {
        match self {
            Self::Positions => "positions",
            Self::Orders => "orders",
        }
    }
}

pub struct GuiOptions {
    pub profile: Option<String>,
    pub config_dir: Option<PathBuf>,
    pub backend: Backend,
    pub open_login: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureState {
    pub start: MeasurePoint,
    pub end: Option<MeasurePoint>,
}

#[derive(Clone, Copy, Debug)]
pub struct QuoteState {
    pub price: Decimal,
    pub change_pct: Option<Decimal>,
    pub prev_close: Option<Decimal>,
}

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

type RemoveWatch = Rc<dyn Fn(u64, &str)>;
type MoveWatch = Rc<dyn Fn(u64, &str, &str)>;
type WatchRows = Rc<RefCell<HashMap<(u64, String), WatchRow>>>;
type NameValidator = Rc<dyn Fn(&str) -> Result<String, String>>;
type NameAccept = Rc<dyn Fn(String)>;
type OpenRightSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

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

#[derive(Clone)]
struct PerformanceWidgets {
    panel: gtk4::Box,
    period: Label,
    drawdown: Label,
    best: Label,
    worst: Label,
    volatility: Label,
    win: Label,
    benchmark: Label,
    monthly_section: gtk4::Box,
    monthly: gtk4::Box,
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

    let title = Label::new(Some("AlpaCanvas"));
    title.add_css_class("app-title");
    title.set_xalign(0.0);
    let subtitle = Label::new(Some("starting…"));
    subtitle.add_css_class("app-subtitle");
    subtitle.set_xalign(0.0);
    subtitle.set_ellipsize(pango::EllipsizeMode::End);
    subtitle.set_width_chars(42);
    let title_box = gtk4::Box::new(Orientation::Vertical, 1);
    title_box.set_valign(gtk4::Align::Center);
    title_box.append(&title);
    title_box.append(&subtitle);

    let badge = Label::new(None);
    badge.add_css_class("mode-badge");
    badge.set_markup("<span foreground=\"#34d399\" weight=\"bold\">PAPER</span>");

    let warning = Label::new(None);
    warning.add_css_class("warning-label");
    warning.set_markup("<span foreground=\"#f5b544\" weight=\"bold\">⚠</span>");
    warning.set_visible(false);

    let connection = Label::new(None);
    connection.add_css_class("connection-label");
    set_connection(
        &connection,
        &StreamState::Connecting,
        ui_state.refresh_secs,
        ui_state.account_refresh_secs,
        Market::from_symbol(&initial_symbol),
    );

    let search = gtk4::Entry::new();
    search.add_css_class("symbol-search");
    search.set_placeholder_text(Some("Search symbol  ·  /"));
    search.set_tooltip_text(Some("Focus with / or Ctrl+F"));
    search.set_width_chars(16);
    search.set_max_width_chars(24);
    search.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("system-search-symbolic"),
    );
    search.set_icon_tooltip_text(gtk4::EntryIconPosition::Primary, Some("Ticker search"));

    let refresh_icon = Image::from_icon_name("view-refresh-symbolic");
    let refresh_spinner = gtk4::Spinner::new();
    refresh_spinner.set_size_request(16, 16);
    let refresh_stack = gtk4::Stack::new();
    refresh_stack.add_named(&refresh_icon, Some("icon"));
    refresh_stack.add_named(&refresh_spinner, Some("spin"));
    refresh_stack.set_visible_child_name("icon");
    let refresh = Button::new();
    refresh.set_child(Some(&refresh_stack));
    refresh.add_css_class("toolbar-button");
    refresh.set_tooltip_text(Some("Refresh now"));

    let alerts_button = Button::from_icon_name("alarm-symbolic");
    alerts_button.add_css_class("toolbar-button");
    alerts_button.set_tooltip_text(Some("Price alerts"));

    let sign_in = Button::from_icon_name("avatar-default-symbolic");
    sign_in.add_css_class("toolbar-button");
    sign_in.set_tooltip_text(Some("Sign in or switch account"));

    let settings_button = Button::from_icon_name("emblem-system-symbolic");
    settings_button.add_css_class("toolbar-button");
    settings_button.set_tooltip_text(Some("Settings (Ctrl+,)"));

    let about_button = Button::from_icon_name("help-about-symbolic");
    about_button.add_css_class("toolbar-button");
    about_button.set_tooltip_text(Some("About AlpaCanvas"));

    let app_icon = Image::from_icon_name(app_icon_name());
    app_icon.set_pixel_size(28);
    app_icon.add_css_class("app-icon");

    let drag_box = gtk4::Box::new(Orientation::Horizontal, 10);
    drag_box.set_valign(gtk4::Align::Center);
    drag_box.append(&app_icon);
    drag_box.append(&title_box);

    let drag_handle = WindowHandle::new();
    drag_handle.add_css_class("title-drag");
    drag_handle.set_hexpand(true);
    drag_handle.set_child(Some(&drag_box));

    let topbar = gtk4::Box::new(Orientation::Horizontal, 10);
    topbar.add_css_class("topbar");
    topbar.append(&drag_handle);
    topbar.append(&connection);
    topbar.append(&warning);
    topbar.append(&badge);
    topbar.append(&search);
    topbar.append(&refresh);
    topbar.append(&alerts_button);
    topbar.append(&about_button);
    topbar.append(&settings_button);
    topbar.append(&sign_in);
    {
        let parent = window.clone();
        about_button.connect_clicked(move |_| about::open(&parent));
    }

    if borderless {
        let minimize = chrome::window_control("−", "Minimize");
        let maximize = chrome::window_control("□", "Maximize");
        let close = chrome::window_control("×", "Close");
        close.add_css_class("window-close");

        {
            let window = window.clone();
            minimize.connect_clicked(move |_| window.minimize());
        }
        {
            let window_for_click = window.clone();
            let window_for_notify = window.clone();
            let maximize = maximize.clone();
            maximize.connect_clicked(move |_| {
                if window_for_click.is_maximized() {
                    window_for_click.unmaximize();
                } else {
                    window_for_click.maximize();
                }
            });
            window_for_notify.connect_maximized_notify(move |window| {
                maximize.set_label(if window.is_maximized() { "❐" } else { "□" });
            });
        }
        {
            let window = window.clone();
            close.connect_clicked(move |_| window.close());
        }

        let controls = gtk4::Box::new(Orientation::Horizontal, 2);
        controls.add_css_class("window-controls");
        controls.append(&minimize);
        controls.append(&maximize);
        controls.append(&close);
        topbar.append(&controls);
    }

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

    let rows: WatchRows = Rc::new(RefCell::new(HashMap::new()));
    let watches: Rc<RefCell<HashMap<u64, WatchListUi>>> = Rc::new(RefCell::new(HashMap::new()));
    let watch_body = gtk4::Box::new(Orientation::Vertical, 0);
    watch_body.add_css_class("watch-list-body");
    let next_id = Rc::new(StdCell::new(next_watch_id));

    let status = Label::new(Some("starting…"));
    status.set_xalign(0.0);
    status.set_hexpand(true);
    status.set_ellipsize(pango::EllipsizeMode::End);
    status.set_margin_start(14);
    status.set_margin_end(8);
    status.set_margin_top(6);
    status.set_margin_bottom(6);

    let watch_header_dot = Label::new(None);
    watch_header_dot.add_css_class("watch-header-dot");
    watch_header_dot.set_xalign(0.0);
    let watch_header_label = Label::new(Some("Watchlists"));
    watch_header_label.add_css_class("panel-title");
    watch_header_label.add_css_class("watch-header-label");
    watch_header_label.set_xalign(0.0);
    watch_header_label.set_hexpand(true);
    watch_header_label.set_ellipsize(pango::EllipsizeMode::End);
    let add_ticker = Button::from_icon_name("list-add-symbolic");
    add_ticker.add_css_class("flat");
    add_ticker.add_css_class("watch-header-button");
    add_ticker.set_tooltip_text(Some("Add the current chart symbol"));
    let watch_header = gtk4::Box::new(Orientation::Horizontal, 6);
    watch_header.add_css_class("watch-panel-header");
    watch_header.set_margin_top(10);
    watch_header.set_margin_bottom(6);
    watch_header.set_margin_start(12);
    watch_header.set_margin_end(8);
    watch_header.append(&watch_header_dot);
    watch_header.append(&watch_header_label);
    watch_header.append(&add_ticker);

    let watch_rail_entries = gtk4::Box::new(Orientation::Vertical, 6);
    watch_rail_entries.add_css_class("watch-rail-entries");
    let selected_watch_id = Rc::new(StdCell::new(
        state
            .borrow()
            .watchlists
            .first()
            .map(|list| list.id)
            .unwrap_or(0),
    ));
    let right_open = Rc::new(StdCell::new(false));
    let open_right_slot: OpenRightSlot = Rc::new(RefCell::new(None));
    let open_right_for_ctx: Rc<dyn Fn()> = Rc::new({
        let slot = open_right_slot.clone();
        move || {
            if let Some(open) = slot.borrow().as_ref() {
                open();
            }
        }
    });
    let close_right_slot: OpenRightSlot = Rc::new(RefCell::new(None));
    let close_right_for_ctx: Rc<dyn Fn()> = Rc::new({
        let slot = close_right_slot.clone();
        move || {
            if let Some(close) = slot.borrow().as_ref() {
                close();
            }
        }
    });

    let watch_scroll = gtk4::ScrolledWindow::new();
    watch_scroll.set_child(Some(&watch_body));
    watch_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    watch_scroll.set_vexpand(true);

    let watch_panel = gtk4::Box::new(Orientation::Vertical, 0);
    watch_panel.add_css_class("watch-panel");
    watch_panel.append(&watch_header);
    watch_panel.append(&watch_scroll);

    let symbol_label = Label::new(Some(&initial_symbol));
    symbol_label.add_css_class("title-3");
    symbol_label.add_css_class("chart-symbol");
    symbol_label.set_xalign(0.0);
    symbol_label.set_ellipsize(pango::EllipsizeMode::End);
    symbol_label.set_max_width_chars(8);
    symbol_label.set_tooltip_text(Some(&initial_symbol));

    let tf_box = gtk4::Box::new(Orientation::Horizontal, 0);
    tf_box.add_css_class("linked");
    let mut group: Option<ToggleButton> = None;
    let mut tf_buttons: Vec<(Timeframe, ToggleButton)> = Vec::new();
    for timeframe in [
        Timeframe::Min1,
        Timeframe::Min5,
        Timeframe::Min15,
        Timeframe::Hour1,
        Timeframe::Day1,
    ] {
        let button = ToggleButton::with_label(short_timeframe(timeframe));
        button.set_tooltip_text(Some(timeframe.as_api()));
        button.add_css_class("flat");
        button.add_css_class("tf");
        if let Some(first) = &group {
            button.set_group(Some(first));
        } else {
            group = Some(button.clone());
            button.set_active(true);
        }

        let st = state.clone();
        let chart_for_tf = chart.clone();
        let options_for_tf = login_options.clone();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            if state.timeframe == timeframe {
                return;
            }
            state.timeframe = timeframe;
            state.offset = 0;
            state.price_range = None;
            state.measure = None;
            state.drawing_draft = None;
            state.selected_drawing = None;
            state.drawing_undo.clear();
            state.drawing_redo.clear();
            state.loading = true;
            let symbol = state.selected.clone();
            let _ = state.commands.try_send(Command::Select {
                symbol: symbol.clone(),
                timeframe,
            });
            drop(state);
            chart_for_tf.queue_draw();
            persist(&options_for_tf, &st);
        });
        tf_buttons.push((timeframe, button.clone()));
        tf_box.append(&button);
    }

    if let Some((_, button)) = tf_buttons
        .iter()
        .find(|(timeframe, _)| *timeframe == initial_timeframe)
    {
        button.set_active(true);
    }

    let equity_label = Label::new(Some("ACCOUNT EQUITY"));
    equity_label.add_css_class("equity-symbol");
    equity_label.set_xalign(0.0);

    let custom_label = Label::new(None);
    custom_label.add_css_class("caption");
    custom_label.add_css_class("dim-label");
    custom_label.set_ellipsize(pango::EllipsizeMode::End);
    custom_label.set_max_width_chars(24);
    if initial_range.is_custom() {
        custom_label.set_text(&initial_range.description());
    } else {
        custom_label.set_visible(false);
    }

    let range_box = gtk4::Box::new(Orientation::Horizontal, 0);
    range_box.add_css_class("linked");
    let mut range_group: Option<ToggleButton> = None;
    let mut range_buttons: Vec<(PortfolioRange, ToggleButton)> = Vec::new();
    for range in PortfolioRange::all().iter().copied() {
        let button = ToggleButton::with_label(range.label());
        button.add_css_class("flat");
        button.add_css_class("tf");
        if let Some(first) = &range_group {
            button.set_group(Some(first));
        } else {
            range_group = Some(button.clone());
        }

        let st = state.clone();
        let options_for_range = login_options.clone();
        let custom_label_for_range = custom_label.clone();
        button.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            let next = EquityRange::preset(range);
            if state.equity_range == next {
                return;
            }
            state.equity_range = next;
            state.equity = None;
            state.measure = None;
            state.benchmark = None;
            state.benchmark_loading = false;
            state.benchmark_error = None;
            state.equity_error = None;
            state.equity_loading = true;
            let visible = state.view == ui_state::ChartView::Equity;
            let reporting = equity_reporting(state.equity_extended_hours);
            let benchmark = state.equity_benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible,
                range: next,
                reporting,
                benchmark,
            });
            drop(state);
            custom_label_for_range.set_visible(false);
            persist(&options_for_range, &st);
        });
        range_buttons.push((range, button.clone()));
        range_box.append(&button);
    }
    if let EquityRange::Preset {
        range: initial_preset,
    } = initial_range
    {
        if let Some((_, button)) = range_buttons
            .iter()
            .find(|(range, _)| *range == initial_preset)
        {
            button.set_active(true);
        }
    }

    let equity_menu = gtk4::MenuButton::new();
    equity_menu.set_icon_name("view-more-symbolic");
    equity_menu.set_tooltip_text(Some("Equity options"));
    equity_menu.add_css_class("flat");
    equity_menu.add_css_class("tf");

    let menu_popover = gtk4::Popover::new();
    menu_popover.add_css_class("context-menu");
    let menu_box = gtk4::Box::new(Orientation::Vertical, 6);
    menu_box.set_margin_top(8);
    menu_box.set_margin_bottom(8);
    menu_box.set_margin_start(8);
    menu_box.set_margin_end(8);

    let adjust_check = gtk4::CheckButton::with_label("Exclude cashflows");
    adjust_check.set_active(state.borrow().equity_adjust_cashflows);
    {
        let st = state.clone();
        let options = login_options.clone();
        let chart = equity_chart.clone();
        let widgets = performance.clone();
        adjust_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_adjust_cashflows == check.is_active() {
                return;
            }
            state.equity_adjust_cashflows = check.is_active();
            drop(state);
            chart.queue_draw();
            widgets.populate(&st.borrow());
            persist(&options, &st);
        });
    }

    let extended_check = gtk4::CheckButton::with_label("Extended hours");
    extended_check.set_active(state.borrow().equity_extended_hours);
    {
        let st = state.clone();
        let options = login_options.clone();
        let chart = equity_chart.clone();
        let widgets = performance.clone();
        extended_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_extended_hours == check.is_active() {
                return;
            }
            state.equity_extended_hours = check.is_active();
            state.equity = None;
            state.benchmark = None;
            state.benchmark_loading = false;
            state.benchmark_error = None;
            state.equity_error = None;
            let visible = state.view == ui_state::ChartView::Equity;
            state.equity_loading = visible;
            let range = state.equity_range;
            let reporting = equity_reporting(state.equity_extended_hours);
            let benchmark = state.equity_benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            chart.queue_draw();
            widgets.populate(&st.borrow());
            persist(&options, &st);
        });
    }

    let benchmark_check = gtk4::CheckButton::with_label("Compare to SPY");
    benchmark_check.set_active(state.borrow().equity_benchmark);
    {
        let st = state.clone();
        let options = login_options.clone();
        let chart = equity_chart.clone();
        let widgets = performance.clone();
        benchmark_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_benchmark == check.is_active() {
                return;
            }
            state.equity_benchmark = check.is_active();
            if !state.equity_benchmark {
                state.benchmark = None;
                state.benchmark_loading = false;
                state.benchmark_error = None;
            } else {
                state.benchmark_loading = state.view == ui_state::ChartView::Equity;
            }
            let visible = state.view == ui_state::ChartView::Equity;
            let range = state.equity_range;
            let reporting = equity_reporting(state.equity_extended_hours);
            let benchmark = state.equity_benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            chart.queue_draw();
            widgets.populate(&st.borrow());
            persist(&options, &st);
        });
    }

    let percent_check = gtk4::CheckButton::with_label("Percent return");
    percent_check.set_active(state.borrow().equity_percent_view);
    {
        let st = state.clone();
        let options = login_options.clone();
        let chart = equity_chart.clone();
        percent_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_percent_view == check.is_active() {
                return;
            }
            state.equity_percent_view = check.is_active();
            drop(state);
            chart.queue_draw();
            persist(&options, &st);
        });
    }

    let custom_button = Button::with_label("Custom range…");
    custom_button.add_css_class("flat");
    custom_button.set_halign(gtk4::Align::Fill);
    {
        let st = state.clone();
        let options = login_options.clone();
        let parent = window.clone();
        let buttons = range_buttons.clone();
        let label = custom_label.clone();
        let popover = menu_popover.clone();
        custom_button.connect_clicked(move |_| {
            popover.popdown();
            open_custom_range(&parent, &st, &options, &buttons, &label);
        });
    }

    menu_box.append(&adjust_check);
    menu_box.append(&extended_check);
    menu_box.append(&benchmark_check);
    menu_box.append(&percent_check);
    menu_box.append(&gtk4::Separator::new(Orientation::Horizontal));
    menu_box.append(&custom_button);
    menu_popover.set_child(Some(&menu_box));
    equity_menu.set_popover(Some(&menu_popover));

    let stats_button = ToggleButton::with_label("Stats");
    stats_button.add_css_class("flat");
    stats_button.add_css_class("tf");
    stats_button.set_tooltip_text(Some("Show performance details"));
    stats_button.set_active(state.borrow().equity_show_stats);
    {
        let st = state.clone();
        let options = login_options.clone();
        let widgets = performance.clone();
        stats_button.connect_toggled(move |button| {
            let mut state = st.borrow_mut();
            if state.equity_show_stats == button.is_active() {
                return;
            }
            state.equity_show_stats = button.is_active();
            let show = state.equity_show_stats && state.view == ui_state::ChartView::Equity;
            drop(state);
            widgets.panel.set_visible(show);
            if show {
                widgets.populate(&st.borrow());
            }
            persist(&options, &st);
        });
    }

    let view_box = gtk4::Box::new(Orientation::Horizontal, 0);
    view_box.add_css_class("linked");
    let chart_view = ToggleButton::with_label("Chart");
    chart_view.add_css_class("flat");
    chart_view.add_css_class("tf");
    let equity_view = ToggleButton::with_label("Equity");
    equity_view.add_css_class("flat");
    equity_view.add_css_class("tf");
    equity_view.set_group(Some(&chart_view));
    view_box.append(&chart_view);
    view_box.append(&equity_view);
    if initial_view == ui_state::ChartView::Equity {
        equity_view.set_active(true);
    } else {
        chart_view.set_active(true);
    }

    let draw_menu = gtk4::MenuButton::new();
    draw_menu.set_icon_name("document-edit-symbolic");
    draw_menu.set_tooltip_text(Some("Drawing tools (D)"));
    draw_menu.add_css_class("flat");
    draw_menu.add_css_class("tf");
    let draw_popover = gtk4::Popover::new();
    draw_popover.add_css_class("context-menu");
    let draw_box = gtk4::Box::new(Orientation::Vertical, 4);
    draw_box.set_margin_top(8);
    draw_box.set_margin_bottom(8);
    draw_box.set_margin_start(8);
    draw_box.set_margin_end(8);
    let mut draw_group: Option<ToggleButton> = None;
    let draw_toggles = Rc::new(RefCell::new(HashMap::new()));
    for tool in DrawingTool::ALL {
        let button = ToggleButton::with_label(tool.label());
        button.add_css_class("flat");
        let shortcut = match tool {
            DrawingTool::Cursor => "V",
            DrawingTool::Horizontal => "H",
            DrawingTool::Trend => "T",
            DrawingTool::Rectangle => "R",
            DrawingTool::Fibonacci => "B",
        };
        button.set_tooltip_text(Some(&format!("{} ({shortcut})", tool.label())));
        if let Some(first) = &draw_group {
            button.set_group(Some(first));
        } else {
            draw_group = Some(button.clone());
        }
        draw_toggles.borrow_mut().insert(tool, button.clone());
        if state.borrow().drawing_tool == tool {
            button.set_active(true);
        }
        {
            let st = state.clone();
            let chart = chart.clone();
            let popover = draw_popover.clone();
            button.connect_toggled(move |button| {
                if !button.is_active() {
                    return;
                }
                let mut state = st.borrow_mut();
                state.drawing_tool = tool;
                state.drawing_draft = None;
                state.selected_drawing = None;
                drop(state);
                tracing::debug!(tool = tool.label(), "drawing tool selected");
                chart.set_cursor_from_name(Some(tool.cursor_name()));
                chart.queue_draw();
                popover.popdown();
            });
        }
        draw_box.append(&button);
    }
    draw_box.append(&gtk4::Separator::new(Orientation::Horizontal));
    let style_title = Label::new(Some("SELECTED STYLE"));
    style_title.add_css_class("settings-section");
    style_title.set_xalign(0.0);
    draw_box.append(&style_title);
    let style_hint = Label::new(Some("Select a drawing, then pick a color or line style."));
    style_hint.add_css_class("caption");
    style_hint.add_css_class("dim-label");
    style_hint.set_xalign(0.0);
    style_hint.set_wrap(true);
    style_hint.set_max_width_chars(30);
    draw_box.append(&style_hint);

    let swatches = gtk4::Box::new(Orientation::Horizontal, 4);
    for (index, hex) in drawings::PALETTE_HEX.iter().enumerate() {
        let button = Button::new();
        button.add_css_class("drawing-swatch");
        button.set_tooltip_text(Some("Set drawing color"));
        let dot = Label::new(None);
        dot.set_markup(&format!(
            "<span foreground=\"{hex}\" size=\"large\">●</span>"
        ));
        button.set_child(Some(&dot));
        let st = state.clone();
        let chart = chart.clone();
        let options = login_options.clone();
        button.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            if style_selected_drawing(&mut state, Some(index as u8), None, None) {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
        swatches.append(&button);
    }
    draw_box.append(&swatches);

    let width_row = gtk4::Box::new(Orientation::Horizontal, 4);
    for (label, width) in [("Thin", 1_u8), ("Normal", 2), ("Bold", 3)] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        let st = state.clone();
        let chart = chart.clone();
        let options = login_options.clone();
        button.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            if style_selected_drawing(&mut state, None, None, Some(width)) {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
        width_row.append(&button);
    }
    draw_box.append(&width_row);

    let dashed = Button::with_label("Toggle dashed");
    dashed.add_css_class("flat");
    dashed.set_halign(gtk4::Align::Fill);
    {
        let st = state.clone();
        let chart = chart.clone();
        let options = login_options.clone();
        dashed.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            let current = state
                .selected_drawing
                .and_then(|index| {
                    state
                        .drawings
                        .get(&state.selected, state.timeframe)
                        .get(index)
                })
                .map(|drawing| drawing.style.dashed)
                .unwrap_or(false);
            if style_selected_drawing(&mut state, None, Some(!current), None) {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
    }
    draw_box.append(&dashed);
    draw_box.append(&gtk4::Separator::new(Orientation::Horizontal));
    for (label, action) in [
        ("Undo", 0_u8),
        ("Redo", 1),
        ("Delete selected", 2),
        ("Clear all", 3),
    ] {
        let button = Button::with_label(label);
        button.add_css_class("flat");
        button.set_halign(gtk4::Align::Fill);
        let st = state.clone();
        let chart = chart.clone();
        let options = login_options.clone();
        button.connect_clicked(move |_| {
            let mut state = st.borrow_mut();
            let changed = match action {
                0 => undo_drawing(&mut state),
                1 => redo_drawing(&mut state),
                2 => delete_selected_drawing(&mut state),
                _ => clear_drawings(&mut state),
            };
            if changed {
                save_drawings_now(&options, &state);
            }
            drop(state);
            chart.queue_draw();
        });
        draw_box.append(&button);
    }
    draw_popover.set_child(Some(&draw_box));
    draw_menu.set_popover(Some(&draw_popover));

    let positions_button = ToggleButton::with_label("Levels");
    positions_button.add_css_class("flat");
    positions_button.add_css_class("tf");
    positions_button.set_tooltip_text(Some(
        "Show the average entry and open-order price levels for this symbol",
    ));
    positions_button.set_active(state.borrow().positions_visible);
    {
        let st = state.clone();
        let chart = chart.clone();
        positions_button.connect_toggled(move |button| {
            st.borrow_mut().positions_visible = button.is_active();
            chart.queue_draw();
        });
    }

    let auto_scale = ToggleButton::with_label("Auto");
    auto_scale.add_css_class("flat");
    auto_scale.add_css_class("tf");
    auto_scale.set_tooltip_text(Some(
        "Auto-scale the price axis. Turn off, then drag the right-hand price axis to stretch or compress it.",
    ));
    auto_scale.set_active(state.borrow().auto_scale);
    {
        let st = state.clone();
        let chart = chart.clone();
        let options = login_options.clone();
        auto_scale.connect_toggled(move |button| {
            let mut state = st.borrow_mut();
            if state.auto_scale == button.is_active() {
                return;
            }
            state.auto_scale = button.is_active();
            state.price_range = if state.auto_scale {
                None
            } else {
                chart_widget::current_price_range(&state)
            };
            drop(state);
            chart.queue_draw();
            persist(&options, &st);
        });
    }

    let price_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    price_controls.append(&symbol_label);
    price_controls.append(&tf_box);
    price_controls.append(&draw_menu);
    price_controls.append(&positions_button);
    price_controls.append(&auto_scale);

    let equity_controls = gtk4::Box::new(Orientation::Horizontal, 6);
    equity_controls.append(&equity_label);
    equity_controls.append(&range_box);
    equity_controls.append(&equity_menu);
    equity_controls.append(&stats_button);
    equity_controls.append(&custom_label);
    equity_controls.set_visible(initial_view == ui_state::ChartView::Equity);
    price_controls.set_visible(initial_view == ui_state::ChartView::Chart);

    let hint = Label::new(Some(if initial_view == ui_state::ChartView::Equity {
        "shift-click: measure   hover: inspect"
    } else {
        "shift-click: measure · scroll: zoom · F: fit · Auto off: drag price axis"
    }));
    hint.add_css_class("caption");
    hint.add_css_class("dim-label");
    hint.set_ellipsize(pango::EllipsizeMode::End);
    hint.set_max_width_chars(60);

    let spacer = gtk4::Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);

    {
        let st = state.clone();
        let stack = chart_stack.clone();
        let price = price_controls.clone();
        let equity = equity_controls.clone();
        let hint_for_view = hint.clone();
        let chart_for_view = chart.clone();
        let options = login_options.clone();
        let performance_for_view = performance.clone();
        chart_view.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            if state.view == ui_state::ChartView::Chart {
                return;
            }
            state.view = ui_state::ChartView::Chart;
            state.measure = None;
            state.drawing_draft = None;
            state.selected_drawing = None;
            let range = state.equity_range;
            let reporting = equity_reporting(state.equity_extended_hours);
            let benchmark = state.equity_benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible: false,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            stack.set_visible_child_name("price");
            price.set_visible(true);
            equity.set_visible(false);
            performance_for_view.panel.set_visible(false);
            hint_for_view.set_text(
                "shift-click: measure · scroll: zoom · F: fit · Auto off: drag price axis",
            );
            chart_for_view.queue_draw();
            persist(&options, &st);
        });
    }
    {
        let st = state.clone();
        let stack = chart_stack.clone();
        let price = price_controls.clone();
        let equity = equity_controls.clone();
        let hint_for_view = hint.clone();
        let equity_for_view = equity_chart.clone();
        let options = login_options.clone();
        let performance_for_view = performance.clone();
        equity_view.connect_toggled(move |button| {
            if !button.is_active() {
                return;
            }
            let mut state = st.borrow_mut();
            if state.view == ui_state::ChartView::Equity {
                return;
            }
            state.view = ui_state::ChartView::Equity;
            state.measure = None;
            state.drawing_draft = None;
            state.selected_drawing = None;
            state.equity_loading = state.equity.is_none();
            state.benchmark_loading = state.equity_benchmark && state.benchmark.is_none();
            let show_stats = state.equity_show_stats;
            let range = state.equity_range;
            let reporting = equity_reporting(state.equity_extended_hours);
            let benchmark = state.equity_benchmark;
            let _ = state.commands.try_send(Command::SetEquityView {
                visible: true,
                range,
                reporting,
                benchmark,
            });
            drop(state);
            stack.set_visible_child_name("equity");
            price.set_visible(false);
            equity.set_visible(true);
            performance_for_view.panel.set_visible(show_stats);
            if show_stats {
                performance_for_view.populate(&st.borrow());
            }
            hint_for_view.set_text("shift-click: measure   hover: inspect");
            equity_for_view.queue_draw();
            persist(&options, &st);
        });
    }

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

    let toolbar = gtk4::Box::new(Orientation::Horizontal, 6);
    toolbar.set_margin_top(8);
    toolbar.set_margin_bottom(4);
    toolbar.set_margin_start(8);
    toolbar.set_margin_end(8);
    toolbar.append(&view_box);
    toolbar.append(&price_controls);
    toolbar.append(&equity_controls);
    toolbar.append(&spacer);
    toolbar.append(&hint);

    let chart_panel = gtk4::Box::new(Orientation::Vertical, 0);
    chart_panel.add_css_class("chart-panel");
    toolbar.add_css_class("chart-toolbar");
    hint.add_css_class("chart-hint");
    chart_panel.append(&toolbar);
    chart_panel.append(&chart_stack);
    chart_panel.append(&performance.panel);

    let (positions_page, positions_list, positions_content) =
        table_page(&position_columns_compact());
    let (orders_page, orders_list, orders_content) = table_page(&order_columns_compact());

    let table_stack = Stack::new();
    table_stack.add_named(&positions_page, Some("positions"));
    table_stack.add_named(&orders_page, Some("orders"));
    table_stack.set_visible_child_name("positions");

    let table_tab = Rc::new(StdCell::new(TableTab::Positions));
    let table_title = Label::new(Some("POSITIONS"));
    table_title.add_css_class("panel-title");
    table_title.set_xalign(0.0);
    table_title.set_hexpand(true);
    let detail_button = Button::with_label("Full");
    detail_button.add_css_class("flat");
    detail_button.add_css_class("table-detail-button");
    detail_button.set_tooltip_text(Some("Open the full positions and orders table"));
    {
        let st = state.clone();
        let parent = window.clone();
        detail_button.connect_clicked(move |_| open_table_reference(&parent, &st));
    }
    let table_header = gtk4::Box::new(Orientation::Horizontal, 6);
    table_header.add_css_class("panel-header");
    table_header.append(&table_title);
    table_header.append(&detail_button);
    let table_panel = gtk4::Box::new(Orientation::Vertical, 0);
    table_panel.add_css_class("table-panel");
    table_panel.append(&table_header);
    table_panel.append(&table_stack);

    let positions_tab = rail_button("view-grid-symbolic", "Positions");
    let orders_tab = rail_button("view-sort-ascending-symbolic", "Orders");

    let left_width = Rc::new(StdCell::new(LEFT_PANEL_DEFAULT));
    let right_width = Rc::new(StdCell::new(RIGHT_PANEL_DEFAULT));
    let left_anim = Rc::new(StdCell::new(0u64));
    let right_anim = Rc::new(StdCell::new(0u64));
    let left_animating = Rc::new(StdCell::new(false));
    let right_animating = Rc::new(StdCell::new(false));
    let left_open = Rc::new(StdCell::new(false));

    chart_panel.set_hexpand(true);
    chart_panel.set_size_request(CHART_MIN_WIDTH, -1);

    let inner_paned = Paned::new(Orientation::Horizontal);
    inner_paned.add_css_class("content-paned");
    inner_paned.set_start_child(Some(&chart_panel));
    inner_paned.set_end_child(Some(&watch_panel));
    inner_paned.set_resize_start_child(true);
    inner_paned.set_resize_end_child(false);
    inner_paned.set_shrink_start_child(false);
    inner_paned.set_shrink_end_child(false);
    inner_paned.set_vexpand(true);
    inner_paned.set_hexpand(true);

    let outer_paned = Paned::new(Orientation::Horizontal);
    outer_paned.add_css_class("content-paned");
    outer_paned.set_start_child(Some(&table_panel));
    outer_paned.set_end_child(Some(&inner_paned));
    outer_paned.set_position(0);
    outer_paned.set_resize_start_child(false);
    outer_paned.set_resize_end_child(true);
    outer_paned.set_shrink_start_child(false);
    outer_paned.set_shrink_end_child(false);
    outer_paned.set_vexpand(true);
    outer_paned.set_hexpand(true);

    table_panel.set_visible(false);
    watch_panel.set_visible(false);
    outer_paned.add_css_class("left-collapsed");
    inner_paned.add_css_class("right-collapsed");

    {
        let open = right_open.clone();
        let animating = right_animating.clone();
        inner_paned.connect_max_position_notify(move |paned| {
            if !open.get() && !animating.get() {
                paned.set_position(paned.width());
            }
        });
    }
    {
        let open = right_open.clone();
        inner_paned.connect_map(move |paned| {
            if !open.get() {
                paned.set_position(paned.width());
            }
        });
    }
    {
        let open = left_open.clone();
        let animating = left_animating.clone();
        let pane = table_panel.clone();
        let width = left_width.clone();
        let positions = positions_content.clone();
        let orders = orders_content.clone();
        outer_paned.connect_position_notify(move |paned| {
            if open.get() && !animating.get() && pane.is_visible() {
                let value = paned.position().max(1);
                width.set(value);
                positions.set_width_request(value);
                orders.set_width_request(value);
            }
        });
    }
    {
        let open = right_open.clone();
        let animating = right_animating.clone();
        let pane = watch_panel.clone();
        let width = right_width.clone();
        inner_paned.connect_position_notify(move |paned| {
            if open.get() && !animating.get() && pane.is_visible() {
                let _ = &paned;
                let pane = pane.clone();
                let width = width.clone();
                glib::idle_add_local_once(move || {
                    if pane.is_visible() {
                        let actual = pane.width();
                        if actual > 0 {
                            width.set(actual);
                        }
                    }
                });
            }
        });
    }

    let set_table_tab: Rc<dyn Fn(TableTab)> = Rc::new({
        let stack = table_stack.clone();
        let tab = table_tab.clone();
        let title = table_title.clone();
        let state = state.clone();
        move |next| {
            tab.set(next);
            stack.set_visible_child_name(next.page());
            let count = {
                let state = state.borrow();
                match next {
                    TableTab::Positions => state.positions.len(),
                    TableTab::Orders => state.orders.len(),
                }
            };
            title.set_text(&format!("{} ({count})", next.title()));
        }
    });

    let close_left: Rc<dyn Fn()> = Rc::new({
        let paned = outer_paned.clone();
        let pane = table_panel.clone();
        let token = left_anim.clone();
        let open = left_open.clone();
        let animating = left_animating.clone();
        let positions = positions_tab.clone();
        let orders = orders_tab.clone();
        move || {
            if !open.get() {
                return;
            }
            open.set(false);
            animating.set(true);
            positions.set_active(false);
            orders.set_active(false);
            paned.remove_css_class("left-collapsed");
            paned.set_shrink_start_child(true);
            let from = paned.position();
            let paned_done = paned.clone();
            let pane = pane.clone();
            let animating = animating.clone();
            animate_paned_position(&paned, &token, from, 0, move || {
                pane.set_visible(false);
                paned_done.add_css_class("left-collapsed");
                paned_done.set_shrink_start_child(false);
                paned_done.set_position(0);
                animating.set(false);
            });
        }
    });

    let open_left: Rc<dyn Fn(TableTab)> = Rc::new({
        let paned = outer_paned.clone();
        let pane = table_panel.clone();
        let token = left_anim.clone();
        let open = left_open.clone();
        let animating = left_animating.clone();
        let width = left_width.clone();
        let positions = positions_tab.clone();
        let orders = orders_tab.clone();
        let positions_content = positions_content.clone();
        let orders_content = orders_content.clone();
        move |tab| {
            if !open.get() {
                open.set(true);
                animating.set(true);
                pane.set_visible(true);
                paned.remove_css_class("left-collapsed");
                paned.set_shrink_start_child(true);
                paned.set_position(0);
                let target = width.get().max(1);
                positions_content.set_width_request(target);
                orders_content.set_width_request(target);
                let paned_done = paned.clone();
                let animating = animating.clone();
                animate_paned_position(&paned, &token, 0, target, move || {
                    paned_done.set_shrink_start_child(false);
                    animating.set(false);
                });
            }
            positions.set_active(tab == TableTab::Positions);
            orders.set_active(tab == TableTab::Orders);
        }
    });

    let toggle_left: Rc<dyn Fn(TableTab)> = Rc::new({
        let open = left_open.clone();
        let current = table_tab.clone();
        let set_tab = set_table_tab.clone();
        let open_left = open_left.clone();
        let close_left = close_left.clone();
        let positions = positions_tab.clone();
        let orders = orders_tab.clone();
        let positions_list = positions_list.clone();
        let orders_list = orders_list.clone();
        move |next| {
            if open.get() && current.get() == next {
                close_left();
                if next == TableTab::Positions {
                    positions.grab_focus();
                } else {
                    orders.grab_focus();
                }
                return;
            }
            set_tab(next);
            open_left(next);
            let list = if next == TableTab::Positions {
                positions_list.clone()
            } else {
                orders_list.clone()
            };
            glib::idle_add_local_once(move || {
                list.grab_focus();
            });
        }
    });
    {
        let toggle = toggle_left.clone();
        positions_tab.connect_clicked(move |_| toggle(TableTab::Positions));
    }
    {
        let toggle = toggle_left.clone();
        orders_tab.connect_clicked(move |_| toggle(TableTab::Orders));
    }

    let focus_first_watch: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let watches = watches.clone();
        let selected = selected_watch_id.clone();
        move || {
            let id = {
                let state = state.borrow();
                let wanted = selected.get();
                state
                    .watchlists
                    .iter()
                    .find(|list| list.id == wanted)
                    .or_else(|| state.watchlists.first())
                    .map(|list| list.id)
            };
            if let Some(id) = id {
                if let Some(ui) = watches.borrow().get(&id) {
                    ui.list_box.grab_focus();
                }
            }
        }
    });

    let close_right: Rc<dyn Fn()> = Rc::new({
        let paned = inner_paned.clone();
        let pane = watch_panel.clone();
        let token = right_anim.clone();
        let open = right_open.clone();
        let animating = right_animating.clone();
        let width = right_width.clone();
        move || {
            if !open.get() {
                return;
            }
            let actual = pane.width().max(width.get()).max(1);
            width.set(actual);
            open.set(false);
            animating.set(true);
            paned.remove_css_class("right-collapsed");
            paned.set_shrink_end_child(true);
            let paned_done = paned.clone();
            let pane = pane.clone();
            let animating = animating.clone();
            animate_pane_width(&paned, &token, actual, 0, move || {
                pane.set_visible(false);
                paned_done.add_css_class("right-collapsed");
                paned_done.set_shrink_end_child(false);
                paned_done.set_position(paned_done.width());
                animating.set(false);
            });
        }
    });

    let open_right: Rc<dyn Fn()> = Rc::new({
        let paned = inner_paned.clone();
        let pane = watch_panel.clone();
        let token = right_anim.clone();
        let open = right_open.clone();
        let animating = right_animating.clone();
        let width = right_width.clone();
        move || {
            if open.get() {
                let focus = focus_first_watch.clone();
                glib::idle_add_local_once(move || focus());
                return;
            }
            open.set(true);
            animating.set(true);
            pane.set_visible(true);
            paned.remove_css_class("right-collapsed");
            paned.set_shrink_end_child(true);
            paned.set_position((paned.width() - PANED_HANDLE_WIDTH).max(0));
            let target = width.get().max(1);
            let paned_done = paned.clone();
            let pane = pane.clone();
            let animating = animating.clone();
            let width = width.clone();
            animate_pane_width(&paned, &token, 0, target, move || {
                paned_done.set_shrink_end_child(false);
                let actual = pane.width();
                if actual > 0 {
                    width.set(actual);
                }
                animating.set(false);
            });
            let focus = focus_first_watch.clone();
            glib::idle_add_local_once(move || focus());
        }
    });

    *open_right_slot.borrow_mut() = Some(open_right.clone());
    *close_right_slot.borrow_mut() = Some(close_right.clone());

    let left_rail = gtk4::Box::new(Orientation::Vertical, 6);
    left_rail.add_css_class("side-rail");
    left_rail.add_css_class("side-rail-left");
    left_rail.set_width_request(RAIL_WIDTH);
    left_rail.set_vexpand(true);
    left_rail.append(&positions_tab);
    left_rail.append(&orders_tab);
    let new_list = Button::from_icon_name("list-add-symbolic");
    new_list.add_css_class("flat");
    new_list.add_css_class("rail-button");
    new_list.set_tooltip_text(Some("New watchlist"));
    {
        let ctx = watch_ctx.clone();
        new_list.connect_clicked(move |_| ctx.create_list());
    }
    let rail_entries_scroll = gtk4::ScrolledWindow::new();
    rail_entries_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    rail_entries_scroll.set_child(Some(&watch_rail_entries));
    rail_entries_scroll.set_vexpand(true);
    let right_rail = gtk4::Box::new(Orientation::Vertical, 6);
    right_rail.add_css_class("side-rail");
    right_rail.add_css_class("side-rail-right");
    right_rail.set_width_request(RAIL_WIDTH);
    right_rail.set_vexpand(true);
    right_rail.append(&rail_entries_scroll);
    right_rail.append(&new_list);

    let shell = gtk4::Box::new(Orientation::Horizontal, 0);
    shell.add_css_class("main-shell");
    shell.set_vexpand(true);
    shell.append(&left_rail);
    shell.append(&outer_paned);
    shell.append(&right_rail);
    let clock = Label::new(Some(""));
    clock.add_css_class("dim-label");
    clock.set_margin_end(14);

    let status_bar = gtk4::Box::new(Orientation::Horizontal, 8);
    status_bar.add_css_class("statusbar");
    status_bar.append(&status);
    status_bar.append(&clock);
    {
        let clock_state = state.clone();
        glib::timeout_add_seconds_local(1, move || {
            let feed = clock_state.borrow().feed;
            clock.set_text(&format!(
                "{} ET · {}",
                alpa_chart::et_now_hms(),
                feed.as_api().to_uppercase()
            ));
            glib::ControlFlow::Continue
        });
    }

    let separator = gtk4::Separator::new(Orientation::Horizontal);

    let content = gtk4::Box::new(Orientation::Vertical, 0);
    content.add_css_class("app-content");
    content.append(&strip);
    content.append(&separator);
    content.append(&shell);
    content.append(&status_bar);

    let error_title = Label::new(None);
    error_title.set_markup("<span size=\"x-large\" weight=\"bold\">Authentication required</span>");
    let error_body = Label::new(Some(
        "Sign in with Alpaca API keys or browser OAuth to load your account. You can also run `alpa login` from a terminal.",
    ));
    error_body.set_wrap(true);
    error_body.set_max_width_chars(72);
    error_body.set_justify(gtk4::Justification::Center);

    let retry = Button::with_label("Retry");
    let error_sign_in = Button::with_label("Sign in…");
    error_sign_in.add_css_class("suggested-action");

    let error_actions = gtk4::Box::new(Orientation::Horizontal, 8);
    error_actions.set_halign(gtk4::Align::Center);
    error_actions.append(&error_sign_in);
    error_actions.append(&retry);

    let error_inner = gtk4::Box::new(Orientation::Vertical, 12);
    error_inner.add_css_class("auth-page");
    error_inner.set_halign(gtk4::Align::Center);
    error_inner.set_valign(gtk4::Align::Center);
    error_inner.set_vexpand(true);
    error_inner.append(&error_title);
    error_inner.append(&error_body);
    error_inner.append(&error_actions);

    let stack = Stack::new();
    stack.add_named(&content, Some("main"));
    stack.add_named(&error_inner, Some("error"));
    stack.set_visible_child_name("main");
    let overlay = gtk4::Overlay::new();
    overlay.set_child(Some(&stack));
    overlay.set_vexpand(true);

    {
        let st = state.clone();
        let ensure_chart_for_positions = ensure_chart.clone();
        let symbol_for_positions = symbol_label.clone();
        let chart_for_positions = chart.clone();
        let options_for_positions = login_options.clone();
        let watches_for_positions = watches.clone();
        let rows_for_positions = rows.clone();
        positions_list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            activate_symbol(
                &symbol,
                &st,
                &symbol_for_positions,
                &chart_for_positions,
                &ensure_chart_for_positions,
                &watches_for_positions,
                &rows_for_positions,
                &options_for_positions,
            );
        });
    }

    {
        let st = state.clone();
        let ensure_chart_for_orders = ensure_chart.clone();
        let symbol_for_orders = symbol_label.clone();
        let chart_for_orders = chart.clone();
        let options_for_orders = login_options.clone();
        let watches_for_orders = watches.clone();
        let rows_for_orders = rows.clone();
        orders_list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            activate_symbol(
                &symbol,
                &st,
                &symbol_for_orders,
                &chart_for_orders,
                &ensure_chart_for_orders,
                &watches_for_orders,
                &rows_for_orders,
                &options_for_orders,
            );
        });
    }

    let search_menu = gtk4::Box::new(Orientation::Vertical, 0);
    search_menu.add_css_class("search-menu");
    search_menu.set_halign(gtk4::Align::Start);
    search_menu.set_valign(gtk4::Align::Start);
    search_menu.set_margin_start(640);
    search_menu.set_margin_top(4);
    search_menu.set_visible(false);
    let search_results = ListBox::new();
    search_results.set_selection_mode(gtk4::SelectionMode::Single);
    search_results.set_activate_on_single_click(true);
    search_results.set_can_focus(false);
    search_results.set_focus_on_click(false);
    search_results.add_css_class("search-results");
    let search_scroll = gtk4::ScrolledWindow::new();
    search_scroll.set_can_focus(false);
    search_scroll.set_focus_on_click(false);
    search_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    search_scroll.set_max_content_height(320);
    search_scroll.set_propagate_natural_height(true);
    search_scroll.set_child(Some(&search_results));
    search_menu.append(&search_scroll);
    overlay.add_overlay(&search_menu);
    let search_hits: Rc<RefCell<Vec<SearchHit>>> = Rc::new(RefCell::new(Vec::new()));
    let search_index = Rc::new(StdCell::new(0usize));

    let refresh_search: Rc<dyn Fn()> = Rc::new({
        let entry = search.clone();
        let menu = search_menu.clone();
        let overlay = overlay.clone();
        let list = search_results.clone();
        let hits = search_hits.clone();
        let index = search_index.clone();
        let st = state.clone();
        move || {
            let state = st.borrow();
            refresh_search_results(
                &entry,
                &menu,
                &overlay,
                &list,
                &hits,
                &index,
                &state.assets,
                &state.watchlists,
            );
        }
    });
    {
        let refresh_search = refresh_search.clone();
        search.connect_changed(move |_| refresh_search());
    }

    {
        let activation = SearchActivation {
            state: state.clone(),
            symbol_label: symbol_label.clone(),
            chart: chart.clone(),
            ensure_chart: ensure_chart.clone(),
            watches: watches.clone(),
            rows: rows.clone(),
            options: login_options.clone(),
        };
        let entry = search.clone();
        let menu = search_menu.clone();
        search_results.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            menu.set_visible(false);
            entry.set_text("");
            activation.activate(&symbol);
        });

        let activation = SearchActivation {
            state: state.clone(),
            symbol_label: symbol_label.clone(),
            chart: chart.clone(),
            ensure_chart: ensure_chart.clone(),
            watches: watches.clone(),
            rows: rows.clone(),
            options: login_options.clone(),
        };
        let menu = search_menu.clone();
        let list = search_results.clone();
        let hits = search_hits.clone();
        search.connect_activate(move |entry| {
            let picked = if menu.is_visible() {
                list.selected_row()
                    .map(|row| row.widget_name().to_string())
                    .or_else(|| hits.borrow().first().map(|hit| hit.symbol.clone()))
            } else {
                None
            };
            let symbol = picked.unwrap_or_else(|| {
                entry
                    .text()
                    .trim()
                    .to_ascii_uppercase()
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string()
            });
            tracing::debug!(%symbol, text = %entry.text(), "search activate");
            if symbol.is_empty() {
                return;
            }
            menu.set_visible(false);
            entry.set_text("");
            activation.activate(&symbol);
        });

        let entry = search.clone();
        let menu = search_menu.clone();
        let list = search_results.clone();
        let hits = search_hits.clone();
        let index = search_index.clone();
        let focus_watch = focus_watch.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| match key {
            gtk4::gdk::Key::Escape => {
                entry.set_text("");
                menu.set_visible(false);
                focus_watch();
                glib::Propagation::Stop
            }
            gtk4::gdk::Key::Down => {
                step_search_selection(&list, &hits, &index, 1);
                glib::Propagation::Stop
            }
            gtk4::gdk::Key::Up => {
                step_search_selection(&list, &hits, &index, -1);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        search.add_controller(keys);
    }

    {
        let menu = search_menu.clone();
        let entry = search.clone();
        let window_for_focus = window.clone();
        let focus = gtk4::EventControllerFocus::new();
        focus.connect_leave(move |_| {
            let menu = menu.clone();
            let entry = entry.clone();
            let window = window_for_focus.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
                let entry_widget = entry.clone().upcast::<gtk4::Widget>();
                let keep = gtk4::prelude::GtkWindowExt::focus(&window).is_some_and(|focused| {
                    focused == entry_widget || widget_has_ancestor(&focused, &entry_widget)
                });
                if !keep {
                    menu.set_visible(false);
                }
            });
        });
        search.add_controller(focus);
    }
    {
        let menu = search_menu.clone();
        window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                menu.set_visible(false);
            }
        });
    }

    {
        let st = state.clone();
        let stack = refresh_stack.clone();
        let spinner = refresh_spinner.clone();
        refresh.connect_clicked(move |_| {
            spin_refresh(&stack, &spinner);
            let mut state = st.borrow_mut();
            state.loading = true;
            let _ = state.commands.try_send(Command::Refresh);
        });
    }

    {
        let st = state.clone();
        let stack_for_retry = stack.clone();
        let status_for_retry = status.clone();
        retry.connect_clicked(move |_| {
            let _ = st.borrow().commands.try_send(Command::Retry);
            stack_for_retry.set_visible_child_name("main");
            status_for_retry.set_text("Retrying…");
        });
    }

    let root = gtk4::Box::new(Orientation::Vertical, 0);
    root.add_css_class("app-root");
    root.append(&topbar);
    root.append(&overlay);
    if borderless {
        // Keep the resize edge outside the content so scrollbars remain usable.
        root.set_margin_top(6);
        root.set_margin_bottom(6);
        root.set_margin_start(6);
        root.set_margin_end(6);
    }
    window.set_child(Some(&root));
    {
        let entry = search.clone();
        let menu = search_menu.clone();
        let window_for_click = window.clone();
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        click.connect_pressed(move |_, _, x, y| {
            if !menu.is_visible() {
                return;
            }
            let inside = |widget: &gtk4::Widget| {
                widget
                    .compute_bounds(&window_for_click)
                    .map(|bounds| {
                        x >= f64::from(bounds.x())
                            && x <= f64::from(bounds.x() + bounds.width())
                            && y >= f64::from(bounds.y())
                            && y <= f64::from(bounds.y() + bounds.height())
                    })
                    .unwrap_or(true)
            };
            let entry = entry.clone().upcast::<gtk4::Widget>();
            let menu = menu.clone().upcast::<gtk4::Widget>();
            if !inside(&entry) && !inside(&menu) {
                menu.set_visible(false);
            }
        });
        window.add_controller(click);
    }
    if borderless {
        chrome::install_resize(window.upcast_ref::<gtk4::Window>());
    }

    {
        let open_login: Rc<dyn Fn()> = Rc::new({
            let window = window.clone();
            let options = login_options.clone();
            let commands = state.borrow().commands.clone();
            move || login::open(&window, options.clone(), commands.clone())
        });
        let open_for_header = open_login.clone();
        sign_in.connect_clicked(move |_| open_for_header());
        let open_for_error = open_login.clone();
        error_sign_in.connect_clicked(move |_| open_for_error());
    }

    {
        let st = state.clone();
        let options = login_options.clone();
        let parent = window.clone();
        settings_button.connect_clicked(move |_| {
            open_settings(&parent, &st, &options);
        });
    }

    {
        let commands = state.borrow().commands.clone();
        let options = login_options.clone();
        let st = state.clone();
        window.connect_close_request(move |_| {
            persist(&options, &st);
            let _ = commands.try_send(Command::Stop);
            glib::Propagation::Proceed
        });
    }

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

fn open_settings(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    let frame = chrome::dialog(parent, "Settings", 480, 760, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 8);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Settings"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let (feed, refresh_secs) = {
        let state = state.borrow();
        (state.feed, state.refresh_secs)
    };

    body.append(&section_label("MARKET DATA"));

    let feed_dd = DropDown::from_strings(&["IEX", "SIP"]);
    feed_dd.set_valign(gtk4::Align::Center);
    feed_dd.set_selected(if feed == Feed::Sip { 1 } else { 0 });
    {
        let st = state.clone();
        let options = options.clone();
        feed_dd.connect_selected_notify(move |dropdown| {
            let next = if dropdown.selected() == 1 {
                Feed::Sip
            } else {
                Feed::Iex
            };
            let mut state = st.borrow_mut();
            if state.feed == next {
                return;
            }
            state.feed = next;
            state.loading = true;
            state.measure = None;
            state.bars.clear();
            let refresh_secs = state.refresh_secs;
            let account_refresh_secs = state.account_refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed: next,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Feed",
        "IEX is free. SIP requires a paid market-data subscription.",
        &feed_dd,
    ));

    let refresh_dd =
        DropDown::from_strings(&["10 seconds", "20 seconds", "30 seconds", "60 seconds"]);
    refresh_dd.set_valign(gtk4::Align::Center);
    let refresh_index = ui_state::REFRESH_OPTIONS
        .iter()
        .position(|value| *value == refresh_secs)
        .unwrap_or(2);
    refresh_dd.set_selected(refresh_index as u32);
    {
        let st = state.clone();
        let options = options.clone();
        refresh_dd.connect_selected_notify(move |dropdown| {
            let Some(secs) = ui_state::REFRESH_OPTIONS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.refresh_secs == secs {
                return;
            }
            state.refresh_secs = secs;
            let feed = state.feed;
            let account_refresh_secs = state.account_refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                refresh_secs: secs,
                account_refresh_secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Chart refresh",
        "REST reconciliation for chart bars. Live WebSocket trades still update the chart continuously.",
        &refresh_dd,
    ));

    let (account_refresh_secs, quote_refresh_secs) = {
        let state = state.borrow();
        (state.account_refresh_secs, state.quote_refresh_secs)
    };
    let account_dd = DropDown::from_strings(&[
        "5 seconds",
        "10 seconds",
        "20 seconds",
        "30 seconds",
        "60 seconds",
    ]);
    account_dd.set_valign(gtk4::Align::Center);
    account_dd.set_selected(
        ui_state::ACCOUNT_REFRESH_OPTIONS
            .iter()
            .position(|value| *value == account_refresh_secs)
            .unwrap_or(1) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        account_dd.connect_selected_notify(move |dropdown| {
            let Some(secs) = ui_state::ACCOUNT_REFRESH_OPTIONS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.account_refresh_secs == secs {
                return;
            }
            state.account_refresh_secs = secs;
            let feed = state.feed;
            let refresh_secs = state.refresh_secs;
            let quote_refresh_secs = state.quote_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                refresh_secs,
                account_refresh_secs: secs,
                quote_refresh_secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Account refresh",
        "Positions, orders, account, and clock. Held-symbol prices also stream over WebSocket.",
        &account_dd,
    ));

    let quote_dd = DropDown::from_strings(&[
        "10 seconds",
        "15 seconds",
        "30 seconds",
        "60 seconds",
        "120 seconds",
    ]);
    quote_dd.set_valign(gtk4::Align::Center);
    quote_dd.set_selected(
        ui_state::QUOTE_REFRESH_OPTIONS
            .iter()
            .position(|value| *value == quote_refresh_secs)
            .unwrap_or(3) as u32,
    );
    {
        let st = state.clone();
        let options = options.clone();
        quote_dd.connect_selected_notify(move |dropdown| {
            let Some(secs) = ui_state::QUOTE_REFRESH_OPTIONS
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.quote_refresh_secs == secs {
                return;
            }
            state.quote_refresh_secs = secs;
            let feed = state.feed;
            let refresh_secs = state.refresh_secs;
            let account_refresh_secs = state.account_refresh_secs;
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                refresh_secs,
                account_refresh_secs,
                quote_refresh_secs: secs,
            });
            drop(state);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Quote fallback",
        "Watchlist snapshot cadence when WebSocket trades are unavailable. Cached batches are reused.",
        &quote_dd,
    ));

    let scale_dd = DropDown::from_strings(&["100%", "110%", "125%", "150%"]);
    scale_dd.set_valign(gtk4::Align::Center);
    let current_scale = state.borrow().text_scale;
    let scale_index = ui_state::TEXT_SCALES
        .iter()
        .position(|value| *value == current_scale)
        .unwrap_or(0);
    scale_dd.set_selected(scale_index as u32);
    {
        let st = state.clone();
        let options = options.clone();
        scale_dd.connect_selected_notify(move |dropdown| {
            let Some(scale) = ui_state::TEXT_SCALES
                .get(dropdown.selected() as usize)
                .copied()
            else {
                return;
            };
            let mut state = st.borrow_mut();
            if state.text_scale == scale {
                return;
            }
            state.text_scale = scale;
            drop(state);
            install_css(scale);
            persist(&options, &st);
        });
    }
    body.append(&settings_row(
        "Text size",
        "Scales app text immediately. Icons and chart drawing labels keep their fixed size.",
        &scale_dd,
    ));

    body.append(&section_label("CACHE"));
    let cache = alpa_client::BarsCache::discover();
    let cache_summary = Label::new(Some(&cache_stats_text(&cache)));
    cache_summary.add_css_class("settings-row-detail");
    cache_summary.set_xalign(0.0);
    cache_summary.set_wrap(true);
    cache_summary.set_max_width_chars(50);

    let clear_cache = Button::with_label("Clear");
    clear_cache.set_valign(gtk4::Align::Center);
    body.append(&settings_row(
        "Historical bars",
        "On-disk bars. The open chart stays loaded.",
        &clear_cache,
    ));
    body.append(&cache_summary);
    if let Some(root) = cache.root() {
        let path = Label::new(Some(&root.display().to_string()));
        path.add_css_class("settings-path");
        path.set_xalign(0.0);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&root.display().to_string()));
        body.append(&path);
    }
    {
        let cache = cache.clone();
        let stats = cache_summary.clone();
        clear_cache.connect_clicked(move |_| match cache.clear() {
            Ok(removed) => stats.set_text(&format!("0 files · 0 B · removed {removed}")),
            Err(error) => stats.set_text(&format!("Clear failed: {error}")),
        });
    }

    let equity_cache = alpa_client::EquityCache::discover();
    let equity_summary = Label::new(Some(&equity_cache_stats_text(&equity_cache)));
    equity_summary.add_css_class("settings-row-detail");
    equity_summary.set_xalign(0.0);
    equity_summary.set_wrap(true);
    equity_summary.set_max_width_chars(50);

    let clear_equity = Button::with_label("Clear");
    clear_equity.set_valign(gtk4::Align::Center);
    body.append(&settings_row(
        "Account equity",
        "Account-scoped, stored 0600. Clear to remove.",
        &clear_equity,
    ));
    body.append(&equity_summary);
    if let Some(root) = equity_cache.root() {
        let path = Label::new(Some(&root.display().to_string()));
        path.add_css_class("settings-path");
        path.set_xalign(0.0);
        path.set_ellipsize(pango::EllipsizeMode::Middle);
        path.set_tooltip_text(Some(&root.display().to_string()));
        body.append(&path);
    }
    {
        let cache = equity_cache.clone();
        let stats = equity_summary.clone();
        clear_equity.connect_clicked(move |_| match cache.clear() {
            Ok(removed) => stats.set_text(&format!("0 files · 0 B · removed {removed}")),
            Err(error) => stats.set_text(&format!("Clear failed: {error}")),
        });
    }

    body.append(&section_label("WINDOW"));
    let decorations = if std::env::var("ALPA_NATIVE_DECORATIONS").as_deref() == Ok("1") {
        "Using the system title bar."
    } else {
        "Borderless chrome. Relaunch with ALPA_NATIVE_DECORATIONS=1 for system title bars."
    };
    let decorations_label = Label::new(Some(decorations));
    decorations_label.add_css_class("settings-row-detail");
    decorations_label.set_xalign(0.0);
    decorations_label.set_wrap(true);
    decorations_label.set_max_width_chars(50);
    body.append(&decorations_label);

    body.append(&section_label("SHORTCUTS"));
    for (keys, action) in [
        ("Ctrl+F  /", "Focus symbol search"),
        ("Ctrl+R  F5", "Refresh chart and quotes"),
        ("Ctrl+E", "Toggle Chart / Equity"),
        ("1 – 6", "Timeframes · equity ranges"),
        ("Delete", "Remove selected watchlist symbol"),
        ("Ctrl+,  F1", "Open settings"),
    ] {
        body.append(&shortcut_row(keys, action));
    }

    let done = Button::with_label("Done");
    done.add_css_class("suggested-action");
    {
        let dialog = dialog.clone();
        done.connect_clicked(move |_| dialog.close());
    }

    let footer = gtk4::Box::new(Orientation::Horizontal, 0);
    footer.add_css_class("settings-footer");
    footer.set_margin_top(8);
    footer.set_margin_bottom(14);
    footer.set_margin_start(20);
    footer.set_margin_end(20);
    footer.set_halign(gtk4::Align::End);
    footer.append(&done);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&body));
    scroll.set_vexpand(true);

    let outer = gtk4::Box::new(Orientation::Vertical, 0);
    outer.append(&scroll);
    outer.append(&gtk4::Separator::new(Orientation::Horizontal));
    outer.append(&footer);
    frame.content.append(&outer);

    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}

fn section_label(text: &str) -> Label {
    let label = Label::new(Some(text));
    label.add_css_class("settings-section");
    label.set_xalign(0.0);
    label.set_margin_top(4);
    label
}

fn settings_row(title: &str, description: &str, control: &impl IsA<gtk4::Widget>) -> gtk4::Box {
    let text = gtk4::Box::new(Orientation::Vertical, 2);
    text.set_hexpand(true);
    let name = Label::new(Some(title));
    name.add_css_class("settings-row-title");
    name.set_xalign(0.0);
    let detail = Label::new(Some(description));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    detail.set_max_width_chars(42);
    text.append(&name);
    text.append(&detail);

    let row = gtk4::Box::new(Orientation::Horizontal, 12);
    row.add_css_class("settings-row");
    row.append(&text);
    row.append(control);
    row
}

fn shortcut_row(keys: &str, action: &str) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 12);
    let key = Label::new(Some(keys));
    key.add_css_class("shortcut-key");
    key.set_xalign(0.0);
    key.set_width_chars(12);
    let action = Label::new(Some(action));
    action.add_css_class("settings-row-detail");
    action.set_xalign(0.0);
    row.append(&key);
    row.append(&action);
    row
}

fn equity_cache_stats_text(cache: &alpa_client::EquityCache) -> String {
    match cache.stats() {
        Ok((files, bytes)) => format!("{files} files · {}", human_size(bytes)),
        Err(error) => format!("Unavailable: {error}"),
    }
}

fn cache_stats_text(cache: &alpa_client::BarsCache) -> String {
    match cache.stats() {
        Ok((files, bytes)) => format!("{files} files · {}", human_size(bytes)),
        Err(error) => format!("Unavailable: {error}"),
    }
}

fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}

fn app_icon_name() -> &'static str {
    if let Some(display) = gtk4::gdk::Display::default() {
        let theme = gtk4::IconTheme::for_display(&display);
        if theme.has_icon("markets.alphacanvas.AlpaCanvas") {
            return "markets.alphacanvas.AlpaCanvas";
        }
    }
    "view-statistics-symbolic"
}

thread_local! {
    static THEME_PROVIDER: RefCell<Option<gtk4::CssProvider>> = const { RefCell::new(None) };
}

fn install_css(scale: u16) {
    let css = scaled_theme(include_str!("theme.css"), scale);
    THEME_PROVIDER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let provider = gtk4::CssProvider::new();
            if let Some(display) = gtk4::gdk::Display::default() {
                gtk4::style_context_add_provider_for_display(
                    &display,
                    &provider,
                    gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
                );
            }
            *slot = Some(provider);
        }
        if let Some(provider) = slot.as_ref() {
            provider.load_from_data(&css);
        }
    });
}

fn scaled_theme(css: &str, scale: u16) -> String {
    let factor = f64::from(scale.clamp(50, 250)) / 100.0;
    let mut output = format!("window {{ font-size: {scale}%; }}\n");
    for part in css.split_inclusive(';') {
        if let Some(position) = part.find("font-size:") {
            let (prefix, suffix) = part.split_at(position + "font-size:".len());
            let whitespace = suffix.len() - suffix.trim_start().len();
            let value = suffix.trim_start();
            if let Some(px) = value.find("px") {
                if let Ok(size) = value[..px].trim().parse::<f64>() {
                    output.push_str(prefix);
                    output.push_str(&suffix[..whitespace]);
                    output.push_str(&format!("{:.2}px", size * factor));
                    output.push_str(&value[px + 2..]);
                    continue;
                }
            }
        }
        output.push_str(part);
    }
    output
}

fn build_performance_panel() -> PerformanceWidgets {
    let panel = gtk4::Box::new(Orientation::Vertical, 6);
    panel.add_css_class("performance-panel");

    let stats = gtk4::Box::new(Orientation::Horizontal, 22);
    let (period_box, period) = stat("PERIOD RETURN");
    let (drawdown_box, drawdown) = stat("MAX DRAWDOWN");
    let (best_box, best) = stat("BEST DAY");
    let (worst_box, worst) = stat("WORST DAY");
    let (volatility_box, volatility) = stat("DAILY VOL");
    let (win_box, win) = stat("WIN RATE");
    stats.append(&period_box);
    stats.append(&drawdown_box);
    stats.append(&best_box);
    stats.append(&worst_box);
    stats.append(&volatility_box);
    stats.append(&win_box);
    panel.append(&stats);

    let benchmark = Label::new(None);
    benchmark.add_css_class("benchmark-line");
    benchmark.set_xalign(0.0);
    benchmark.set_visible(false);
    panel.append(&benchmark);

    let monthly_section = gtk4::Box::new(Orientation::Vertical, 4);
    let title = Label::new(Some("MONTHLY RETURNS"));
    title.add_css_class("stat-label");
    title.set_xalign(0.0);
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
    scroll.set_min_content_height(46);
    let monthly = gtk4::Box::new(Orientation::Horizontal, 8);
    scroll.set_child(Some(&monthly));
    monthly_section.append(&title);
    monthly_section.append(&scroll);
    monthly_section.set_visible(false);
    panel.append(&monthly_section);
    panel.set_visible(false);

    PerformanceWidgets {
        panel,
        period,
        drawdown,
        best,
        worst,
        volatility,
        win,
        benchmark,
        monthly_section,
        monthly,
    }
}

impl PerformanceWidgets {
    fn populate(&self, state: &AppState) {
        let Some(history) = state.equity.as_ref() else {
            self.panel.set_visible(false);
            return;
        };
        if history.range != state.equity_range {
            self.panel.set_visible(false);
            return;
        }
        let performance = history.performance(state.equity_adjust_cashflows);
        set_colored_percent(&self.period, performance.period_return);
        if let Some(drawdown) = performance.max_drawdown {
            self.drawdown.set_markup(&format!(
                "<span foreground=\"#f87171\">-{:.2}%</span>",
                drawdown.fraction * 100.0
            ));
        } else {
            self.drawdown.set_text("0.00%");
        }
        set_colored_percent(&self.best, performance.best_day.map(|day| day.fraction));
        set_colored_percent(&self.worst, performance.worst_day.map(|day| day.fraction));
        set_plain_percent(&self.volatility, performance.volatility);
        if performance.total_days == 0 {
            self.win.set_text("—");
        } else {
            let rate = performance.positive_days as f64 / performance.total_days as f64 * 100.0;
            let color = if rate >= 50.0 { "#34d399" } else { "#f87171" };
            self.win.set_markup(&format!(
                "<span foreground=\"{color}\">{rate:.0}%</span> <span foreground=\"#8a94a6\">({}/{})</span>",
                performance.positive_days, performance.total_days
            ));
        }
        let points = history.points_for(state.equity_adjust_cashflows);
        let daily = history.timeframe == "1D";
        if let Some(benchmark) = state.benchmark.as_ref() {
            if let Some(spy) = benchmark.period_return(&points, daily) {
                let spy_pct = spy * 100.0;
                let stale = if state.benchmark_error.is_some() {
                    "  <span foreground=\"#8a94a6\">· stale</span>"
                } else {
                    ""
                };
                if let Some(relative) = history
                    .window_return(state.equity_adjust_cashflows)
                    .map(|equity| equity - spy)
                {
                    let relative_pct = relative * 100.0;
                    let color = if relative >= 0.0 {
                        "#34d399"
                    } else {
                        "#f87171"
                    };
                    self.benchmark.set_markup(&format!(
                        "<span foreground=\"#8a94a6\">SPY {spy_pct:+.2}%</span>  <span foreground=\"#8a94a6\">·</span>  <span foreground=\"{color}\">relative {relative_pct:+.2}%</span>{stale}"
                    ));
                } else {
                    self.benchmark.set_markup(&format!(
                        "<span foreground=\"#8a94a6\">SPY {spy_pct:+.2}%</span>{stale}"
                    ));
                }
                self.benchmark.set_visible(true);
            } else {
                self.benchmark.set_visible(false);
            }
        } else if let Some(error) = state.benchmark_error.as_ref() {
            self.benchmark.set_markup(&format!(
                "<span foreground=\"#f87171\">SPY unavailable</span>  <span foreground=\"#8a94a6\">· {}</span>",
                glib::markup_escape_text(error)
            ));
            self.benchmark.set_visible(true);
        } else if state.benchmark_loading {
            self.benchmark
                .set_markup("<span foreground=\"#8a94a6\">SPY loading…</span>");
            self.benchmark.set_visible(true);
        } else {
            self.benchmark.set_visible(false);
        }
        self.populate_monthly(&performance.monthly_returns);
        self.panel
            .set_visible(state.view == ui_state::ChartView::Equity && state.equity_show_stats);
    }

    fn populate_monthly(&self, returns: &[MonthlyReturn]) {
        if returns.len() < 2 {
            self.monthly_section.set_visible(false);
            return;
        }
        while let Some(child) = self.monthly.first_child() {
            self.monthly.remove(&child);
        }
        for monthly in returns {
            let card = gtk4::Box::new(Orientation::Vertical, 1);
            card.add_css_class("month-card");
            let date = NaiveDate::from_ymd_opt(monthly.year, monthly.month, 1)
                .map(|date| date.format("%b %y").to_string())
                .unwrap_or_else(|| format!("{}/{}", monthly.month, monthly.year));
            let name = Label::new(Some(&date));
            name.add_css_class("stat-label");
            name.set_xalign(0.0);
            let value = Label::new(None);
            value.add_css_class("month-value");
            value.set_xalign(0.0);
            let color = if monthly.fraction >= 0.0 {
                "#34d399"
            } else {
                "#f87171"
            };
            value.set_markup(&format!(
                "<span foreground=\"{color}\">{:+.2}%</span>",
                monthly.fraction * 100.0
            ));
            card.append(&name);
            card.append(&value);
            self.monthly.append(&card);
        }
        self.monthly_section.set_visible(true);
    }
}

fn set_colored_percent(label: &Label, value: Option<f64>) {
    if let Some(value) = value {
        let color = if value > 0.0 {
            "#34d399"
        } else if value < 0.0 {
            "#f87171"
        } else {
            "#8a94a6"
        };
        label.set_markup(&format!(
            "<span foreground=\"{color}\">{:+0.2}%</span>",
            value * 100.0
        ));
    } else {
        label.set_text("—");
    }
}

fn set_plain_percent(label: &Label, value: Option<f64>) {
    if let Some(value) = value {
        label.set_text(&format!("{:.2}%", value * 100.0));
    } else {
        label.set_text("—");
    }
}

fn stat(label: &str) -> (gtk4::Box, Label) {
    let container = gtk4::Box::new(Orientation::Vertical, 1);
    container.add_css_class("stat");
    let name = Label::new(Some(label));
    name.add_css_class("stat-label");
    name.set_xalign(0.0);
    let value = Label::new(Some("—"));
    value.add_css_class("stat-value");
    value.set_xalign(0.0);
    value.set_ellipsize(pango::EllipsizeMode::End);
    container.append(&name);
    container.append(&value);
    (container, value)
}

fn reorder_symbols(order: &mut Vec<String>, from: &str, to: &str) -> bool {
    let Some(from_index) = order.iter().position(|value| value == from) else {
        return false;
    };
    let Some(to_index) = order.iter().position(|value| value == to) else {
        return false;
    };
    if from_index == to_index {
        return false;
    }
    let item = order.remove(from_index);
    let insert = if from_index < to_index {
        to_index - 1
    } else {
        to_index
    };
    order.insert(insert, item);
    true
}

fn animate_pane_width(
    paned: &Paned,
    token: &Rc<StdCell<u64>>,
    from_width: i32,
    to_width: i32,
    done: impl FnOnce() + 'static,
) {
    let id = token.get().wrapping_add(1);
    token.set(id);
    let paned = paned.clone();
    let token = token.clone();
    let start = std::time::Instant::now();
    let duration = std::time::Duration::from_millis(170);
    let mut done = Some(done);
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        if token.get() != id {
            return glib::ControlFlow::Break;
        }
        let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        let width = from_width + ((to_width - from_width) as f64 * eased).round() as i32;
        let base = (paned.width() - PANED_HANDLE_WIDTH).max(0);
        paned.set_position((base - width).max(0));
        if progress >= 1.0 {
            if let Some(done) = done.take() {
                done();
            }
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

fn animate_paned_position(
    paned: &Paned,
    token: &Rc<StdCell<u64>>,
    from: i32,
    to: i32,
    done: impl FnOnce() + 'static,
) {
    let id = token.get().wrapping_add(1);
    token.set(id);
    let paned = paned.clone();
    let token = token.clone();
    let start = std::time::Instant::now();
    let duration = std::time::Duration::from_millis(170);
    let mut done = Some(done);
    glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
        if token.get() != id {
            return glib::ControlFlow::Break;
        }
        let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.0);
        let eased = 1.0 - (1.0 - progress).powi(3);
        let position = from + ((to - from) as f64 * eased).round() as i32;
        paned.set_position(position);
        if progress >= 1.0 {
            if let Some(done) = done.take() {
                done();
            }
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

const WATCHLIST_COLORS: [&str; 8] = [
    "#2dd4bf", "#60a5fa", "#f59e0b", "#f472b6", "#a78bfa", "#34d399", "#fb7185", "#38bdf8",
];

fn watchlist_color(id: u64) -> &'static str {
    WATCHLIST_COLORS[(id as usize) % WATCHLIST_COLORS.len()]
}

fn rail_button(icon: &str, tooltip: &str) -> ToggleButton {
    let button = ToggleButton::new();
    button.add_css_class("rail-button");
    let image = Image::from_icon_name(icon);
    image.set_pixel_size(18);
    button.set_child(Some(&image));
    button.set_tooltip_text(Some(tooltip));
    button.set_active(false);
    button
}

fn add_watch_row(
    list: &ListBox,
    list_id: u64,
    symbol: &str,
    on_remove: &RemoveWatch,
    on_move: &MoveWatch,
) -> WatchRow {
    let row = ListBoxRow::new();
    row.set_widget_name(symbol);
    row.add_css_class("watch-row");

    let grid = gtk4::Grid::new();
    grid.set_column_spacing(8);
    grid.set_row_spacing(1);
    grid.set_hexpand(true);
    grid.set_margin_top(6);
    grid.set_margin_bottom(6);
    grid.set_margin_start(10);
    grid.set_margin_end(8);

    let logo = logos::widget(symbol, 22);
    logo.set_valign(gtk4::Align::Center);

    let symbol_label = Label::new(Some(symbol));
    symbol_label.set_xalign(0.0);
    symbol_label.set_valign(gtk4::Align::Center);
    symbol_label.add_css_class("watch-symbol");
    symbol_label.set_ellipsize(pango::EllipsizeMode::End);
    symbol_label.set_max_width_chars(8);

    let price = Label::new(Some("—"));
    price.set_xalign(1.0);
    price.set_hexpand(true);
    price.add_css_class("watch-price");
    price.set_ellipsize(pango::EllipsizeMode::End);
    price.set_max_width_chars(10);

    let change = Label::new(None);
    change.set_xalign(1.0);
    change.add_css_class("watch-change");
    change.set_ellipsize(pango::EllipsizeMode::End);
    change.set_max_width_chars(10);

    grid.attach(&logo, 0, 0, 1, 2);
    grid.attach(&symbol_label, 1, 0, 1, 2);
    grid.attach(&price, 2, 0, 1, 1);
    grid.attach(&change, 2, 1, 1, 1);

    row.set_child(Some(&grid));
    list.append(&row);

    {
        let popover = gtk4::Popover::new();
        popover.set_parent(&row);
        popover.add_css_class("context-menu");
        let content = gtk4::Box::new(Orientation::Vertical, 2);
        content.set_margin_top(6);
        content.set_margin_bottom(6);
        content.set_margin_start(6);
        content.set_margin_end(6);
        let remove = Button::with_label(&format!("Remove {symbol}"));
        remove.add_css_class("flat");
        remove.set_halign(gtk4::Align::Fill);
        let on_remove = on_remove.clone();
        let symbol_owned = symbol.to_string();
        let popover_for_click = popover.clone();
        remove.connect_clicked(move |_| {
            popover_for_click.popdown();
            on_remove(list_id, &symbol_owned);
        });
        content.append(&remove);
        popover.set_child(Some(&content));

        let gesture = gtk4::GestureClick::new();
        gesture.set_button(3);
        let popover_for_menu = popover.clone();
        gesture.connect_pressed(move |gesture, _, x, y| {
            if gesture.current_button() == 3 {
                popover_for_menu
                    .set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                popover_for_menu.popup();
            }
        });
        row.add_controller(gesture);
    }

    {
        let source = gtk4::DragSource::new();
        source.set_actions(gtk4::gdk::DragAction::MOVE);
        let drag_symbol = symbol.to_string();
        source.connect_prepare(move |_, _, _| {
            Some(gtk4::gdk::ContentProvider::for_value(
                &drag_symbol.to_value(),
            ))
        });
        row.add_controller(source);

        let target = gtk4::DropTarget::new(String::static_type(), gtk4::gdk::DragAction::MOVE);
        let target_symbol = symbol.to_string();
        let on_move = on_move.clone();
        let row_for_enter = row.clone();
        target.connect_enter(move |_, _, _| {
            row_for_enter.add_css_class("drop-target");
            gtk4::gdk::DragAction::MOVE
        });
        let row_for_leave = row.clone();
        target.connect_leave(move |_| {
            row_for_leave.remove_css_class("drop-target");
        });
        target.connect_drop(move |_, value, _, _| {
            if let Ok(source) = value.get::<String>() {
                if source != target_symbol {
                    on_move(list_id, &source, &target_symbol);
                    return true;
                }
            }
            false
        });
        row.add_controller(target);
    }

    WatchRow {
        row,
        symbol: symbol.to_string(),
        price,
        change,
        prev_close: StdCell::new(None),
    }
}

const SYMBOL_CATALOG: &[&str] = &[
    "AAPL", "MSFT", "NVDA", "AMZN", "GOOGL", "GOOG", "META", "TSLA", "AMD", "NFLX", "AVGO", "ORCL",
    "CRM", "ADBE", "COST", "JPM", "BAC", "GS", "V", "MA", "XOM", "CVX", "UNH", "LLY", "JNJ", "PFE",
    "KO", "PEP", "WMT", "DIS", "BA", "CAT", "GE", "F", "GM", "PLTR", "COIN", "MSTR", "SOFI",
    "HOOD", "RIVN", "LCID", "UBER", "LYFT", "SHOP", "PYPL", "INTC", "MU", "QCOM", "TSM", "ASML",
    "ARM", "SMCI", "SPY", "QQQ", "DIA", "IWM", "VTI", "VOO", "ARKK", "GLD", "SLV", "TLT", "USO",
    "XLE", "XLF", "XLK", "BTC/USD", "ETH/USD",
];

fn completion_display(symbol: &str, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        symbol.to_string()
    } else {
        format!("{symbol}  ·  {name}")
    }
}

#[derive(Clone)]
struct WatchCtx {
    state: Rc<RefCell<AppState>>,
    watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: WatchRows,
    watch_body: gtk4::Box,
    rail_entries: gtk4::Box,
    options: ResolveOptions,
    status: Label,
    window: ApplicationWindow,
    next_id: Rc<StdCell<u64>>,
    selected: Rc<StdCell<u64>>,
    header_dot: Label,
    header_label: Label,
    add_ticker: Button,
    symbol_label: Label,
    chart: DrawingArea,
    ensure_chart: Rc<dyn Fn()>,
    open_right: Rc<dyn Fn()>,
    close_right: Rc<dyn Fn()>,
    right_open: Rc<StdCell<bool>>,
}

impl WatchCtx {
    fn sync(&self) {
        sync_watchlist(&self.state);
    }

    fn save(&self) {
        persist(&self.options, &self.state);
    }

    fn focus_first(&self) {
        let selected = self.selected.get();
        let id = {
            let state = self.state.borrow();
            state
                .watchlists
                .iter()
                .find(|list| list.id == selected)
                .or_else(|| state.watchlists.first())
                .map(|list| list.id)
        };
        if let Some(id) = id {
            if let Some(ui) = self.watches.borrow().get(&id) {
                ui.list_box.grab_focus();
            }
        }
    }

    fn add_row(&self, list_id: u64, symbol: &str) {
        let Some(list_box) = self
            .watches
            .borrow()
            .get(&list_id)
            .map(|ui| ui.list_box.clone())
        else {
            return;
        };
        let on_remove: RemoveWatch = Rc::new({
            let ctx = self.clone();
            move |id, symbol| ctx.remove(id, symbol)
        });
        let on_move: MoveWatch = Rc::new({
            let ctx = self.clone();
            move |id, from, to| ctx.move_row(id, from, to)
        });
        let entry = add_watch_row(&list_box, list_id, symbol, &on_remove, &on_move);
        self.rows
            .borrow_mut()
            .insert((list_id, symbol.to_string()), entry);
        if let Some(ui) = self.watches.borrow().get(&list_id) {
            ui.empty_label.set_visible(false);
        }
        if let Some(quote) = self.state.borrow().quotes.get(symbol).copied() {
            set_watch_quote(&self.rows, symbol, Some(quote.price), quote.change_pct);
        }
    }

    fn add_section(&self, list: &ui_state::Watchlist) {
        let list_box = ListBox::new();
        list_box.set_selection_mode(gtk4::SelectionMode::Single);
        list_box.set_activate_on_single_click(true);
        list_box.add_css_class("navigation-sidebar");
        list_box.add_css_class("watch-list");

        let empty_label = Label::new(Some("No symbols"));
        empty_label.add_css_class("watch-empty");
        empty_label.set_xalign(0.0);
        empty_label.set_visible(list.symbols.is_empty());

        let section = gtk4::Box::new(Orientation::Vertical, 0);
        section.add_css_class("watch-section");
        section.append(&empty_label);
        section.append(&list_box);
        let selected = self.selected.get();
        section.set_visible(list.id == selected);
        self.watch_body.append(&section);

        let color = watchlist_color(list.id);
        let dot = Label::new(None);
        dot.set_markup(&format!(
            "<span foreground=\"{color}\" size=\"large\">●</span>"
        ));
        let rail_button = ToggleButton::new();
        rail_button.add_css_class("rail-button");
        rail_button.add_css_class("watch-rail-button");
        rail_button.set_child(Some(&dot));
        rail_button.set_tooltip_text(Some(&list.name));
        rail_button.set_active(list.id == selected);
        {
            let ctx = self.clone();
            let id = list.id;
            rail_button.connect_clicked(move |_| ctx.toggle_list(id));
        }
        {
            let popover = gtk4::Popover::new();
            popover.set_parent(&rail_button);
            popover.add_css_class("context-menu");
            let menu_box = gtk4::Box::new(Orientation::Vertical, 2);
            menu_box.set_margin_top(6);
            menu_box.set_margin_bottom(6);
            menu_box.set_margin_start(6);
            menu_box.set_margin_end(6);
            let rename = Button::with_label("Rename…");
            rename.add_css_class("flat");
            rename.set_halign(gtk4::Align::Fill);
            {
                let ctx = self.clone();
                let popover = popover.clone();
                let id = list.id;
                rename.connect_clicked(move |_| {
                    popover.popdown();
                    ctx.rename_dialog(id);
                });
            }
            let delete = Button::with_label("Delete list");
            delete.add_css_class("flat");
            delete.set_halign(gtk4::Align::Fill);
            {
                let ctx = self.clone();
                let popover = popover.clone();
                let id = list.id;
                delete.connect_clicked(move |_| {
                    popover.popdown();
                    ctx.delete_dialog(id);
                });
            }
            menu_box.append(&rename);
            menu_box.append(&delete);
            popover.set_child(Some(&menu_box));
            let ctx = self.clone();
            let id = list.id;
            let popover_for_menu = popover.clone();
            let gesture = gtk4::GestureClick::new();
            gesture.set_button(3);
            gesture.connect_pressed(move |gesture, _, x, y| {
                if gesture.current_button() != 3 {
                    return;
                }
                ctx.select_list(id, false);
                popover_for_menu
                    .set_pointing_to(Some(&gtk4::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
                popover_for_menu.popup();
            });
            rail_button.add_controller(gesture);
        }
        self.rail_entries.append(&rail_button);

        self.watches.borrow_mut().insert(
            list.id,
            WatchListUi {
                list_box: list_box.clone(),
                section,
                empty_label,
                rail_button,
            },
        );

        for symbol in &list.symbols {
            self.add_row(list.id, symbol);
        }

        {
            let ctx = self.clone();
            list_box.connect_row_selected(move |_, row| {
                let Some(row) = row else {
                    return;
                };
                let symbol = row.widget_name().to_string();
                if symbol.is_empty() {
                    return;
                }
                activate_symbol(
                    &symbol,
                    &ctx.state,
                    &ctx.symbol_label,
                    &ctx.chart,
                    &ctx.ensure_chart,
                    &ctx.watches,
                    &ctx.rows,
                    &ctx.options,
                );
            });
        }

        {
            let ctx = self.clone();
            let id = list.id;
            let keys = gtk4::EventControllerKey::new();
            keys.connect_key_pressed(move |_, key, _, _| {
                if key == gtk4::gdk::Key::Delete {
                    if ctx.state.borrow().selected_drawing.is_some() {
                        tracing::debug!("watchlist delete deferred to drawing");
                        return glib::Propagation::Proceed;
                    }
                    let selected = ctx
                        .watches
                        .borrow()
                        .get(&id)
                        .and_then(|ui| ui.list_box.selected_row());
                    if let Some(row) = selected {
                        let symbol = row.widget_name().to_string();
                        if !symbol.is_empty() {
                            ctx.remove(id, &symbol);
                        }
                        return glib::Propagation::Stop;
                    }
                }
                glib::Propagation::Proceed
            });
            list_box.add_controller(keys);
        }
    }

    fn toggle_list(&self, id: u64) {
        if self.selected.get() == id && self.right_open.get() {
            (self.close_right)();
            if let Some(ui) = self.watches.borrow().get(&id) {
                ui.rail_button.set_active(false);
            }
        } else {
            self.select_list(id, true);
        }
    }

    fn select_list(&self, id: u64, open: bool) {
        let found = {
            let state = self.state.borrow();
            state
                .watchlists
                .iter()
                .find(|list| list.id == id)
                .or_else(|| state.watchlists.first())
                .map(|list| (list.id, list.name.clone()))
        };
        let Some((id, name)) = found else {
            return;
        };
        self.selected.set(id);
        let color = watchlist_color(id);
        self.header_dot.set_markup(&format!(
            "<span foreground=\"{color}\" size=\"large\">●</span>"
        ));
        self.header_label.set_text(&format!("Watchlists - {name}"));
        self.add_ticker
            .set_tooltip_text(Some(&format!("Add the current chart symbol to {name}")));
        for (watch_id, ui) in self.watches.borrow().iter() {
            let active = *watch_id == id;
            ui.section.set_visible(active);
            ui.rail_button.set_active(active);
        }
        if open {
            (self.open_right)();
        }
        let commands = self.state.borrow().commands.clone();
        let _ = commands.try_send(Command::RefreshQuotes);
    }

    fn add_current(&self, list_id: u64) {
        let symbol = self.state.borrow().selected.clone();
        if symbol.is_empty() {
            return;
        }
        let (name, already) = {
            let mut state = self.state.borrow_mut();
            let Some(list) = state.watchlists.iter_mut().find(|list| list.id == list_id) else {
                return;
            };
            let already = list.symbols.iter().any(|value| value == &symbol);
            if !already {
                if list.symbols.len() >= ui_state::MAX_SYMBOLS_PER_LIST {
                    self.status.set_text(&format!(
                        "{} already has the maximum {} symbols.",
                        list.name,
                        ui_state::MAX_SYMBOLS_PER_LIST
                    ));
                    return;
                }
                list.symbols.push(symbol.clone());
            }
            (list.name.clone(), already)
        };
        if already {
            self.status
                .set_text(&format!("{symbol} is already in {name}"));
            return;
        }
        self.add_row(list_id, &symbol);
        self.sync();
        self.save();
        self.status.set_text(&format!("Added {symbol} to {name}"));
    }

    fn remove(&self, list_id: u64, symbol: &str) {
        let removed = self
            .rows
            .borrow_mut()
            .remove(&(list_id, symbol.to_string()));
        if let Some(entry) = removed {
            if let Some(ui) = self.watches.borrow().get(&list_id) {
                ui.list_box.remove(&entry.row);
            }
        }
        let (name, empty) = {
            let mut state = self.state.borrow_mut();
            let Some(list) = state.watchlists.iter_mut().find(|list| list.id == list_id) else {
                return;
            };
            list.symbols.retain(|value| value != symbol);
            (list.name.clone(), list.symbols.is_empty())
        };
        if let Some(ui) = self.watches.borrow().get(&list_id) {
            ui.empty_label.set_visible(empty);
        }
        self.sync();
        self.save();
        self.status
            .set_text(&format!("Removed {symbol} from {name}"));
    }

    fn move_row(&self, list_id: u64, from: &str, to: &str) {
        if from == to {
            return;
        }
        let position = {
            let mut state = self.state.borrow_mut();
            let Some(list) = state.watchlists.iter_mut().find(|list| list.id == list_id) else {
                return;
            };
            if !reorder_symbols(&mut list.symbols, from, to) {
                return;
            }
            list.symbols
                .iter()
                .position(|value| value == from)
                .unwrap_or(0)
        };
        let removed = self.rows.borrow_mut().remove(&(list_id, from.to_string()));
        let Some(entry) = removed else {
            return;
        };
        let was_selected = entry.row.is_selected();
        if let Some(ui) = self.watches.borrow().get(&list_id) {
            ui.list_box.remove(&entry.row);
            ui.list_box.insert(&entry.row, position as i32);
            if was_selected {
                ui.list_box.select_row(Some(&entry.row));
            }
        }
        self.rows
            .borrow_mut()
            .insert((list_id, from.to_string()), entry);
        self.sync();
        self.save();
    }

    fn name_taken(&self, name: &str, except: Option<u64>) -> bool {
        self.state
            .borrow()
            .watchlists
            .iter()
            .any(|list| Some(list.id) != except && list.name.eq_ignore_ascii_case(name))
    }

    fn create_list(&self) {
        let existing = self
            .state
            .borrow()
            .watchlists
            .iter()
            .map(|list| list.name.clone())
            .collect::<Vec<_>>();
        if existing.len() >= ui_state::MAX_WATCHLISTS {
            self.status.set_text(&format!(
                "At most {} watchlists are supported.",
                ui_state::MAX_WATCHLISTS
            ));
            return;
        }
        let mut number = existing.len() + 1;
        let mut suggested = format!("List {number}");
        while existing
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&suggested))
        {
            number += 1;
            suggested = format!("List {number}");
        }
        let ctx = self.clone();
        let validate: NameValidator = Rc::new(move |name| {
            let name = name.trim();
            if name.is_empty() {
                return Err("Enter a list name.".to_string());
            }
            if name.chars().count() > 40 {
                return Err("Keep the name to 40 characters.".to_string());
            }
            if ctx.name_taken(name, None) {
                return Err("That name is already in use.".to_string());
            }
            Ok(name.to_string())
        });
        let ctx = self.clone();
        let accept: NameAccept = Rc::new(move |name| {
            if ctx.name_taken(&name, None) {
                return;
            }
            let id = ctx.next_id.get();
            ctx.next_id.set(id + 1);
            let list = ui_state::Watchlist::new(id, name.clone(), Vec::new());
            ctx.state.borrow_mut().watchlists.push(list.clone());
            ctx.add_section(&list);
            ctx.select_list(id, true);
            ctx.save();
            ctx.status.set_text(&format!("Created {name}"));
        });
        prompt_watchlist_name(&self.window, "New watchlist", &suggested, validate, accept);
    }

    fn rename_dialog(&self, id: u64) {
        let Some(current) = self
            .state
            .borrow()
            .watchlists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
        else {
            return;
        };
        let ctx = self.clone();
        let validate: NameValidator = Rc::new(move |name| {
            let name = name.trim();
            if name.is_empty() {
                return Err("Enter a list name.".to_string());
            }
            if name.chars().count() > 40 {
                return Err("Keep the name to 40 characters.".to_string());
            }
            if ctx.name_taken(name, Some(id)) {
                return Err("That name is already in use.".to_string());
            }
            Ok(name.to_string())
        });
        let ctx = self.clone();
        let accept: NameAccept = Rc::new(move |name| {
            if ctx.name_taken(&name, Some(id)) {
                return;
            }
            {
                let mut state = ctx.state.borrow_mut();
                if let Some(list) = state.watchlists.iter_mut().find(|list| list.id == id) {
                    list.name = name.clone();
                }
            }
            if let Some(ui) = ctx.watches.borrow().get(&id) {
                ui.rail_button.set_tooltip_text(Some(&name));
            }
            if ctx.selected.get() == id {
                ctx.select_list(id, false);
            }
            ctx.save();
            ctx.status.set_text(&format!("Renamed watchlist to {name}"));
        });
        prompt_watchlist_name(&self.window, "Rename watchlist", &current, validate, accept);
    }

    fn delete_dialog(&self, id: u64) {
        let Some(name) = self
            .state
            .borrow()
            .watchlists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
        else {
            return;
        };
        let ctx = self.clone();
        confirm_delete_watchlist(&self.window, &name, Rc::new(move || ctx.delete(id)));
    }

    fn delete(&self, id: u64) {
        let name = self
            .state
            .borrow()
            .watchlists
            .iter()
            .find(|list| list.id == id)
            .map(|list| list.name.clone())
            .unwrap_or_default();
        let keys = self
            .rows
            .borrow()
            .keys()
            .filter(|(list_id, _)| *list_id == id)
            .cloned()
            .collect::<Vec<_>>();
        {
            let mut rows = self.rows.borrow_mut();
            for key in keys {
                rows.remove(&key);
            }
        }
        if let Some(ui) = self.watches.borrow_mut().remove(&id) {
            self.watch_body.remove(&ui.section);
            self.rail_entries.remove(&ui.rail_button);
        }
        let mut fresh = None;
        {
            let mut state = self.state.borrow_mut();
            state.watchlists.retain(|list| list.id != id);
            if state.watchlists.is_empty() {
                let fresh_id = self.next_id.get();
                self.next_id.set(fresh_id + 1);
                let list = ui_state::Watchlist::new(fresh_id, "Main", Vec::new());
                state.watchlists.push(list.clone());
                fresh = Some(list);
            }
        }
        if let Some(list) = fresh {
            self.add_section(&list);
        }
        let next = {
            let selected = self.selected.get();
            let state = self.state.borrow();
            state
                .watchlists
                .iter()
                .find(|list| list.id == selected)
                .or_else(|| state.watchlists.first())
                .map(|list| list.id)
        };
        if let Some(next) = next {
            self.select_list(next, false);
        }
        self.sync();
        self.save();
        self.status.set_text(&format!("Deleted watchlist {name}"));
    }
}

fn prompt_watchlist_name(
    parent: &ApplicationWindow,
    title: &str,
    initial: &str,
    validate: NameValidator,
    accept: NameAccept,
) {
    let frame = chrome::dialog(parent, title, 420, 240, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.set_margin_top(18);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);

    let heading = Label::new(Some(title));
    heading.add_css_class("settings-title");
    heading.set_xalign(0.0);
    body.append(&heading);

    let entry = gtk4::Entry::new();
    entry.set_text(initial);
    entry.set_activates_default(true);
    body.append(&entry);

    let error = Label::new(None);
    error.add_css_class("settings-row-detail");
    error.set_xalign(0.0);
    error.set_visible(false);
    body.append(&error);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    let save = Button::with_label("Save");
    save.add_css_class("suggested-action");
    actions.append(&cancel);
    actions.append(&save);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    let submit: Rc<dyn Fn()> = Rc::new({
        let dialog = dialog.clone();
        let entry = entry.clone();
        let error = error.clone();
        let validate = validate.clone();
        let accept = accept.clone();
        move || match validate(entry.text().as_str()) {
            Ok(name) => {
                accept(name);
                dialog.close();
            }
            Err(message) => {
                error.set_text(&message);
                error.set_visible(true);
            }
        }
    });
    {
        let submit = submit.clone();
        save.connect_clicked(move |_| submit());
    }
    {
        let submit = submit.clone();
        entry.connect_activate(move |_| submit());
    }
    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
    let entry = entry.clone();
    glib::idle_add_local_once(move || {
        entry.grab_focus();
        entry.select_region(0, -1);
    });
}

fn confirm_delete_watchlist(parent: &ApplicationWindow, name: &str, on_confirm: Rc<dyn Fn()>) {
    let frame = chrome::dialog(parent, "Delete watchlist", 420, 240, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.set_margin_top(18);
    body.set_margin_bottom(16);
    body.set_margin_start(18);
    body.set_margin_end(18);

    let heading = Label::new(Some("Delete watchlist?"));
    heading.add_css_class("settings-title");
    heading.set_xalign(0.0);
    body.append(&heading);

    let detail = Label::new(Some(&format!(
        "\"{name}\" will be removed. Its symbols stay available in other lists and the chart."
    )));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    detail.set_max_width_chars(48);
    body.append(&detail);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    let delete = Button::with_label("Delete");
    delete.add_css_class("destructive-action");
    actions.append(&cancel);
    actions.append(&delete);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        delete.connect_clicked(move |_| {
            on_confirm();
            dialog.close();
        });
    }
    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}

fn sync_watchlist(state: &Rc<RefCell<AppState>>) {
    let (symbols, commands) = {
        let state = state.borrow();
        (watchlist_union(&state.watchlists), state.commands.clone())
    };
    let _ = commands.try_send(Command::SetWatchlist { symbols });
}

fn watchlist_union(lists: &[ui_state::Watchlist]) -> Vec<String> {
    let mut symbols = Vec::new();
    for list in lists {
        for symbol in &list.symbols {
            if !symbols.contains(symbol) {
                symbols.push(symbol.clone());
            }
        }
    }
    symbols
}

fn select_symbol_rows(
    symbol: &str,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
) {
    let watches = watches.borrow();
    let rows = rows.borrow();
    for (id, ui) in watches.iter() {
        if let Some(entry) = rows.get(&(*id, symbol.to_string())) {
            ui.list_box.select_row(Some(&entry.row));
        } else {
            ui.list_box.unselect_all();
        }
    }
}

fn apply_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    options: &ResolveOptions,
) {
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    ensure_chart();
    let mut st = state.borrow_mut();
    if st.selected == symbol {
        return;
    }
    st.selected = symbol.clone();
    st.offset = 0;
    st.price_range = None;
    st.measure = None;
    st.drawing_draft = None;
    st.selected_drawing = None;
    st.drawing_undo.clear();
    st.drawing_redo.clear();
    st.loading = true;
    let timeframe = st.timeframe;
    let _ = st.commands.try_send(Command::Select {
        symbol: symbol.clone(),
        timeframe,
    });
    drop(st);
    symbol_label.set_text(&symbol);
    symbol_label.set_tooltip_text(Some(&symbol));
    chart.queue_draw();
    persist(options, state);
}

#[allow(clippy::too_many_arguments)]
fn activate_symbol(
    symbol: &str,
    state: &Rc<RefCell<AppState>>,
    symbol_label: &Label,
    chart: &DrawingArea,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
    options: &ResolveOptions,
) {
    apply_symbol(symbol, state, symbol_label, chart, ensure_chart, options);
    let Some(symbol) = ui_state::clean_symbol(symbol) else {
        return;
    };
    select_symbol_rows(&symbol, watches, rows);
}

#[derive(Clone, Debug)]
struct SearchHit {
    symbol: String,
    name: String,
}

fn short_name(name: &str) -> String {
    let name = name.trim();
    if name.chars().count() <= 48 {
        return name.to_string();
    }
    let mut short = name.chars().take(47).collect::<String>();
    short.push('…');
    short
}

impl SearchHit {
    fn display(&self) -> String {
        completion_display(&self.symbol, &short_name(&self.name))
    }

    fn markup(&self) -> String {
        let symbol = glib::markup_escape_text(&self.symbol);
        let name = short_name(&self.name);
        if name.is_empty() {
            format!("<b>{symbol}</b>")
        } else {
            format!(
                "<b>{symbol}</b>  <span foreground=\"#8a94a6\">·  {}</span>",
                glib::markup_escape_text(&name)
            )
        }
    }
}

#[derive(Clone)]
struct SearchActivation {
    state: Rc<RefCell<AppState>>,
    symbol_label: Label,
    chart: DrawingArea,
    ensure_chart: Rc<dyn Fn()>,
    watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: WatchRows,
    options: ResolveOptions,
}

impl SearchActivation {
    fn activate(&self, symbol: &str) {
        activate_symbol(
            symbol,
            &self.state,
            &self.symbol_label,
            &self.chart,
            &self.ensure_chart,
            &self.watches,
            &self.rows,
            &self.options,
        );
    }
}

fn search_hits(
    query: &str,
    assets: &[Asset],
    watchlists: &[ui_state::Watchlist],
) -> Vec<SearchHit> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let needle = query.to_ascii_lowercase();
    let watch_symbols = watchlist_union(watchlists);
    let mut candidates: Vec<(String, String)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |symbol: String, name: String, candidates: &mut Vec<(String, String)>| {
        if seen.insert(symbol.to_ascii_uppercase()) {
            candidates.push((symbol, name));
        }
    };
    for symbol in &watch_symbols {
        let name = assets
            .iter()
            .find(|asset| asset.symbol.eq_ignore_ascii_case(symbol))
            .map(|asset| asset.name.clone())
            .unwrap_or_default();
        push(symbol.clone(), name, &mut candidates);
    }
    if assets.is_empty() {
        for symbol in SYMBOL_CATALOG {
            push((*symbol).to_string(), String::new(), &mut candidates);
        }
    } else {
        for asset in assets.iter().filter(|asset| {
            asset.tradable && matches!(asset.asset_class.as_str(), "us_equity" | "crypto")
        }) {
            push(asset.symbol.clone(), asset.name.clone(), &mut candidates);
        }
    }

    let mut buckets: [Vec<SearchHit>; 5] = std::array::from_fn(|_| Vec::new());
    for (symbol, name) in candidates {
        let symbol_lower = symbol.to_ascii_lowercase();
        let name_lower = name.to_ascii_lowercase();
        let in_watchlist = watch_symbols
            .iter()
            .any(|value| value.eq_ignore_ascii_case(&symbol));
        let bucket =
            if in_watchlist && (symbol_lower.contains(&needle) || name_lower.contains(&needle)) {
                0
            } else if symbol_lower.starts_with(&needle) {
                1
            } else if name_lower.starts_with(&needle) {
                2
            } else if symbol_lower.contains(&needle) {
                3
            } else if name_lower.contains(&needle) {
                4
            } else {
                continue;
            };
        buckets[bucket].push(SearchHit { symbol, name });
    }
    let mut output = Vec::new();
    for mut bucket in buckets {
        bucket.sort_by(|left, right| left.symbol.cmp(&right.symbol));
        output.extend(bucket);
        if output.len() >= 8 {
            break;
        }
    }
    output.truncate(8);
    output
}

#[allow(clippy::too_many_arguments)]
fn refresh_search_results(
    entry: &gtk4::Entry,
    menu: &gtk4::Box,
    overlay: &gtk4::Overlay,
    list: &ListBox,
    hits: &Rc<RefCell<Vec<SearchHit>>>,
    index: &Rc<StdCell<usize>>,
    assets: &[Asset],
    watchlists: &[ui_state::Watchlist],
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let query = entry.text();
    if query.trim().is_empty() {
        menu.set_visible(false);
        hits.borrow_mut().clear();
        index.set(0);
        return;
    }
    let matches = search_hits(&query, assets, watchlists);
    if matches.is_empty() {
        menu.set_visible(false);
        hits.borrow_mut().clear();
        index.set(0);
        return;
    }
    let mut widest = 0;
    for hit in &matches {
        let label = Label::new(None);
        label.set_markup(&hit.markup());
        label.set_xalign(0.0);
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(64);
        label.add_css_class("search-result");
        label.set_margin_top(7);
        label.set_margin_bottom(7);
        label.set_margin_start(12);
        label.set_margin_end(12);
        let row = ListBoxRow::new();
        row.set_widget_name(&hit.symbol);
        row.set_can_focus(false);
        row.set_focus_on_click(false);
        row.add_css_class("search-row");
        row.set_child(Some(&label));
        list.append(&row);
        let layout = entry.create_pango_layout(Some(&hit.display()));
        widest = widest.max(layout.pixel_size().0);
    }
    let width = (widest + 40).clamp(280, 560);
    menu.set_size_request(width, -1);
    list.set_size_request(width, -1);
    if let Some(bounds) = entry.compute_bounds(overlay) {
        let max_x = overlay.width().saturating_sub(width + 8).max(8);
        let x = (bounds.x() as i32).min(max_x);
        let y = ((bounds.y() + bounds.height()) as i32 + 4).max(0);
        menu.set_margin_start(x);
        menu.set_margin_top(y);
    } else {
        menu.set_margin_start(640);
        menu.set_margin_top(4);
    }
    index.set(0);
    if let Some(row) = list.row_at_index(0) {
        list.select_row(Some(&row));
    }
    *hits.borrow_mut() = matches;
    menu.set_visible(true);
}

fn widget_has_ancestor(widget: &gtk4::Widget, ancestor: &gtk4::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(current_widget) = current {
        if &current_widget == ancestor {
            return true;
        }
        current = current_widget.parent();
    }
    false
}

fn step_search_selection(
    list: &ListBox,
    hits: &Rc<RefCell<Vec<SearchHit>>>,
    index: &Rc<StdCell<usize>>,
    delta: isize,
) {
    let count = hits.borrow().len();
    if count == 0 {
        return;
    }
    let current = index.get().min(count - 1);
    let next = if delta > 0 {
        (current + 1) % count
    } else {
        (current + count - 1) % count
    };
    index.set(next);
    if let Some(row) = list.row_at_index(next as i32) {
        list.select_row(Some(&row));
    }
}

fn equity_reporting(extended_hours: bool) -> IntradayReporting {
    if extended_hours {
        IntradayReporting::ExtendedHours
    } else {
        IntradayReporting::MarketHours
    }
}

fn apply_custom_range(
    range: EquityRange,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    range_buttons: &[(PortfolioRange, ToggleButton)],
    custom_label: &Label,
) {
    {
        let mut state = state.borrow_mut();
        state.equity_range = range;
        state.equity = None;
        state.measure = None;
        state.benchmark = None;
        state.benchmark_loading = false;
        state.benchmark_error = None;
        state.equity_error = None;
        let visible = state.view == ui_state::ChartView::Equity;
        state.equity_loading = visible;
        let reporting = equity_reporting(state.equity_extended_hours);
        let benchmark = state.equity_benchmark;
        let _ = state.commands.try_send(Command::SetEquityView {
            visible,
            range,
            reporting,
            benchmark,
        });
    }
    for (_, button) in range_buttons {
        button.set_active(false);
    }
    custom_label.set_text(&range.description());
    custom_label.set_visible(true);
    persist(options, state);
}

fn calendar_for(date: NaiveDate) -> gtk4::Calendar {
    let calendar = gtk4::Calendar::new();
    if let Ok(datetime) = glib::DateTime::from_local(
        date.year(),
        date.month() as i32,
        date.day() as i32,
        0,
        0,
        0.0,
    ) {
        calendar.select_day(&datetime);
    }
    calendar
}

fn calendar_date(calendar: &gtk4::Calendar) -> Option<NaiveDate> {
    let date = calendar.date();
    NaiveDate::from_ymd_opt(date.year(), date.month() as u32, date.day_of_month() as u32)
}

fn open_custom_range(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    range_buttons: &[(PortfolioRange, ToggleButton)],
    custom_label: &Label,
) {
    let today = chrono::Utc::now().date_naive();
    let (start, end) = match state.borrow().equity_range {
        EquityRange::Custom { start, end } => (start, end),
        _ => (today - chrono::Duration::days(30), today),
    };

    let frame = chrome::dialog(parent, "Custom equity range", 680, 420, true, true, false);
    let dialog = frame.window.clone();

    let body = gtk4::Box::new(Orientation::Vertical, 12);
    body.set_margin_top(18);
    body.set_margin_bottom(18);
    body.set_margin_start(18);
    body.set_margin_end(18);

    let title = Label::new(Some("Custom equity range"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let start_calendar = calendar_for(start);
    start_calendar.set_hexpand(true);
    let end_calendar = calendar_for(end);
    end_calendar.set_hexpand(true);

    let calendars = gtk4::Box::new(Orientation::Horizontal, 18);
    for (label, calendar) in [("Start", &start_calendar), ("End", &end_calendar)] {
        let column = gtk4::Box::new(Orientation::Vertical, 6);
        let heading = Label::new(Some(label));
        heading.add_css_class("settings-section");
        heading.set_xalign(0.0);
        column.append(&heading);
        column.append(calendar);
        calendars.append(&column);
    }
    body.append(&calendars);

    let error = Label::new(None);
    error.add_css_class("settings-row-detail");
    error.set_xalign(0.0);
    error.set_visible(false);
    body.append(&error);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    let apply = Button::with_label("Apply");
    apply.add_css_class("suggested-action");
    actions.append(&cancel);
    actions.append(&apply);
    body.append(&actions);
    frame.content.append(&body);

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        let st = state.clone();
        let options = options.clone();
        let buttons = range_buttons.to_vec();
        let label = custom_label.clone();
        let start_calendar = start_calendar.clone();
        let end_calendar = end_calendar.clone();
        let error = error.clone();
        apply.connect_clicked(move |_| {
            let Some(start) = calendar_date(&start_calendar) else {
                error.set_text("Choose a valid start date.");
                error.set_visible(true);
                return;
            };
            let Some(end) = calendar_date(&end_calendar) else {
                error.set_text("Choose a valid end date.");
                error.set_visible(true);
                return;
            };
            if start > end {
                error.set_text("Start date must be on or before end date.");
                error.set_visible(true);
                return;
            }
            if end > today {
                error.set_text("End date cannot be in the future.");
                error.set_visible(true);
                return;
            }
            let range = EquityRange::Custom { start, end };
            apply_custom_range(range, &st, &options, &buttons, &label);
            dialog.close();
        });
    }
    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}

fn spin_refresh(stack: &gtk4::Stack, spinner: &gtk4::Spinner) {
    stack.set_visible_child_name("spin");
    spinner.start();
    let stack = stack.clone();
    let spinner = spinner.clone();
    glib::timeout_add_local_once(std::time::Duration::from_millis(900), move || {
        spinner.stop();
        stack.set_visible_child_name("icon");
    });
}

fn persist(options: &ResolveOptions, state: &Rc<RefCell<AppState>>) {
    let state = state.borrow();
    if let Err(error) = ui_state::save(
        options,
        &state.watchlists,
        &state.selected,
        state.timeframe,
        state.feed,
        state.refresh_secs,
        state.account_refresh_secs,
        state.quote_refresh_secs,
        state.auto_scale,
        state.view,
        state.equity_range,
        state.equity_adjust_cashflows,
        state.equity_extended_hours,
        state.text_scale,
        ui_state::EquityViewPrefs {
            show_stats: state.equity_show_stats,
            percent: state.equity_percent_view,
            benchmark: state.equity_benchmark,
        },
    ) {
        tracing::warn!(%error, "saving desktop state failed");
    }
}

fn save_drawings_now(options: &ResolveOptions, state: &AppState) {
    if let Err(error) = drawings::save(options, &state.drawings) {
        tracing::warn!(%error, "saving drawings failed");
    }
}

fn undo_drawing(state: &mut AppState) -> bool {
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let changed = drawings::undo(
        &mut state.drawings,
        &symbol,
        timeframe,
        &mut state.drawing_undo,
        &mut state.drawing_redo,
    );
    if changed {
        state.selected_drawing = None;
        state.drawing_draft = None;
    }
    changed
}

fn redo_drawing(state: &mut AppState) -> bool {
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let changed = drawings::redo(
        &mut state.drawings,
        &symbol,
        timeframe,
        &mut state.drawing_undo,
        &mut state.drawing_redo,
    );
    if changed {
        state.selected_drawing = None;
        state.drawing_draft = None;
    }
    changed
}

fn delete_selected_drawing(state: &mut AppState) -> bool {
    tracing::debug!(selected = state.selected_drawing, "delete selected drawing");
    let Some(index) = state.selected_drawing else {
        return false;
    };
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let before = state.drawings.get(&symbol, timeframe).to_vec();
    if index >= before.len() {
        state.selected_drawing = None;
        return false;
    }
    let mut next = before.clone();
    next.remove(index);
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    state.drawings.set(&symbol, timeframe, next);
    state.selected_drawing = None;
    true
}

fn style_selected_drawing(
    state: &mut AppState,
    color: Option<u8>,
    dashed: Option<bool>,
    width: Option<u8>,
) -> bool {
    let Some(index) = state.selected_drawing else {
        return false;
    };
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let before = state.drawings.get(&symbol, timeframe).to_vec();
    let mut next = before.clone();
    let Some(drawing) = next.get_mut(index) else {
        return false;
    };
    drawing.apply_style(color, dashed, width);
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    state.drawings.set(&symbol, timeframe, next);
    true
}

fn clear_drawings(state: &mut AppState) -> bool {
    let symbol = state.selected.clone();
    let timeframe = state.timeframe;
    let before = state.drawings.get(&symbol, timeframe).to_vec();
    if before.is_empty() {
        return false;
    }
    drawings::remember(&mut state.drawing_undo, &mut state.drawing_redo, before);
    state.drawings.set(&symbol, timeframe, Vec::new());
    state.selected_drawing = None;
    state.drawing_draft = None;
    true
}

fn apply_watch_quote(
    state: &Rc<RefCell<AppState>>,
    symbol: &str,
    price: Option<Decimal>,
    change: Option<Decimal>,
) {
    if let Some(price) = price {
        let prev_close = change.and_then(|change| {
            let denominator = Decimal::ONE + change / Decimal::from(100);
            (!denominator.is_zero()).then(|| price / denominator)
        });
        let mut state = state.borrow_mut();
        state.quotes.insert(
            symbol.to_string(),
            QuoteState {
                price,
                change_pct: change,
                prev_close,
            },
        );
        state.dirty_quotes.insert(symbol.to_string());
    }
}

fn apply_watch_price(state: &Rc<RefCell<AppState>>, symbol: &str, price: Decimal) {
    let mut state = state.borrow_mut();
    let entry = state
        .quotes
        .entry(symbol.to_string())
        .or_insert(QuoteState {
            price,
            change_pct: None,
            prev_close: None,
        });
    entry.price = price;
    entry.change_pct = entry
        .prev_close
        .filter(|previous| !previous.is_zero())
        .map(|previous| (price - previous) / previous * Decimal::from(100));
    state.dirty_quotes.insert(symbol.to_string());
}

fn flush_watch_quotes(state: &Rc<RefCell<AppState>>, rows: &WatchRows) {
    let dirty = {
        let mut state = state.borrow_mut();
        if state.dirty_quotes.is_empty() {
            return;
        }
        state.dirty_quotes.drain().collect::<Vec<_>>()
    };
    let quotes = {
        let state = state.borrow();
        dirty
            .into_iter()
            .filter_map(|symbol| {
                state
                    .quotes
                    .get(&symbol)
                    .copied()
                    .map(|quote| (symbol, quote))
            })
            .collect::<Vec<_>>()
    };
    for (symbol, quote) in quotes {
        set_watch_quote(rows, &symbol, Some(quote.price), quote.change_pct);
    }
}

fn set_watch_quote(
    rows: &WatchRows,
    symbol: &str,
    price: Option<Decimal>,
    change: Option<Decimal>,
) {
    tracing::debug!(%symbol, ?price, ?change, "watch quote");
    let rows = rows.borrow();
    for entry in rows.values().filter(|entry| entry.symbol == symbol) {
        if let (Some(price), Some(change)) = (price, change) {
            let denominator = Decimal::ONE + change / Decimal::from(100);
            if !denominator.is_zero() {
                entry.prev_close.set(Some(price / denominator));
            }
        }
        entry.price.set_text(
            &price
                .map(|value| format!("{value:.2}"))
                .unwrap_or_else(|| "—".to_string()),
        );
        set_watch_change(entry, change);
    }
}

fn set_watch_change(entry: &WatchRow, change: Option<Decimal>) {
    if let Some(change) = change {
        let color = if change >= Decimal::ZERO {
            "#34d399"
        } else {
            "#f87171"
        };
        entry.change.set_markup(&format!(
            "<span foreground=\"{color}\">{change:+.2}%</span>"
        ));
    } else {
        entry.change.set_text("");
    }
}

fn handle_update(ui: &Ui, state: &Rc<RefCell<AppState>>, update: Update) {
    let state_rc = state.clone();
    match update {
        Update::Session {
            mode,
            source,
            live,
            warnings,
        } => {
            ui.stack.set_visible_child_name("main");
            if warnings.is_empty() {
                ui.warning.set_visible(false);
            } else {
                ui.warning.set_tooltip_text(Some(&warnings.join("\n")));
                ui.warning.set_visible(true);
            }
            if live {
                ui.badge
                    .set_markup("<span foreground=\"#f87171\" weight=\"bold\">LIVE</span>");
            } else {
                ui.badge
                    .set_markup("<span foreground=\"#34d399\" weight=\"bold\">PAPER</span>");
            }
            ui.subtitle.set_text(&format!("{mode} · {source}"));
            let (view, range, reporting, benchmark) = {
                let mut state = state.borrow_mut();
                state.equity = None;
                state.measure = None;
                state.benchmark = None;
                state.benchmark_loading = false;
                state.benchmark_error = None;
                state.equity_error = None;
                state.equity_loading = state.view == ui_state::ChartView::Equity;
                (
                    state.view,
                    state.equity_range,
                    equity_reporting(state.equity_extended_hours),
                    state.equity_benchmark,
                )
            };
            sync_watchlist(state);
            let commands = state.borrow().commands.clone();
            if view == ui_state::ChartView::Equity {
                let _ = commands.try_send(Command::SetEquityView {
                    visible: true,
                    range,
                    reporting,
                    benchmark,
                });
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Settings { feed } => {
            let mut state = state.borrow_mut();
            state.feed = feed;
            state.measure = None;
            state.bars.clear();
            drop(state);
            ui.chart.queue_draw();
        }
        Update::EquityLoading { range } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range {
                return;
            }
            state.equity_loading = true;
            state.equity_error = None;
            let equity_view = state.view == ui_state::ChartView::Equity;
            let status = format!("Loading equity {}…", range.description());
            if equity_view {
                state.status = status.clone();
            }
            drop(state);
            if equity_view {
                ui.status.set_text(&status);
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Equity {
            range,
            history,
            cached,
        } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range
                || history.reporting != equity_reporting(state.equity_extended_hours)
            {
                return;
            }
            let count = history.points.len();
            let adjust = state.equity_adjust_cashflows;
            let extended_hours = history.reporting == IntradayReporting::ExtendedHours;
            let summary = history.summary(adjust);
            let updated = summary.latest_time;
            let high = summary
                .high
                .map(|value| alpa_chart::money(alpa_chart::to_f64(value)));
            let low = summary
                .low
                .map(|value| alpa_chart::money(alpa_chart::to_f64(value)));
            state.equity = Some(history);
            state.equity_loading = false;
            state.equity_error = None;
            let equity_view = state.view == ui_state::ChartView::Equity;
            let status = match updated {
                Some(time) => {
                    let suffix = if cached { " · cached" } else { "" };
                    let adjusted = if adjust { " · cashflow adjusted" } else { "" };
                    let hours = if extended_hours { " · ext hours" } else { "" };
                    let range = match (high, low) {
                        (Some(high), Some(low)) => format!(" · H {high} · L {low}"),
                        _ => String::new(),
                    };
                    format!(
                        "{count} points{suffix}{adjusted}{hours}{range} · updated {} ET",
                        alpa_chart::et_hms(time)
                    )
                }
                None => format!("{count} points · no history"),
            };
            if equity_view {
                state.status = status.clone();
            }
            drop(state);
            if equity_view {
                ui.status.set_text(&status);
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::EquityError { range, message } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range {
                return;
            }
            state.equity_loading = false;
            state.benchmark_loading = false;
            state.equity_error = Some(message.clone());
            let equity_view = state.view == ui_state::ChartView::Equity;
            if equity_view {
                state.status = message.clone();
            }
            drop(state);
            if equity_view {
                ui.status.set_text(&message);
            }
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::BenchmarkLoading { range } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range || !state.equity_benchmark {
                return;
            }
            state.benchmark_loading = true;
            state.benchmark_error = None;
            drop(state);
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Benchmark { range, series } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range || !state.equity_benchmark {
                return;
            }
            state.benchmark = Some(series);
            state.benchmark_loading = false;
            state.benchmark_error = None;
            drop(state);
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::BenchmarkError { range, message } => {
            let mut state = state.borrow_mut();
            if state.equity_range != range || !state.equity_benchmark {
                return;
            }
            state.benchmark_loading = false;
            state.benchmark_error = Some(message);
            drop(state);
            ui.equity_chart.queue_draw();
            ui.performance.populate(&state_rc.borrow());
        }
        Update::Assets(assets) => {
            let count = assets.len();
            state.borrow_mut().assets = assets;
            (ui.refresh_search)();
            tracing::debug!(count, "asset list updated");
        }
        Update::Loading { symbol, timeframe } => {
            let (view, connection, refresh_secs, account_secs, market) = {
                let state = state.borrow();
                (
                    state.view,
                    connection_status(&state),
                    state.refresh_secs,
                    state.account_refresh_secs,
                    Market::from_symbol(&state.selected),
                )
            };
            ui.chart_stack.set_visible_child_name(chart_page(view));
            set_connection(
                &ui.connection,
                &connection,
                refresh_secs,
                account_secs,
                market,
            );
            state.borrow_mut().loading = true;
            ui.symbol_label.set_text(&symbol);
            ui.symbol_label.set_tooltip_text(Some(&symbol));
            ui.status
                .set_text(&format!("Loading {symbol} {}…", timeframe.as_api()));
            ui.chart.queue_draw();
        }
        Update::Bars {
            symbol,
            timeframe,
            bars,
            at,
            cached,
        } => {
            let count = bars.len();
            let quote = bars.last().map(|last| {
                let change = if bars.len() >= 2 {
                    let previous = bars[bars.len() - 2].close;
                    if previous.is_zero() {
                        None
                    } else {
                        Some((last.close - previous) / previous * Decimal::from(100))
                    }
                } else {
                    None
                };
                (Some(last.close), change)
            });
            let (current, chart_view, status_text) = {
                let mut state = state.borrow_mut();
                let current = state.selected == symbol && state.timeframe == timeframe;
                let chart_view = state.view == ui_state::ChartView::Chart;
                let key = (symbol.clone(), timeframe);
                // Keep a live tail that is newer than the REST snapshot; otherwise
                // the 20s reconciliation would erase the forming candle.
                let live_tail = state
                    .bars
                    .get(&key)
                    .and_then(|series| series.last().cloned());
                state.bars.insert(key.clone(), bars);
                if let Some(tail) = live_tail {
                    if let Some(series) = state.bars.get_mut(&key) {
                        merge_live_tail(series, tail);
                    }
                }
                if current {
                    state.loading = false;
                    if chart_view {
                        state.status = if cached {
                            format!(
                                "{count} bars · cached · updated {} ET",
                                alpa_chart::et_hms(at)
                            )
                        } else {
                            format!("{count} bars · updated {} ET", alpa_chart::et_hms(at))
                        };
                    }
                }
                (current, chart_view, state.status.clone())
            };
            if current {
                if chart_view {
                    ui.status.set_text(&status_text);
                }
                let view = state.borrow().view;
                ui.chart_stack.set_visible_child_name(chart_page(view));
                ui.chart.queue_draw();
            }
            if let Some((price, change)) = quote {
                apply_watch_quote(state, &symbol, price, change);
                if let Some(price) = price {
                    alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
                }
            }
        }
        Update::WatchQuote {
            symbol,
            price,
            change_pct,
        } => {
            apply_watch_quote(state, &symbol, price, change_pct);
            if let Some(price) = price {
                alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
            }
        }
        Update::WatchPrice { symbol, price } => {
            apply_watch_price(state, &symbol, price);
            alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
        }
        Update::Snapshot(snapshot) => {
            {
                let mut state = state.borrow_mut();
                state.positions = snapshot.positions.clone();
                state.orders = snapshot.orders.clone();
            }
            update_snapshot(ui, &snapshot);
            let selected = state.borrow().selected.clone();
            select_table_row(&ui.positions_list, &selected);
            ui.chart.queue_draw();
        }
        Update::Trade {
            symbol,
            price,
            time,
        } => {
            let mut state = state.borrow_mut();
            if state.selected != symbol {
                return;
            }
            let timeframe = state.timeframe;
            tracing::trace!(%symbol, %price, ?time, ?timeframe, "live trade");
            if let Some(bars) = state.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::merge_trade(bars, time, price, timeframe);
                tracing::trace!(len = bars.len(), last = ?bars.last().map(|bar| (bar.time, bar.open, bar.close)), "after trade merge");
            }
            if timeframe != Timeframe::Min1 {
                if let Some(bars) = state.bars.get_mut(&(symbol.clone(), Timeframe::Min1)) {
                    alpa_chart::merge_trade(bars, time, price, Timeframe::Min1);
                }
            }
            drop(state);
            alerts_ui::check(ui, &state_rc, &symbol, alpa_chart::to_f64(price));
            ui.chart.queue_draw();
        }
        Update::LiveBar { symbol, bar } => {
            let mut state = state.borrow_mut();
            if state.selected != symbol {
                return;
            }
            let timeframe = state.timeframe;
            tracing::trace!(%symbol, bar_time = ?bar.time, close = %bar.close, ?timeframe, "live bar");
            if let Some(bars) = state.bars.get_mut(&(symbol.clone(), timeframe)) {
                alpa_chart::merge_live_bar(bars, bar.clone(), timeframe);
                tracing::trace!(len = bars.len(), last = ?bars.last().map(|bar| (bar.time, bar.open, bar.close)), "after bar merge");
            }
            if timeframe != Timeframe::Min1 {
                if let Some(bars) = state.bars.get_mut(&(symbol.clone(), Timeframe::Min1)) {
                    alpa_chart::merge_live_bar(bars, bar.clone(), Timeframe::Min1);
                }
            }
            drop(state);
            ui.chart.queue_draw();
        }
        Update::SymbolNotFound { symbol, message } => {
            let current = {
                let mut state = state.borrow_mut();
                if state.selected != symbol {
                    return;
                }
                state.loading = false;
                state.status = message.clone();
                true
            };
            if current {
                ui.status.set_markup(&format!(
                    "<span foreground=\"#f87171\">{}</span>",
                    glib::markup_escape_text(&message)
                ));
                ui.not_found.set_markup(&format!(
                    "<span size=\"x-large\" weight=\"bold\">Ticker not found</span>\n\n{}",
                    glib::markup_escape_text(&message)
                ));
                ui.chart_stack.set_visible_child_name("not-found");
            }
        }
        Update::StreamStatus {
            market,
            state: status,
        } => {
            tracing::debug!(?market, ?status, "stream status");
            let (selected_status, refresh_secs, account_secs, selected_market) = {
                let mut state = state.borrow_mut();
                match market {
                    Market::Equity => state.equity_stream = status,
                    Market::Crypto => state.crypto_stream = status,
                }
                (
                    connection_status(&state),
                    state.refresh_secs,
                    state.account_refresh_secs,
                    Market::from_symbol(&state.selected),
                )
            };
            set_connection(
                &ui.connection,
                &selected_status,
                refresh_secs,
                account_secs,
                selected_market,
            );
        }
        Update::Error(message) => {
            ui.status.set_markup(&format!(
                "<span foreground=\"#f87171\">{}</span>",
                glib::markup_escape_text(&message)
            ));
        }
        Update::AuthError { message, hint } => {
            state.borrow_mut().loading = false;
            ui.error_body
                .set_text(&format!("{message}\n\n{}", hint.unwrap_or_default()));
            ui.stack.set_visible_child_name("error");
        }
    }
}

fn connection_status(state: &AppState) -> StreamState {
    if Market::from_symbol(&state.selected).is_crypto() {
        state.crypto_stream.clone()
    } else {
        state.equity_stream.clone()
    }
}

fn merge_live_tail(series: &mut Vec<Bar>, tail: Bar) {
    match series.last_mut() {
        Some(last) if last.time == tail.time => {
            last.high = last.high.max(tail.high);
            last.low = last.low.min(tail.low);
            last.close = tail.close;
        }
        Some(last) if last.time < tail.time => series.push(tail),
        _ => {}
    }
}

fn chart_page(view: ui_state::ChartView) -> &'static str {
    match view {
        ui_state::ChartView::Chart => "price",
        ui_state::ChartView::Equity => "equity",
    }
}

fn update_snapshot(ui: &Ui, snapshot: &Snapshot) {
    ui.positions.set_text(&snapshot.positions.len().to_string());
    if let Some(account) = &snapshot.account {
        ui.equity.set_text(&money(account.equity));
        ui.buying_power.set_text(&money(account.buying_power));
        let pl = account.day_pl();
        let color = if pl.unwrap_or_default() >= Decimal::ZERO {
            "#34d399"
        } else {
            "#f87171"
        };
        ui.day_pl.set_markup(&format!(
            "<span foreground=\"{color}\">{}</span>",
            signed(pl)
        ));
    }
    if let Some(clock) = snapshot.clock {
        ui.market
            .set_text(if clock.is_open { "Open" } else { "Closed" });
    }

    fill_positions(&ui.positions_list, &snapshot.positions);
    ui.positions_tab
        .set_tooltip_text(Some(&format!("Positions ({})", snapshot.positions.len())));
    fill_orders(&ui.orders_list, &snapshot.orders);
    ui.orders_tab
        .set_tooltip_text(Some(&format!("Orders ({})", snapshot.orders.len())));
    let (title, count) = match ui.table_tab.get() {
        TableTab::Positions => ("POSITIONS", snapshot.positions.len()),
        TableTab::Orders => ("ORDERS", snapshot.orders.len()),
    };
    ui.table_title.set_text(&format!("{title} ({count})"));
}

fn money(value: Option<Decimal>) -> String {
    value
        .map(|value| format!("{value:.2}"))
        .unwrap_or_else(|| "—".to_string())
}

fn signed(value: Option<Decimal>) -> String {
    value
        .map(|value| format!("{value:+.2}"))
        .unwrap_or_else(|| "—".to_string())
}

#[derive(Clone)]
struct Cell {
    text: String,
    width: i32,
    right: bool,
    color: Option<&'static str>,
    logo: Option<String>,
}

impl Cell {
    fn new(text: impl Into<String>, width: i32, right: bool) -> Self {
        Self {
            text: text.into(),
            width,
            right,
            color: None,
            logo: None,
        }
    }

    fn symbol(text: impl Into<String>, width: i32) -> Self {
        let text = text.into();
        Self {
            text: text.clone(),
            width,
            right: false,
            color: None,
            logo: Some(text),
        }
    }

    fn colored(text: impl Into<String>, width: i32, right: bool, color: &'static str) -> Self {
        Self {
            text: text.into(),
            width,
            right,
            color: Some(color),
            logo: None,
        }
    }
}

fn position_columns_compact() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 78, false),
        Cell::new("SIDE", 34, false),
        Cell::new("QTY", 48, true),
        Cell::new("LAST", 62, true),
        Cell::new("P&L%", 56, true),
    ]
}

fn position_columns_full() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 90, false),
        Cell::new("SIDE", 44, false),
        Cell::new("QTY", 56, true),
        Cell::new("AVG", 70, true),
        Cell::new("LAST", 70, true),
        Cell::new("MKT VAL", 90, true),
        Cell::new("UNREAL", 84, true),
        Cell::new("P&L%", 64, true),
    ]
}

fn order_columns_compact() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 78, false),
        Cell::new("SIDE", 34, false),
        Cell::new("TYPE", 48, false),
        Cell::new("QTY", 44, true),
        Cell::new("STATUS", 72, false),
    ]
}

fn order_columns_full() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 90, false),
        Cell::new("SIDE", 44, false),
        Cell::new("TYPE", 64, false),
        Cell::new("QTY", 56, true),
        Cell::new("FILLED", 56, true),
        Cell::new("LIMIT", 70, true),
        Cell::new("STATUS", 96, false),
        Cell::new("SUBMITTED", 120, false),
    ]
}

fn table_page(columns: &[Cell]) -> (gtk4::Box, ListBox, gtk4::Box) {
    let header = table_grid(columns, true);
    header.add_css_class("table-header");
    let separator = gtk4::Separator::new(Orientation::Horizontal);
    let list = ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.set_activate_on_single_click(true);

    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_child(Some(&list));
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);

    list.add_css_class("data-table");
    let container = gtk4::Box::new(Orientation::Vertical, 0);
    container.add_css_class("table-page");
    container.append(&header);
    container.append(&separator);
    container.append(&scroll);

    let horizontal = gtk4::ScrolledWindow::new();
    horizontal.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
    horizontal.set_child(Some(&container));
    horizontal.set_vexpand(true);

    let page = gtk4::Box::new(Orientation::Vertical, 0);
    page.add_css_class("table-page-scroll");
    page.set_vexpand(true);
    page.append(&horizontal);
    (page, list, container)
}

fn table_grid(cells: &[Cell], header: bool) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.set_column_spacing(10);
    grid.set_hexpand(true);
    grid.set_margin_start(12);
    grid.set_margin_end(12);
    grid.set_margin_top(if header { 6 } else { 2 });
    grid.set_margin_bottom(if header { 4 } else { 2 });

    let last = cells.len().saturating_sub(1);
    for (index, cell) in cells.iter().enumerate() {
        let label = Label::new(None);
        if header {
            label.set_text(&cell.text);
            label.add_css_class("table-heading");
        } else if let Some(color) = cell.color {
            label.set_markup(&format!(
                "<span foreground=\"{color}\">{}</span>",
                glib::markup_escape_text(&cell.text)
            ));
        } else {
            label.set_text(&cell.text);
        }
        label.set_xalign(if cell.right { 1.0 } else { 0.0 });
        label.set_ellipsize(pango::EllipsizeMode::End);
        if !header {
            label.add_css_class("monospace");
        }

        if let Some(symbol) = &cell.logo {
            let content = gtk4::Box::new(Orientation::Horizontal, 6);
            content.set_size_request(cell.width, -1);
            content.append(&logos::widget(symbol, 18));
            label.set_size_request((cell.width - 24).max(1), -1);
            content.append(&label);
            if index == last {
                content.set_hexpand(true);
            }
            grid.attach(&content, index as i32, 0, 1, 1);
        } else {
            if header && index == 0 {
                label.set_margin_start(24);
                label.set_size_request((cell.width - 24).max(1), -1);
            } else {
                label.set_size_request(cell.width, -1);
            }
            if index == last {
                label.set_hexpand(true);
            }
            grid.attach(&label, index as i32, 0, 1, 1);
        }
    }
    grid
}

fn clear_list(list: &ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn select_table_row(list: &ListBox, symbol: &str) {
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.widget_name() == symbol {
            list.select_row(Some(&row));
            return;
        }
        index += 1;
    }
}

fn add_empty_row(list: &ListBox, text: &str) {
    let row = ListBoxRow::new();
    row.set_selectable(false);
    row.set_activatable(false);
    let label = Label::new(Some(text));
    label.add_css_class("empty-row");
    label.set_xalign(0.0);
    label.set_margin_top(12);
    label.set_margin_bottom(12);
    label.set_margin_start(12);
    row.set_child(Some(&label));
    list.append(&row);
}

fn refresh_position_prices(state: &Rc<RefCell<AppState>>) -> bool {
    let mut state = state.borrow_mut();
    let quotes = state.quotes.clone();
    let mut changed = false;
    for position in &mut state.positions {
        let Some(quote) = quotes.get(position.symbol.as_str()).copied() else {
            continue;
        };
        if position.current_price == Some(quote.price) {
            continue;
        }
        position.current_price = Some(quote.price);
        let qty = position.qty;
        position.market_value = Some(quote.price * qty);
        if let Some(average) = position.avg_entry_price.filter(|value| !value.is_zero()) {
            position.unrealized_pl = Some((quote.price - average) * qty);
            let direction = if qty.is_sign_negative() {
                Decimal::NEGATIVE_ONE
            } else {
                Decimal::ONE
            };
            position.unrealized_plpc = Some((quote.price / average - Decimal::ONE) * direction);
        }
        if let Some(previous) = quote.prev_close.filter(|value| !value.is_zero()) {
            position.change_today = Some((quote.price - previous) / previous);
        }
        changed = true;
    }
    changed
}

fn update_positions_list(list: &ListBox, positions: &[Position]) {
    let by_symbol = positions
        .iter()
        .map(|position| (position.symbol.as_str(), position))
        .collect::<HashMap<_, _>>();
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if let Some(position) = by_symbol.get(row.widget_name().as_str()) {
            update_position_row(&row, position, false);
        }
        index += 1;
    }
}

fn update_position_row(row: &ListBoxRow, position: &Position, full: bool) {
    let Some(grid) = row
        .child()
        .and_then(|child| child.downcast::<gtk4::Grid>().ok())
    else {
        return;
    };
    let mut labels = Vec::new();
    let mut child = grid.first_child();
    while let Some(widget) = child {
        if let Some(label) = find_label(&widget) {
            labels.push(label);
        }
        child = widget.next_sibling();
    }
    let pl = position.unrealized_pl.unwrap_or_default();
    let color = if pl >= Decimal::ZERO {
        "#34d399"
    } else {
        "#f87171"
    };
    let plpc = position.unrealized_plpc.unwrap_or_default() * Decimal::from(100);
    if full {
        if let Some(label) = labels.get(4) {
            label.set_text(&money(position.current_price));
        }
        if let Some(label) = labels.get(5) {
            label.set_text(&money(position.market_value));
        }
        if let Some(label) = labels.get(6) {
            label.set_markup(&format!(
                "<span foreground=\"{color}\">{}</span>",
                glib::markup_escape_text(&signed(Some(pl)))
            ));
        }
        if let Some(label) = labels.get(7) {
            label.set_markup(&format!("<span foreground=\"{color}\">{plpc:+.2}%</span>"));
        }
    } else {
        if let Some(label) = labels.get(3) {
            label.set_text(&money(position.current_price));
        }
        if let Some(label) = labels.get(4) {
            label.set_markup(&format!("<span foreground=\"{color}\">{plpc:+.2}%</span>"));
        }
    }
}

fn find_label(widget: &gtk4::Widget) -> Option<Label> {
    if let Some(label) = widget.clone().downcast_ref::<Label>() {
        return Some(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(label) = find_label(&widget) {
            return Some(label);
        }
        child = widget.next_sibling();
    }
    None
}

fn fill_positions(list: &ListBox, positions: &[Position]) {
    fill_positions_mode(list, positions, false);
}

fn fill_positions_full(list: &ListBox, positions: &[Position]) {
    fill_positions_mode(list, positions, true);
}

fn fill_positions_mode(list: &ListBox, positions: &[Position], full: bool) {
    clear_list(list);
    if positions.is_empty() {
        add_empty_row(list, "No open positions");
        return;
    }

    let mut sorted: Vec<&Position> = positions.iter().collect();
    sorted.sort_by(|a, b| {
        b.market_value
            .unwrap_or_default()
            .abs()
            .cmp(&a.market_value.unwrap_or_default().abs())
    });

    for (index, position) in sorted.into_iter().enumerate() {
        let pl = position.unrealized_pl.unwrap_or_default();
        let color = if pl >= Decimal::ZERO {
            "#34d399"
        } else {
            "#f87171"
        };
        let plpc = position.unrealized_plpc.unwrap_or_default() * Decimal::from(100);
        let side = position.side.clone().unwrap_or_else(|| "long".to_string());

        let cells = if full {
            vec![
                Cell::symbol(position.symbol.as_str(), 90),
                Cell::new(side, 44, false),
                Cell::new(format_qty(position.qty), 56, true),
                Cell::new(money(position.avg_entry_price), 70, true),
                Cell::new(money(position.current_price), 70, true),
                Cell::new(money(position.market_value), 90, true),
                Cell::colored(signed(Some(pl)), 84, true, color),
                Cell::colored(format!("{plpc:+.2}%"), 64, true, color),
            ]
        } else {
            vec![
                Cell::symbol(position.symbol.as_str(), 78),
                Cell::new(side, 34, false),
                Cell::new(format_qty(position.qty), 48, true),
                Cell::new(money(position.current_price), 62, true),
                Cell::colored(format!("{plpc:+.2}%"), 56, true, color),
            ]
        };

        let row = ListBoxRow::new();
        row.set_widget_name(position.symbol.as_str());
        row.add_css_class("data-row");
        row.add_css_class(if index % 2 == 0 {
            "data-row-even"
        } else {
            "data-row-odd"
        });
        row.set_child(Some(&table_grid(&cells, false)));
        list.append(&row);
    }
    list.unselect_all();
}

fn fill_orders(list: &ListBox, orders: &[Order]) {
    fill_orders_mode(list, orders, false);
}

fn fill_orders_full(list: &ListBox, orders: &[Order]) {
    fill_orders_mode(list, orders, true);
}

fn fill_orders_mode(list: &ListBox, orders: &[Order], full: bool) {
    clear_list(list);
    if orders.is_empty() {
        add_empty_row(list, "No open orders");
        return;
    }

    let mut sorted: Vec<&Order> = orders.iter().collect();
    sorted.sort_by_key(|order| std::cmp::Reverse(order.submitted_at));

    for (index, order) in sorted.into_iter().enumerate() {
        let status = order.status.clone().unwrap_or(OrderStatus::Unknown);

        let cells = if full {
            vec![
                Cell::symbol(order.symbol.as_str(), 90),
                Cell::new(order.side.to_string(), 44, false),
                Cell::new(order.order_type.to_string(), 64, false),
                Cell::new(format_qty(order.qty.unwrap_or_default()), 56, true),
                Cell::new(format_qty(order.filled_qty.unwrap_or_default()), 56, true),
                Cell::new(money(order.limit_price), 70, true),
                order_status_cell(&status, 96),
                Cell::new(
                    order
                        .submitted_at
                        .map(alpa_chart::et_datetime)
                        .unwrap_or_else(|| "—".to_string()),
                    120,
                    false,
                ),
            ]
        } else {
            vec![
                Cell::symbol(order.symbol.as_str(), 78),
                Cell::new(order.side.to_string(), 34, false),
                Cell::new(order.order_type.to_string(), 48, false),
                Cell::new(format_qty(order.qty.unwrap_or_default()), 44, true),
                order_status_cell(&status, 72),
            ]
        };

        let row = ListBoxRow::new();
        row.set_widget_name(order.symbol.as_str());
        row.add_css_class("data-row");
        row.add_css_class(if index % 2 == 0 {
            "data-row-even"
        } else {
            "data-row-odd"
        });
        row.set_child(Some(&table_grid(&cells, false)));
        list.append(&row);
    }
    list.unselect_all();
}

fn order_status_cell(status: &OrderStatus, width: i32) -> Cell {
    let text = status.to_string();
    match status {
        OrderStatus::Filled => Cell::colored(text, width, false, "#26a69a"),
        OrderStatus::Rejected | OrderStatus::Canceled | OrderStatus::Expired => {
            Cell::colored(text, width, false, "#ef5350")
        }
        _ => Cell::new(text, width, false),
    }
}

fn format_qty(value: Decimal) -> String {
    value.normalize().to_string()
}

fn open_table_reference(parent: &ApplicationWindow, state: &Rc<RefCell<AppState>>) {
    let frame = chrome::dialog(
        parent,
        "Positions and orders",
        1060,
        620,
        true,
        false,
        false,
    );
    let dialog = frame.window.clone();

    let (positions_page, positions_list, _) = table_page(&position_columns_full());
    let (orders_page, orders_list, _) = table_page(&order_columns_full());

    let stack = Stack::new();
    stack.add_named(&positions_page, Some("positions"));
    stack.add_named(&orders_page, Some("orders"));
    stack.set_visible_child_name("positions");

    let positions_tab = ToggleButton::with_label("Positions");
    positions_tab.add_css_class("data-tab");
    positions_tab.set_active(true);
    let orders_tab = ToggleButton::with_label("Orders");
    orders_tab.add_css_class("data-tab");
    orders_tab.set_group(Some(&positions_tab));
    {
        let stack = stack.clone();
        positions_tab.connect_toggled(move |button| {
            if button.is_active() {
                stack.set_visible_child_name("positions");
            }
        });
    }
    {
        let stack = stack.clone();
        orders_tab.connect_toggled(move |button| {
            if button.is_active() {
                stack.set_visible_child_name("orders");
            }
        });
    }
    let tabs = gtk4::Box::new(Orientation::Horizontal, 0);
    tabs.add_css_class("table-tabs");
    tabs.append(&positions_tab);
    tabs.append(&orders_tab);

    frame.content.append(&tabs);
    frame.content.append(&stack);

    {
        let state = state.borrow();
        fill_positions_full(&positions_list, &state.positions);
        fill_orders_full(&orders_list, &state.orders);
        positions_tab.set_label(&format!("Positions ({})", state.positions.len()));
        orders_tab.set_label(&format!("Orders ({})", state.orders.len()));
    }

    {
        let dialog_for_keys = dialog.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    dialog.present();
}

fn set_connection(
    label: &Label,
    status: &StreamState,
    refresh_secs: u64,
    account_secs: u64,
    market: Market,
) {
    let (text, color, tooltip) = match status {
        StreamState::Connecting => (
            "● connecting · WebSocket".to_string(),
            "#e0a030",
            format!("Connecting to the {market} market-data stream"),
        ),
        StreamState::Live => (
            "● live · WebSocket".to_string(),
            "#26a69a",
            format!(
                "{market} data streams over the Alpaca WebSocket. Account and positions poll every {account_secs}s."
            ),
        ),
        StreamState::RestOnly => (
            format!("● polling · {refresh_secs}s"),
            "#e0a030",
            format!(
                "No WebSocket for {market}. Chart REST polling every {refresh_secs}s; account and positions every {account_secs}s."
            ),
        ),
        StreamState::Reconnecting { attempt, delay_ms } => (
            "● reconnecting · WebSocket".to_string(),
            "#e0a030",
            format!(
                "Reconnecting the {market} stream (attempt {attempt}) in {delay_ms}ms. REST polling continues."
            ),
        ),
        StreamState::Offline(message) => (
            format!("● polling · {refresh_secs}s"),
            "#f87171",
            format!(
                "WebSocket unavailable for {market}: {message}. Chart REST polling every {refresh_secs}s; account and positions every {account_secs}s."
            ),
        ),
    };
    label.set_markup(&format!("<span foreground=\"{color}\">{text}</span>"));
    label.set_tooltip_text(Some(&tooltip));
}

#[cfg(test)]
mod tests {
    use super::{
        completion_display, merge_live_tail, reorder_symbols, scaled_theme, search_hits,
        watchlist_union, Asset, Bar,
    };
    use crate::gui::state::Watchlist as StateWatchlist;
    use chrono::Utc;
    use rust_decimal::Decimal;

    fn asset(symbol: &str, name: &str) -> Asset {
        Asset {
            symbol: symbol.to_string(),
            name: name.to_string(),
            asset_class: "us_equity".to_string(),
            exchange: "NASDAQ".to_string(),
            status: "active".to_string(),
            tradable: true,
            fractionable: true,
        }
    }

    fn crypto_asset(symbol: &str, name: &str) -> Asset {
        Asset {
            symbol: symbol.to_string(),
            name: name.to_string(),
            asset_class: "crypto".to_string(),
            exchange: "CRYPTO".to_string(),
            status: "active".to_string(),
            tradable: true,
            fractionable: true,
        }
    }

    fn watchlist(name: &str, symbols: &[&str]) -> StateWatchlist {
        StateWatchlist::new(
            0,
            name,
            symbols.iter().map(|symbol| symbol.to_string()).collect(),
        )
    }

    #[test]
    fn rest_reconciliation_keeps_the_live_candle_extremes() {
        let time = Utc::now();
        let make = |high: i64, low: i64, close: i64, volume: u64| Bar {
            time,
            open: Decimal::from(100),
            high: Decimal::from(high),
            low: Decimal::from(low),
            close: Decimal::from(close),
            volume,
            trade_count: None,
            vwap: None,
        };
        let mut series = vec![make(110, 90, 100, 500)];
        merge_live_tail(&mut series, make(115, 85, 105, 0));
        assert_eq!(series.len(), 1);
        assert_eq!(series[0].high, Decimal::from(115));
        assert_eq!(series[0].low, Decimal::from(85));
        assert_eq!(series[0].close, Decimal::from(105));
        assert_eq!(series[0].volume, 500);
    }

    #[test]
    fn watchlist_union_deduplicates_in_order() {
        let lists = vec![
            watchlist("Main", &["SPY", "QQQ"]),
            watchlist("Growth", &["QQQ", "NVDA"]),
        ];
        assert_eq!(watchlist_union(&lists), vec!["SPY", "QQQ", "NVDA"]);
    }

    #[test]
    fn search_puts_watchlist_matches_first() {
        let assets = vec![
            asset("AAPL", "Apple Inc."),
            asset("AMD", "Advanced Micro Devices"),
            asset("MSFT", "Microsoft Corporation"),
        ];
        let lists = vec![watchlist("Main", &["MSFT"])];
        let hits = search_hits("a", &assets, &lists);
        assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("MSFT"));
        assert!(hits.iter().any(|hit| hit.symbol == "AAPL"));

        let hits = search_hits("app", &assets, &lists);
        assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("AAPL"));

        let hits = search_hits("micro", &assets, &lists);
        assert_eq!(
            hits.iter()
                .map(|hit| hit.symbol.as_str())
                .collect::<Vec<_>>(),
            vec!["MSFT", "AMD"]
        );

        let hits = search_hits("devices", &assets, &lists);
        assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("AMD"));

        assert!(search_hits("zzzz", &assets, &lists).is_empty());
    }

    #[test]
    fn search_includes_crypto_pairs_and_company_names() {
        let assets = vec![
            asset("AAPL", "Apple Inc."),
            crypto_asset("BTC/USD", "Bitcoin / US Dollar"),
            crypto_asset("ETH/USD", "Ethereum / US Dollar"),
        ];
        let lists = vec![watchlist("Main", &["AAPL"])];

        let hits = search_hits("btc", &assets, &lists);
        assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("BTC/USD"));

        let hits = search_hits("ethereum", &assets, &lists);
        assert_eq!(hits.first().map(|hit| hit.symbol.as_str()), Some("ETH/USD"));
    }

    #[test]
    fn reorder_moves_symbol_before_target() {
        let mut order = vec!["SPY".to_string(), "QQQ".to_string(), "AAPL".to_string()];
        assert!(reorder_symbols(&mut order, "SPY", "AAPL"));
        assert_eq!(order, vec!["QQQ", "SPY", "AAPL"]);

        let mut order = vec!["SPY".to_string(), "QQQ".to_string(), "AAPL".to_string()];
        assert!(reorder_symbols(&mut order, "AAPL", "SPY"));
        assert_eq!(order, vec!["AAPL", "SPY", "QQQ"]);
    }

    #[test]
    fn reorder_ignores_unknown_or_same_symbols() {
        let mut order = vec!["SPY".to_string(), "QQQ".to_string()];
        assert!(!reorder_symbols(&mut order, "SPY", "SPY"));
        assert!(!reorder_symbols(&mut order, "AMD", "SPY"));
        assert_eq!(order, vec!["SPY", "QQQ"]);
    }

    #[test]
    fn css_scales_font_sizes_and_inherited_text() {
        let css = scaled_theme("a { font-size: 10px; color: red; }", 125);
        assert!(css.contains("font-size: 125%"));
        assert!(css.contains("font-size: 12.50px"));
        assert!(css.contains("color: red"));
    }

    #[test]
    fn completion_rows_include_company_names() {
        assert_eq!(
            completion_display("AAPL", "Apple Inc."),
            "AAPL  ·  Apple Inc."
        );
        assert_eq!(completion_display("SPY", ""), "SPY");
    }
}
