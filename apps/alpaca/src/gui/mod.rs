//! GTK4 desktop shell: watchlist, account strip, and candlestick chart.

mod about;
mod alerts;
mod alerts_ui;
mod chart_widget;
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
    Asset, Bar, BenchmarkSeries, EquityRange, Feed, IntradayReporting, MonthlyReturn, Order,
    OrderStatus, PortfolioHistory, PortfolioRange, Position, Timeframe,
};
use chrono::{Datelike, NaiveDate};
use gtk4::gdk::prelude::ToplevelExt;
use gtk4::prelude::*;
use gtk4::{
    glib, pango, Application, ApplicationWindow, Button, DrawingArea, DropDown, Image, Label,
    ListBox, ListBoxRow, Orientation, Paned, Stack, ToggleButton, WindowHandle,
};
use rust_decimal::Decimal;
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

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

pub struct AppState {
    pub selected: String,
    pub timeframe: Timeframe,
    pub assets: Vec<Asset>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub positions_visible: bool,
    pub bars: HashMap<(String, Timeframe), Vec<Bar>>,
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

type RemoveWatch = Rc<dyn Fn(&str)>;
type MoveWatch = Rc<dyn Fn(&str, &str)>;

#[derive(Clone)]
struct WatchRow {
    row: ListBoxRow,
    price: Label,
    change: Label,
    prev_close: StdCell<Option<Decimal>>,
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
    error_body: Label,
    positions_list: ListBox,
    orders_list: ListBox,
    positions_tab: ToggleButton,
    orders_tab: ToggleButton,
    connection: Label,
    warning: Label,
    rows: Rc<RefCell<HashMap<String, WatchRow>>>,
    order: Rc<RefCell<Vec<String>>>,
    performance: PerformanceWidgets,
    options: ResolveOptions,
    search_model: gtk4::ListStore,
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

    let borderless = std::env::var("ALPA_NATIVE_DECORATIONS")
        .map(|value| value != "1")
        .unwrap_or(true);
    let window = ApplicationWindow::builder()
        .application(app)
        .title("AlpaCanvas")
        .default_width(1200)
        .default_height(760)
        .build();
    window.set_size_request(880, 560);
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
    );
    let state = Rc::new(RefCell::new(AppState {
        selected: initial_symbol.clone(),
        timeframe: initial_timeframe,
        assets,
        positions: Vec::new(),
        orders: Vec::new(),
        positions_visible: true,
        bars: HashMap::new(),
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
    set_connection(&connection, &StreamState::Connecting);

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

    let search_model =
        gtk4::ListStore::new(&[glib::Type::STRING, glib::Type::STRING, glib::Type::STRING]);
    let completion = gtk4::EntryCompletion::new();
    completion.set_model(Some(&search_model));
    completion.set_text_column(0);
    completion.set_minimum_key_length(1);
    completion.set_inline_completion(false);
    completion.set_inline_selection(false);
    completion.set_popup_completion(true);
    let completion_model = search_model.clone();
    completion.set_match_func(move |_, text, iter| {
        let query = text.trim().to_ascii_lowercase();
        if query.is_empty() {
            return false;
        }
        let haystack = completion_model
            .get_value(iter, 2)
            .get::<String>()
            .unwrap_or_default();
        haystack.contains(&query)
    });
    {
        let entry = search.clone();
        completion.connect_match_selected(move |_, model, iter| {
            let symbol = model.get_value(iter, 1).get::<String>().unwrap_or_default();
            if symbol.is_empty() {
                return glib::Propagation::Proceed;
            }
            entry.set_text(&symbol);
            entry.emit_activate();
            glib::Propagation::Stop
        });
    }
    search.set_completion(Some(&completion));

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
        let minimize = window_control("−", "Minimize");
        let maximize = window_control("□", "Maximize");
        let close = window_control("×", "Close");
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

    let watch = ListBox::new();
    watch.set_selection_mode(gtk4::SelectionMode::Single);
    watch.add_css_class("navigation-sidebar");
    let rows: Rc<RefCell<HashMap<String, WatchRow>>> = Rc::new(RefCell::new(HashMap::new()));
    let order: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));

    {
        let st = state.clone();
        let parent = window.clone();
        let options = login_options.clone();
        let order = order.clone();
        alerts_button.connect_clicked(move |_| {
            alerts_ui::open(&parent, &st, &options, &order);
        });
    }

    let remove_row: RemoveWatch = Rc::new({
        let watch = watch.clone();
        let rows = rows.clone();
        let order = order.clone();
        let state = state.clone();
        let commands = state.borrow().commands.clone();
        let options = login_options.clone();
        move |symbol: &str| {
            if order.borrow().len() <= 1 {
                return;
            }
            let row = rows.borrow().get(symbol).map(|entry| entry.row.clone());
            let Some(row) = row else {
                return;
            };
            watch.remove(&row);
            rows.borrow_mut().remove(symbol);
            order.borrow_mut().retain(|value| value != symbol);
            if state.borrow().selected.as_str() == symbol {
                let first = order.borrow().first().cloned();
                if let Some(first) = first {
                    let first_row = rows.borrow().get(&first).map(|entry| entry.row.clone());
                    if let Some(first_row) = first_row {
                        watch.select_row(Some(&first_row));
                    }
                }
            }
            sync_watchlist(&order, &commands);
            persist(&options, &order, &state);
        }
    });

    let move_row: MoveWatch = Rc::new({
        let watch = watch.clone();
        let rows = rows.clone();
        let order = order.clone();
        let state = state.clone();
        let commands = state.borrow().commands.clone();
        let options = login_options.clone();
        move |from: &str, to: &str| {
            if from == to {
                return;
            }
            let row = rows.borrow().get(from).map(|entry| entry.row.clone());
            let Some(row) = row else {
                return;
            };
            {
                let mut order = order.borrow_mut();
                if !reorder_symbols(&mut order, from, to) {
                    return;
                }
            }
            let position = order
                .borrow()
                .iter()
                .position(|value| value == from)
                .unwrap_or(0);
            watch.remove(&row);
            watch.insert(&row, position as i32);
            let selected = state.borrow().selected.clone();
            if let Some(selected_row) = rows.borrow().get(&selected).map(|entry| entry.row.clone())
            {
                watch.select_row(Some(&selected_row));
            }
            sync_watchlist(&order, &commands);
            persist(&options, &order, &state);
        }
    });

    for symbol in &ui_state.watchlist {
        add_watch_row(&watch, symbol, &rows, &order, &remove_row, &move_row);
    }

    {
        let watch_for_keys = watch.clone();
        let remove_for_keys = remove_row.clone();
        let state_for_watch_keys = state.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Delete {
                if state_for_watch_keys.borrow().selected_drawing.is_some() {
                    tracing::debug!("watchlist delete deferred to drawing");
                    return glib::Propagation::Proceed;
                }
                if let Some(row) = watch_for_keys.selected_row() {
                    let symbol = row.widget_name().to_string();
                    if !symbol.is_empty() {
                        remove_for_keys(&symbol);
                    }
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        });
        watch.add_controller(keys);
    }

    {
        let commands = state.borrow().commands.clone();
        sync_watchlist(&order, &commands);
    }
    populate_search_model(&search_model, &order.borrow(), &state.borrow().assets);
    {
        let focus = gtk4::EventControllerFocus::new();
        let enter_completion = completion.clone();
        focus.connect_enter(move |_| {
            enter_completion.set_popup_completion(true);
        });
        let leave_completion = completion.clone();
        focus.connect_leave(move |_| {
            leave_completion.set_popup_completion(false);
        });
        search.add_controller(focus);
    }
    {
        let entry = search.clone();
        let watch = watch.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        let completion = completion.clone();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape {
                entry.set_text("");
                completion.set_popup_completion(false);
                watch.grab_focus();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        search.add_controller(keys);
    }
    if let Some(row) = rows
        .borrow()
        .get(&initial_symbol)
        .map(|entry| entry.row.clone())
    {
        watch.select_row(Some(&row));
    }

    let sidebar_title = Label::new(Some("WATCHLIST"));
    sidebar_title.add_css_class("sidebar-heading");
    sidebar_title.set_xalign(0.0);
    sidebar_title.set_margin_top(10);
    sidebar_title.set_margin_bottom(6);
    sidebar_title.set_margin_start(12);

    let watch_scroll = gtk4::ScrolledWindow::new();
    watch_scroll.set_child(Some(&watch));
    watch_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    watch_scroll.set_vexpand(true);

    let sidebar = gtk4::Box::new(Orientation::Vertical, 0);
    sidebar.add_css_class("sidebar");
    sidebar.set_width_request(190);
    sidebar.append(&sidebar_title);
    sidebar.append(&watch_scroll);

    let symbol_label = Label::new(Some(&initial_symbol));
    symbol_label.add_css_class("title-3");
    symbol_label.add_css_class("chart-symbol");
    symbol_label.set_xalign(0.0);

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
        let button = ToggleButton::with_label(timeframe.as_api());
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
        let order_for_tf = order.clone();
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
            persist(&options_for_tf, &order_for_tf, &st);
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
        let order_for_range = order.clone();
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
            persist(&options_for_range, &order_for_range, &st);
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
        let order = order.clone();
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
            persist(&options, &order, &st);
        });
    }

    let extended_check = gtk4::CheckButton::with_label("Extended hours");
    extended_check.set_active(state.borrow().equity_extended_hours);
    {
        let st = state.clone();
        let options = login_options.clone();
        let order = order.clone();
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
            persist(&options, &order, &st);
        });
    }

    let benchmark_check = gtk4::CheckButton::with_label("Compare to SPY");
    benchmark_check.set_active(state.borrow().equity_benchmark);
    {
        let st = state.clone();
        let options = login_options.clone();
        let order = order.clone();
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
            persist(&options, &order, &st);
        });
    }

    let percent_check = gtk4::CheckButton::with_label("Percent return");
    percent_check.set_active(state.borrow().equity_percent_view);
    {
        let st = state.clone();
        let options = login_options.clone();
        let order = order.clone();
        let chart = equity_chart.clone();
        percent_check.connect_toggled(move |check| {
            let mut state = st.borrow_mut();
            if state.equity_percent_view == check.is_active() {
                return;
            }
            state.equity_percent_view = check.is_active();
            drop(state);
            chart.queue_draw();
            persist(&options, &order, &st);
        });
    }

    let custom_button = Button::with_label("Custom range…");
    custom_button.add_css_class("flat");
    custom_button.set_halign(gtk4::Align::Fill);
    {
        let st = state.clone();
        let options = login_options.clone();
        let order = order.clone();
        let parent = window.clone();
        let buttons = range_buttons.clone();
        let label = custom_label.clone();
        let popover = menu_popover.clone();
        custom_button.connect_clicked(move |_| {
            popover.popdown();
            open_custom_range(&parent, &st, &options, &order, &buttons, &label);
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
        let order = order.clone();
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
            persist(&options, &order, &st);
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
    draw_menu.set_label("Draw");
    draw_menu.set_tooltip_text(Some("Drawing tools"));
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

    let positions_button = ToggleButton::with_label("Positions");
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

    let price_controls = gtk4::Box::new(Orientation::Horizontal, 10);
    price_controls.append(&symbol_label);
    price_controls.append(&tf_box);
    price_controls.append(&draw_menu);
    price_controls.append(&positions_button);

    let equity_controls = gtk4::Box::new(Orientation::Horizontal, 10);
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
        "shift-click: measure · scroll: zoom · F: fit"
    }));
    hint.add_css_class("caption");
    hint.add_css_class("dim-label");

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
        let order = order.clone();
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
            hint_for_view.set_text("shift-click: measure · scroll: zoom · F: fit");
            chart_for_view.queue_draw();
            persist(&options, &order, &st);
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
        let order = order.clone();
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
            persist(&options, &order, &st);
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

    let toolbar = gtk4::Box::new(Orientation::Horizontal, 10);
    toolbar.set_margin_top(8);
    toolbar.set_margin_bottom(4);
    toolbar.set_margin_start(12);
    toolbar.set_margin_end(12);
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

    let paned = Paned::new(Orientation::Horizontal);
    paned.set_start_child(Some(&sidebar));
    paned.set_end_child(Some(&chart_panel));
    paned.set_position(190);
    paned.set_resize_start_child(false);
    paned.set_shrink_start_child(false);
    paned.set_vexpand(true);

    let (positions_page, positions_list) = table_page(&position_columns());
    let (orders_page, orders_list) = table_page(&order_columns());

    let table_stack = Stack::new();
    table_stack.add_named(&positions_page, Some("positions"));
    table_stack.add_named(&orders_page, Some("orders"));
    table_stack.set_visible_child_name("positions");

    let positions_tab = ToggleButton::with_label("Positions");
    positions_tab.add_css_class("data-tab");
    positions_tab.set_active(true);
    let orders_tab = ToggleButton::with_label("Orders");
    orders_tab.add_css_class("data-tab");
    orders_tab.set_group(Some(&positions_tab));
    {
        let stack = table_stack.clone();
        positions_tab.connect_toggled(move |button| {
            if button.is_active() {
                stack.set_visible_child_name("positions");
            }
        });
    }
    {
        let stack = table_stack.clone();
        orders_tab.connect_toggled(move |button| {
            if button.is_active() {
                stack.set_visible_child_name("orders");
            }
        });
    }
    let table_tabs = gtk4::Box::new(Orientation::Horizontal, 0);
    table_tabs.add_css_class("table-tabs");
    table_tabs.append(&positions_tab);
    table_tabs.append(&orders_tab);
    let table_panel = gtk4::Box::new(Orientation::Vertical, 0);
    table_panel.add_css_class("table-panel");
    table_panel.append(&table_tabs);
    table_panel.append(&table_stack);

    let vertical = Paned::new(Orientation::Vertical);
    vertical.set_start_child(Some(&paned));
    vertical.set_end_child(Some(&table_panel));
    vertical.set_position(410);
    vertical.set_wide_handle(true);
    vertical.set_resize_start_child(true);
    vertical.set_resize_end_child(false);
    vertical.set_shrink_start_child(false);
    vertical.set_shrink_end_child(false);
    vertical.set_vexpand(true);

    let status = Label::new(Some("starting…"));
    status.set_xalign(0.0);
    status.set_hexpand(true);
    status.set_ellipsize(pango::EllipsizeMode::End);
    status.set_margin_start(14);
    status.set_margin_end(8);
    status.set_margin_top(6);
    status.set_margin_bottom(6);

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
    content.append(&vertical);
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

    {
        let st = state.clone();
        let chart_for_select = chart.clone();
        let ensure_chart_for_select = ensure_chart.clone();
        let symbol_for_select = symbol_label.clone();
        let options_for_select = login_options.clone();
        let order_for_select = order.clone();
        watch.connect_row_selected(move |_, row| {
            let Some(row) = row else {
                return;
            };
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            ensure_chart_for_select();
            let mut state = st.borrow_mut();
            state.selected = symbol.clone();
            state.offset = 0;
            state.measure = None;
            state.drawing_draft = None;
            state.selected_drawing = None;
            state.drawing_undo.clear();
            state.drawing_redo.clear();
            state.loading = true;
            let timeframe = state.timeframe;
            let _ = state.commands.try_send(Command::Select {
                symbol: symbol.clone(),
                timeframe,
            });
            drop(state);
            symbol_for_select.set_text(&symbol);
            chart_for_select.queue_draw();
            persist(&options_for_select, &order_for_select, &st);
        });
    }

    {
        let watch_for_positions = watch.clone();
        let rows_for_positions = rows.clone();
        let order_for_positions = order.clone();
        let remove_for_positions = remove_row.clone();
        let move_for_positions = move_row.clone();
        let commands_for_positions = state.borrow().commands.clone();
        let ensure_chart_for_positions = ensure_chart.clone();
        positions_list.connect_row_selected(move |_, row| {
            let Some(row) = row else {
                return;
            };
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            ensure_chart_for_positions();
            let existing = rows_for_positions
                .borrow()
                .get(&symbol)
                .map(|entry| entry.row.clone());
            let watch_row = match existing {
                Some(row) => row,
                None => {
                    let row = add_watch_row(
                        &watch_for_positions,
                        &symbol,
                        &rows_for_positions,
                        &order_for_positions,
                        &remove_for_positions,
                        &move_for_positions,
                    );
                    sync_watchlist(&order_for_positions, &commands_for_positions);
                    row
                }
            };
            watch_for_positions.select_row(Some(&watch_row));
        });
    }

    {
        let watch_for_orders = watch.clone();
        let rows_for_orders = rows.clone();
        let order_for_orders = order.clone();
        let remove_for_orders = remove_row.clone();
        let move_for_orders = move_row.clone();
        let commands_for_orders = state.borrow().commands.clone();
        let ensure_chart_for_orders = ensure_chart.clone();
        orders_list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            ensure_chart_for_orders();
            let existing = rows_for_orders
                .borrow()
                .get(&symbol)
                .map(|entry| entry.row.clone());
            let watch_row = match existing {
                Some(row) => row,
                None => {
                    let row = add_watch_row(
                        &watch_for_orders,
                        &symbol,
                        &rows_for_orders,
                        &order_for_orders,
                        &remove_for_orders,
                        &move_for_orders,
                    );
                    sync_watchlist(&order_for_orders, &commands_for_orders);
                    row
                }
            };
            watch_for_orders.select_row(Some(&watch_row));
        });
    }

    {
        let watch_for_search = watch.clone();
        let rows_for_search = rows.clone();
        let order_for_search = order.clone();
        let remove_for_search = remove_row.clone();
        let move_for_search = move_row.clone();
        let commands_for_search = state.borrow().commands.clone();
        let ensure_chart_for_search = ensure_chart.clone();
        search.connect_activate(move |entry| {
            let text = entry.text().trim().to_ascii_uppercase();
            let symbol = text.split_whitespace().next().unwrap_or("").to_string();
            tracing::debug!(%symbol, text = %entry.text(), "search activate");
            if symbol.is_empty() {
                return;
            }
            ensure_chart_for_search();
            entry.set_text("");
            let existing = rows_for_search
                .borrow()
                .get(&symbol)
                .map(|entry| entry.row.clone());
            let row = match existing {
                Some(row) => row,
                None => {
                    let row = add_watch_row(
                        &watch_for_search,
                        &symbol,
                        &rows_for_search,
                        &order_for_search,
                        &remove_for_search,
                        &move_for_search,
                    );
                    sync_watchlist(&order_for_search, &commands_for_search);
                    row
                }
            };
            watch_for_search.select_row(Some(&row));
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
    root.append(&stack);
    if borderless {
        // Keep the resize edge outside the content so scrollbars remain usable.
        root.set_margin_top(6);
        root.set_margin_bottom(6);
        root.set_margin_start(6);
        root.set_margin_end(6);
    }
    window.set_child(Some(&root));
    if borderless {
        install_resize(&window);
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
        let order = order.clone();
        let parent = window.clone();
        settings_button.connect_clicked(move |_| {
            open_settings(&parent, &st, &options, &order);
        });
    }

    {
        let commands = state.borrow().commands.clone();
        let options = login_options.clone();
        let order = order.clone();
        let st = state.clone();
        window.connect_close_request(move |_| {
            persist(&options, &order, &st);
            let _ = commands.try_send(Command::Stop);
            glib::Propagation::Proceed
        });
    }

    let key_chart = chart.clone();
    let key_equity_chart = equity_chart.clone();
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
        error_body,
        positions_list,
        orders_list,
        positions_tab,
        orders_tab,
        connection,
        warning,
        rows: rows.clone(),
        order: order.clone(),
        performance,
        options: login_options.clone(),
        search_model: search_model.clone(),
    };

    let state_for_updates = state.clone();
    glib::spawn_future_local(async move {
        while let Ok(update) = updates.recv().await {
            handle_update(&ui, &state_for_updates, update);
        }
    });

    {
        let window_for_keys = window.clone();
        let search_for_keys = search.clone();
        let state_for_keys = state.clone();
        let options_for_keys = login_options.clone();
        let order_for_keys = order.clone();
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
                open_settings(
                    &window_for_keys,
                    &state_for_keys,
                    &options_for_keys,
                    &order_for_keys,
                );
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
                open_settings(
                    &window_for_keys,
                    &state_for_keys,
                    &options_for_keys,
                    &order_for_keys,
                );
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
                alerts_ui::open(
                    &window_for_keys,
                    &state_for_keys,
                    &options_for_keys,
                    &order_for_keys,
                );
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
        let watch_for_focus = watch.clone();
        glib::idle_add_local_once(move || {
            watch_for_focus.grab_focus();
        });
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
    order: &Rc<RefCell<Vec<String>>>,
) {
    let mut builder = gtk4::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Settings")
        .default_width(480)
        .default_height(720);
    if let Some(app) = parent.application() {
        builder = builder.application(&app);
    }
    let dialog = builder.build();
    dialog.add_css_class("settings-window");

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
        let order = order.clone();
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
            let _ = state.commands.try_send(Command::SetSettings {
                feed: next,
                refresh_secs,
            });
            drop(state);
            persist(&options, &order, &st);
        });
    }
    body.append(&settings_row(
        "Feed",
        "IEX is free. SIP requires a paid market-data subscription.",
        &feed_dd,
    ));

    let refresh_dd = DropDown::from_strings(&["20 seconds", "30 seconds", "60 seconds"]);
    refresh_dd.set_valign(gtk4::Align::Center);
    let refresh_index = ui_state::REFRESH_OPTIONS
        .iter()
        .position(|value| *value == refresh_secs)
        .unwrap_or(1);
    refresh_dd.set_selected(refresh_index as u32);
    {
        let st = state.clone();
        let options = options.clone();
        let order = order.clone();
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
            let _ = state.commands.try_send(Command::SetSettings {
                feed,
                refresh_secs: secs,
            });
            drop(state);
            persist(&options, &order, &st);
        });
    }
    body.append(&settings_row(
        "Refresh cadence",
        "Open-market polling interval. Closed-market polling backs off automatically.",
        &refresh_dd,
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
        let order = order.clone();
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
            persist(&options, &order, &st);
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
    dialog.set_child(Some(&outer));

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

fn window_control(label: &str, tooltip: &str) -> Button {
    let button = Button::with_label(label);
    button.add_css_class("window-control");
    button.set_tooltip_text(Some(tooltip));
    button
}

fn install_resize(window: &ApplicationWindow) {
    let motion = gtk4::EventControllerMotion::new();
    let window_motion = window.clone();
    motion.connect_motion(move |_, x, y| {
        let edge = edge_at(
            x,
            y,
            f64::from(window_motion.width()),
            f64::from(window_motion.height()),
        );
        window_motion.set_cursor_from_name(edge_cursor(edge));
    });
    let window_leave = window.clone();
    motion.connect_leave(move |_| window_leave.set_cursor_from_name(None));
    window.add_controller(motion);

    let click = gtk4::GestureClick::new();
    click.set_button(1);
    click.set_propagation_phase(gtk4::PropagationPhase::Capture);
    let window_click = window.clone();
    click.connect_pressed(move |gesture, _n_press, x, y| {
        let edge = edge_at(
            x,
            y,
            f64::from(window_click.width()),
            f64::from(window_click.height()),
        );
        let Some(edge) = edge else {
            return;
        };
        let (Some(device), Some(surface)) =
            (gesture.current_event_device(), window_click.surface())
        else {
            return;
        };
        let Ok(toplevel) = surface.downcast::<gtk4::gdk::Toplevel>() else {
            return;
        };
        toplevel.begin_resize(edge, Some(&device), 1, x, y, gesture.current_event_time());
        gesture.set_state(gtk4::EventSequenceState::Claimed);
    });
    window.add_controller(click);
}

fn edge_at(x: f64, y: f64, width: f64, height: f64) -> Option<gtk4::gdk::SurfaceEdge> {
    const MARGIN: f64 = 6.0;
    let left = x <= MARGIN;
    let right = x >= width - MARGIN;
    let top = y <= MARGIN;
    let bottom = y >= height - MARGIN;
    use gtk4::gdk::SurfaceEdge;
    match (left, right, top, bottom) {
        (true, _, true, _) => Some(SurfaceEdge::NorthWest),
        (true, _, _, true) => Some(SurfaceEdge::SouthWest),
        (_, true, true, _) => Some(SurfaceEdge::NorthEast),
        (_, true, _, true) => Some(SurfaceEdge::SouthEast),
        (true, _, _, _) => Some(SurfaceEdge::West),
        (_, true, _, _) => Some(SurfaceEdge::East),
        (_, _, true, _) => Some(SurfaceEdge::North),
        (_, _, _, true) => Some(SurfaceEdge::South),
        _ => None,
    }
}

fn edge_cursor(edge: Option<gtk4::gdk::SurfaceEdge>) -> Option<&'static str> {
    use gtk4::gdk::SurfaceEdge;
    match edge {
        Some(SurfaceEdge::NorthWest | SurfaceEdge::SouthEast) => Some("nwse-resize"),
        Some(SurfaceEdge::NorthEast | SurfaceEdge::SouthWest) => Some("nesw-resize"),
        Some(SurfaceEdge::North | SurfaceEdge::South) => Some("ns-resize"),
        Some(SurfaceEdge::West | SurfaceEdge::East) => Some("ew-resize"),
        _ => None,
    }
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

fn add_watch_row(
    list: &ListBox,
    symbol: &str,
    rows: &Rc<RefCell<HashMap<String, WatchRow>>>,
    order: &Rc<RefCell<Vec<String>>>,
    on_remove: &RemoveWatch,
    on_move: &MoveWatch,
) -> ListBoxRow {
    let row = ListBoxRow::new();
    row.set_widget_name(symbol);
    row.add_css_class("watch-row");

    let grid = gtk4::Grid::new();
    grid.set_column_spacing(8);
    grid.set_row_spacing(1);
    grid.set_hexpand(true);
    grid.set_margin_top(6);
    grid.set_margin_bottom(6);
    grid.set_margin_start(12);
    grid.set_margin_end(10);

    let logo = logos::widget(symbol, 22);
    logo.set_valign(gtk4::Align::Center);

    let symbol_label = Label::new(Some(symbol));
    symbol_label.set_xalign(0.0);
    symbol_label.set_valign(gtk4::Align::Center);
    symbol_label.add_css_class("watch-symbol");

    let price = Label::new(Some("—"));
    price.set_xalign(1.0);
    price.set_hexpand(true);
    price.add_css_class("watch-price");

    let change = Label::new(None);
    change.set_xalign(1.0);
    change.add_css_class("watch-change");

    grid.attach(&logo, 0, 0, 1, 2);
    grid.attach(&symbol_label, 1, 0, 1, 2);
    grid.attach(&price, 2, 0, 1, 1);
    grid.attach(&change, 2, 1, 1, 1);

    row.set_child(Some(&grid));
    list.append(&row);
    {
        let mut order = order.borrow_mut();
        if !order.iter().any(|existing| existing == symbol) {
            order.push(symbol.to_string());
        }
    }
    rows.borrow_mut().insert(
        symbol.to_string(),
        WatchRow {
            row: row.clone(),
            price,
            change,
            prev_close: StdCell::new(None),
        },
    );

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
            on_remove(&symbol_owned);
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
                    on_move(&source, &target_symbol);
                    return true;
                }
            }
            false
        });
        row.add_controller(target);
    }

    row
}

const SYMBOL_CATALOG: &[&str] = &[
    "AAPL", "MSFT", "NVDA", "AMZN", "GOOGL", "GOOG", "META", "TSLA", "AMD", "NFLX", "AVGO", "ORCL",
    "CRM", "ADBE", "COST", "JPM", "BAC", "GS", "V", "MA", "XOM", "CVX", "UNH", "LLY", "JNJ", "PFE",
    "KO", "PEP", "WMT", "DIS", "BA", "CAT", "GE", "F", "GM", "PLTR", "COIN", "MSTR", "SOFI",
    "HOOD", "RIVN", "LCID", "UBER", "LYFT", "SHOP", "PYPL", "INTC", "MU", "QCOM", "TSM", "ASML",
    "ARM", "SMCI", "SPY", "QQQ", "DIA", "IWM", "VTI", "VOO", "ARKK", "GLD", "SLV", "TLT", "USO",
    "XLE", "XLF", "XLK", "BTC-USD", "ETH-USD",
];

fn completion_display(symbol: &str, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        symbol.to_string()
    } else {
        format!("{symbol}  ·  {name}")
    }
}

fn populate_search_model(model: &gtk4::ListStore, watchlist: &[String], assets: &[Asset]) {
    model.clear();
    let mut rows: Vec<(String, String)> = Vec::new();
    for symbol in watchlist {
        let name = assets
            .iter()
            .find(|asset| asset.symbol == *symbol)
            .map(|asset| asset.name.clone())
            .unwrap_or_default();
        rows.push((symbol.clone(), name));
    }
    let mut remaining: Vec<(String, String)> = if assets.is_empty() {
        SYMBOL_CATALOG
            .iter()
            .map(|symbol| (symbol.to_string(), String::new()))
            .collect()
    } else {
        assets
            .iter()
            .filter(|asset| asset.tradable && asset.asset_class == "us_equity")
            .map(|asset| (asset.symbol.clone(), asset.name.clone()))
            .collect()
    };
    remaining.sort_by(|left, right| left.0.cmp(&right.0));
    for (symbol, name) in remaining {
        if !rows.iter().any(|(existing, _)| existing == &symbol) {
            rows.push((symbol, name));
        }
    }
    for (symbol, name) in rows {
        let iter = model.append();
        let display = completion_display(&symbol, &name);
        let haystack = format!("{symbol} {name}").to_ascii_lowercase();
        model.set(&iter, &[(0, &display), (1, &symbol), (2, &haystack)]);
    }
}

fn sync_watchlist(order: &Rc<RefCell<Vec<String>>>, commands: &async_channel::Sender<Command>) {
    let symbols = order.borrow().clone();
    let _ = commands.try_send(Command::SetWatchlist { symbols });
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
    order: &Rc<RefCell<Vec<String>>>,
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
    persist(options, order, state);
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
    order: &Rc<RefCell<Vec<String>>>,
    range_buttons: &[(PortfolioRange, ToggleButton)],
    custom_label: &Label,
) {
    let today = chrono::Utc::now().date_naive();
    let (start, end) = match state.borrow().equity_range {
        EquityRange::Custom { start, end } => (start, end),
        _ => (today - chrono::Duration::days(30), today),
    };

    let mut builder = gtk4::Window::builder()
        .transient_for(parent)
        .modal(true)
        .title("Custom equity range")
        .default_width(680)
        .default_height(380);
    if let Some(app) = parent.application() {
        builder = builder.application(&app);
    }
    let dialog = builder.build();
    dialog.add_css_class("settings-window");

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
    dialog.set_child(Some(&body));

    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    {
        let dialog = dialog.clone();
        let st = state.clone();
        let options = options.clone();
        let order = order.clone();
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
            apply_custom_range(range, &st, &options, &order, &buttons, &label);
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

fn persist(
    options: &ResolveOptions,
    order: &Rc<RefCell<Vec<String>>>,
    state: &Rc<RefCell<AppState>>,
) {
    let state = state.borrow();
    let symbols = order.borrow().clone();
    if let Err(error) = ui_state::save(
        options,
        &symbols,
        &state.selected,
        state.timeframe,
        state.feed,
        state.refresh_secs,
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

fn set_watch_quote(
    rows: &Rc<RefCell<HashMap<String, WatchRow>>>,
    symbol: &str,
    price: Option<Decimal>,
    change: Option<Decimal>,
) {
    tracing::debug!(%symbol, ?price, ?change, "watch quote");
    let rows = rows.borrow();
    let Some(entry) = rows.get(symbol) else {
        return;
    };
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

fn set_watch_price(rows: &Rc<RefCell<HashMap<String, WatchRow>>>, symbol: &str, price: Decimal) {
    tracing::debug!(%symbol, %price, "watch price");
    let rows = rows.borrow();
    let Some(entry) = rows.get(symbol) else {
        return;
    };
    entry.price.set_text(&format!("{price:.2}"));
    if let Some(previous) = entry.prev_close.get().filter(|value| !value.is_zero()) {
        let change = (price - previous) / previous * Decimal::from(100);
        set_watch_change(entry, Some(change));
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
            let commands = state.borrow().commands.clone();
            sync_watchlist(&ui.order, &commands);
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
            populate_search_model(&ui.search_model, &ui.order.borrow(), &assets);
            state.borrow_mut().assets = assets;
            tracing::debug!(count, "asset list updated");
        }
        Update::Loading { symbol, timeframe } => {
            state.borrow_mut().loading = true;
            ui.symbol_label.set_text(&symbol);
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
                        if series.last().map(|bar| bar.time) < Some(tail.time) {
                            series.push(tail);
                        }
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
                ui.chart.queue_draw();
            }
            if let Some((price, change)) = quote {
                set_watch_quote(&ui.rows, &symbol, price, change);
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
            set_watch_quote(&ui.rows, &symbol, price, change_pct);
            if let Some(price) = price {
                alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
            }
        }
        Update::WatchPrice { symbol, price } => {
            set_watch_price(&ui.rows, &symbol, price);
            alerts_ui::check(ui, state, &symbol, alpa_chart::to_f64(price));
        }
        Update::Snapshot(snapshot) => {
            {
                let mut state = state.borrow_mut();
                state.positions = snapshot.positions.clone();
                state.orders = snapshot.orders.clone();
            }
            update_snapshot(ui, &snapshot);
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
        Update::StreamStatus(status) => {
            tracing::debug!(?status, "stream status");
            set_connection(&ui.connection, &status);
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
        .set_label(&format!("Positions ({})", snapshot.positions.len()));
    fill_orders(&ui.orders_list, &snapshot.orders);
    ui.orders_tab
        .set_label(&format!("Orders ({})", snapshot.orders.len()));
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

fn position_columns() -> Vec<Cell> {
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

fn order_columns() -> Vec<Cell> {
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

fn table_page(columns: &[Cell]) -> (gtk4::Box, ListBox) {
    let header = table_grid(columns, true);
    header.add_css_class("table-header");
    let separator = gtk4::Separator::new(Orientation::Horizontal);
    let list = ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::Single);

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
    (container, list)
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

fn fill_positions(list: &ListBox, positions: &[Position]) {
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

        let cells = vec![
            Cell::symbol(position.symbol.as_str(), 90),
            Cell::new(
                position.side.clone().unwrap_or_else(|| "long".to_string()),
                44,
                false,
            ),
            Cell::new(format_qty(position.qty), 56, true),
            Cell::new(money(position.avg_entry_price), 70, true),
            Cell::new(money(position.current_price), 70, true),
            Cell::new(money(position.market_value), 90, true),
            Cell::colored(signed(Some(pl)), 84, true, color),
            Cell::colored(format!("{plpc:+.2}%"), 64, true, color),
        ];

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
    clear_list(list);
    if orders.is_empty() {
        add_empty_row(list, "No open orders");
        return;
    }

    let mut sorted: Vec<&Order> = orders.iter().collect();
    sorted.sort_by_key(|order| std::cmp::Reverse(order.submitted_at));

    for (index, order) in sorted.into_iter().enumerate() {
        let status = order.status.clone().unwrap_or(OrderStatus::Unknown);
        let status_text = status.to_string();
        let status_cell = match status {
            OrderStatus::Filled => Cell::colored(status_text, 96, false, "#26a69a"),
            OrderStatus::Rejected | OrderStatus::Canceled | OrderStatus::Expired => {
                Cell::colored(status_text, 96, false, "#ef5350")
            }
            _ => Cell::new(status_text, 96, false),
        };

        let cells = vec![
            Cell::symbol(order.symbol.as_str(), 90),
            Cell::new(order.side.to_string(), 44, false),
            Cell::new(order.order_type.to_string(), 64, false),
            Cell::new(format_qty(order.qty.unwrap_or_default()), 56, true),
            Cell::new(format_qty(order.filled_qty.unwrap_or_default()), 56, true),
            Cell::new(money(order.limit_price), 70, true),
            status_cell,
            Cell::new(
                order
                    .submitted_at
                    .map(alpa_chart::et_datetime)
                    .unwrap_or_else(|| "—".to_string()),
                120,
                false,
            ),
        ];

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

fn format_qty(value: Decimal) -> String {
    value.normalize().to_string()
}

fn set_connection(label: &Label, status: &StreamState) {
    let (text, color, tooltip) = match status {
        StreamState::Connecting => (
            "● connecting",
            "#e0a030",
            "Connecting to the market-data stream".to_string(),
        ),
        StreamState::Live => (
            "● live",
            "#26a69a",
            "Streaming live trades and 1-minute bars".to_string(),
        ),
        StreamState::RestOnly => (
            "● REST 20s",
            "#e0a030",
            "OAuth profiles poll REST every 20 seconds; add API keys for live trades".to_string(),
        ),
        StreamState::Reconnecting { attempt, delay_ms } => (
            "● reconnecting",
            "#e0a030",
            format!("Reconnect attempt {attempt} in {delay_ms}ms"),
        ),
        StreamState::Offline(message) => ("● offline", "#f87171", message.clone()),
    };
    label.set_markup(&format!("<span foreground=\"{color}\">{text}</span>"));
    label.set_tooltip_text(Some(&tooltip));
}

#[cfg(test)]
mod tests {
    use super::{completion_display, reorder_symbols, scaled_theme};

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
