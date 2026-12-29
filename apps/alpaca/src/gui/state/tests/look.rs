use super::*;

#[test]
fn look_parses_known_values_and_defaults_to_classic() {
    assert_eq!(Look::default(), Look::Classic);
    assert_eq!(Look::parse("classic"), Some(Look::Classic));
    assert_eq!(Look::parse("TradingView"), Some(Look::TradingView));
    assert_eq!(Look::parse("tv"), Some(Look::TradingView));
    assert_eq!(Look::parse("nope"), None);
}

#[test]
fn look_labels_and_storage_names_are_stable() {
    assert_eq!(Look::Classic.as_str(), "classic");
    assert_eq!(Look::TradingView.as_str(), "tradingview");
    assert_eq!(Look::Classic.label(), "Classic");
    assert_eq!(Look::TradingView.label(), "TradingView-style");
    assert_eq!(Look::ALL.len(), 2);
}

#[test]
fn look_unknown_or_empty_value_falls_back_to_classic() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(dir.path().join("ui.toml"), "look = \"neon\"\n").unwrap();
    assert_eq!(load(&options).look, Look::Classic);
    std::fs::write(dir.path().join("ui.toml"), "look = \"\"\n").unwrap();
    assert_eq!(load(&options).look, Look::Classic);
}

#[test]
fn look_round_trips_through_ui_toml() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    save(
        &options,
        &Snapshot {
            watchlists: &[list("Main", &["SPY"])],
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
            theme: "tradingview",
            look: Look::TradingView,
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
            layout: LayoutPrefs::default(),
            chart_candle_offset: 0,
        },
    )
    .unwrap();

    let state = load(&options);
    assert_eq!(state.look, Look::TradingView);
    assert_eq!(state.theme, "tradingview");
    let raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(raw.contains("look = \"tradingview\""), "{raw}");

    std::fs::write(dir.path().join("ui.toml"), "theme = \"dark\"\n").unwrap();
    assert_eq!(load(&options).look, Look::Classic);
}
