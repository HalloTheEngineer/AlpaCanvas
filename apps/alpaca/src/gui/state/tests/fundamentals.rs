use super::*;

#[test]
fn local_fundamentals_default_to_off_and_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    // A state file written before 0.42.0 has no key and stays off.
    fs::write(dir.path().join("ui.toml"), "timeframe = \"1Day\"\n").unwrap();
    let state = load(&options);
    assert_eq!(state.local_fundamentals, FundamentalsSource::None);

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
        EquityRange::preset(PortfolioRange::Month),
        false,
        false,
        100,
        false,
        100,
        EquityViewPrefs::default(),
        &Keybinds::default(),
        false,
        "dark",
        Look::Classic,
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
        FundamentalsSource::TradingView,
        crate::gui::chart_style::ChartStyle::default(),
        LayoutPrefs::default(),
        0,
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.local_fundamentals, FundamentalsSource::TradingView);
    let raw = fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(
        raw.contains("local_fundamentals = \"tradingview\""),
        "{raw}"
    );

    assert_eq!(
        FundamentalsSource::parse("nope"),
        None,
        "unknown values fall back to off on load"
    );
    // A malformed value never enables an unofficial network source.
    fs::write(
        dir.path().join("ui.toml"),
        "local_fundamentals = \"bogus\"\n",
    )
    .unwrap();
    assert_eq!(load(&options).local_fundamentals, FundamentalsSource::None);
}
