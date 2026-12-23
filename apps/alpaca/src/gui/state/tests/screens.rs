use super::*;

#[test]
fn round_trips_saved_screens() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let screen = SavedScreen {
        name: "Large caps".to_string(),
        provider: alpa_domain::ScreenProvider::TradingView,
        query: ScreenQuery {
            filters: vec![ScreenFilter {
                field: ScreenField::MarketCap,
                op: FilterOp::Greater,
                value: ScreenValue::number(1e9),
            }],
            sort: ScreenSort {
                field: ScreenField::Pe,
                descending: false,
            },
            limit: 50,
            offset: 0,
        },
    };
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
        std::slice::from_ref(&screen),
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
        LayoutPrefs::default(),
        0,
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.screens.len(), 1);
    assert_eq!(state.screens[0].name, "Large caps");
    assert_eq!(state.screens[0].query, screen.query);
    let raw = std::fs::read_to_string(dir.path().join("ui.toml")).unwrap();
    assert!(raw.contains("Large caps"));
    assert!(raw.contains("market_cap"));
}

#[test]
fn saved_screens_are_capped_and_deduplicated() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let screens = (0..(MAX_SAVED_SCREENS + 3))
        .map(|index| SavedScreen {
            name: format!("Screen {index}"),
            query: ScreenQuery::default(),
            provider: alpa_domain::ScreenProvider::TradingView,
        })
        .collect::<Vec<_>>();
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
        &screens,
        ScreenProvider::default(),
        FundamentalsSource::default(),
        crate::gui::chart_style::ChartStyle::default(),
        LayoutPrefs::default(),
        0,
    )
    .unwrap();
    let state = load(&options);
    assert_eq!(state.screens.len(), MAX_SAVED_SCREENS);
    let names = state
        .screens
        .iter()
        .map(|screen| screen.name.to_ascii_lowercase())
        .collect::<Vec<_>>();
    let unique = names.iter().collect::<std::collections::HashSet<_>>();
    assert_eq!(names.len(), unique.len());
}
