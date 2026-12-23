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
        &[list("Main", &["SPY"])],
        "SPY",
        Timeframe::Day1,
        Feed::Iex,
        MarketDataSource::Alpaca,
        30,
        10,
        60,
        true,
        false,
        true,
        MotionPrefs::default(),
        ChartView::Chart,
        EquityRange::default(),
        false,
        false,
        100,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        false,
        "tradingview",
        Look::TradingView,
        FontPreset::default(),
        NumericFont::default(),
        LogoProvider::default(),
        WatchColumns::default(),
        true,
        WatchSort::default(),
        &[],
        &NewsPrefs::default(),
        &[],
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
        LayoutPrefs::default(),
        0,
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
