use super::*;
use crate::gui::table_tab::TableTab;

fn save_layout(options: &ResolveOptions, layout: LayoutPrefs) {
    save(
        options,
        &Snapshot {
            watchlists: &[list("Main", &["SPY"]), list("Growth", &["NVDA"])],
            selected: "SPY",
            timeframe: Timeframe::Day1,
            feed: Feed::Iex,
            market_data: MarketDataSource::Alpaca,
            refresh_secs: 30,
            account_refresh_secs: 10,
            quote_refresh_secs: 60,
            chart_auto_scale: true,
            chart_log_scale: false,
            chart_extended_hours: true,
            motion: MotionPrefs::default(),
            view: ChartView::Chart,
            equity_range: EquityRange::default(),
            equity_adjust_cashflows: false,
            equity_extended_hours: false,
            text_scale: 100,
            font_apply_all: false,
            ui_scale: 100,
            equity_view: EquityViewPrefs::default(),
            keybinds: &Keybinds::default(),
            recent_tab_switching: false,
            theme: "dark",
            look: Look::Classic,
            font: FontPreset::default(),
            numeric_font: NumericFont::default(),
            logo_provider: LogoProvider::default(),
            watch_columns: WatchColumns::default(),
            watch_flash: true,
            watch_sort: WatchSort::default(),
            indicators: &[],
            news: &NewsPrefs::default(),
            screens: &[],
            screener_provider: ScreenProvider::default(),
            local_fundamentals: FundamentalsSource::default(),
            chart_style: crate::gui::chart_style::ChartStyle::default(),
            layout,
            chart_candle_offset: 0,
        },
    )
    .unwrap();
}

#[test]
fn missing_layout_uses_the_look_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());

    std::fs::write(dir.path().join("ui.toml"), "look = \"classic\"\n").unwrap();
    let layout = load(&options).layout;
    assert_eq!(layout, LayoutPrefs::default());
    assert!(!layout.watch_open);
    assert!(!layout.table_open);

    std::fs::write(dir.path().join("ui.toml"), "look = \"tradingview\"\n").unwrap();
    let layout = load(&options).layout;
    assert!(layout.watch_open);
    assert!(layout.table_open);
    assert_eq!(layout.window_width, 1200);
    assert_eq!(layout.window_height, 760);
    assert_eq!(layout.table_tab, TableTab::Positions);
}

#[test]
fn layout_round_trips_and_sanitizes() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let requested = LayoutPrefs {
        window_width: 900,
        window_height: 800,
        window_maximized: true,
        watch_open: false,
        watch_width: 50,
        watch_scroll: -5,
        table_open: true,
        table_height: 9000,
        table_width: 100,
        table_tab: TableTab::Orders,
        selected_list: " Growth ".to_string(),
    };
    save_layout(&options, requested.clone());

    let raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(raw.contains("[layout]"));
    assert!(raw.contains("table_tab = \"orders\""));
    assert!(raw.contains("selected_list = \"Growth\""));

    let layout = load(&options).layout;
    assert_eq!(layout, requested.clone().sanitized());
    assert_eq!(layout.watch_width, LayoutPrefs::WATCH_MIN);
    assert_eq!(layout.watch_scroll, 0);
    assert_eq!(layout.table_height, LayoutPrefs::TABLE_MAX);
    assert_eq!(layout.table_width, LayoutPrefs::TABLE_MIN);
    assert!(layout.window_maximized);
    assert_eq!(layout.table_tab, TableTab::Orders);
    assert_eq!(layout.selected_list, "Growth");
}

#[test]
fn layout_partial_and_unknown_values_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(
        dir.path().join("ui.toml"),
        "look = \"tradingview\"\n[layout]\ntable_tab = \"sideways\"\nmystery = 1\n",
    )
    .unwrap();
    let layout = load(&options).layout;
    assert_eq!(layout.table_tab, TableTab::Positions);
    assert!(!layout.table_open);
    assert!(!layout.watch_open);
    assert_eq!(layout.window_width, 1200);
}

#[test]
fn watchlist_name_matches_case_insensitively() {
    let layout = LayoutPrefs {
        selected_list: "growth".to_string(),
        ..LayoutPrefs::default()
    };
    let lists = [list("Main", &["SPY"]), list("Growth", &["NVDA"])];
    assert_eq!(layout.watchlist_name(&lists).as_deref(), Some("Growth"));
    let missing = LayoutPrefs {
        selected_list: "Gone".to_string(),
        ..LayoutPrefs::default()
    };
    assert_eq!(missing.watchlist_name(&lists), None);
}
