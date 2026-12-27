use super::*;

fn filter(field: ScreenField, op: FilterOp, value: ScreenValue) -> ScreenFilter {
    ScreenFilter { field, op, value }
}

#[test]
fn parses_field_and_operation_aliases() {
    assert_eq!(
        ScreenField::parse("market cap"),
        Some(ScreenField::MarketCap)
    );
    assert_eq!(ScreenField::parse("P/E"), Some(ScreenField::Pe));
    assert_eq!(
        ScreenField::parse("yield"),
        Some(ScreenField::DividendYield)
    );
    assert_eq!(
        ScreenField::parse("rvol"),
        Some(ScreenField::RelativeVolume)
    );
    assert_eq!(
        ScreenField::parse("52w high"),
        Some(ScreenField::Week52High)
    );
    assert_eq!(
        ScreenField::parse("off-high"),
        Some(ScreenField::FromWeek52High)
    );
    assert_eq!(
        ScreenField::parse("macd hist"),
        Some(ScreenField::MacdHistogram)
    );
    assert_eq!(ScreenField::parse("1m return"), Some(ScreenField::Return1M));
    assert_eq!(ScreenField::parse("Perf.3M"), Some(ScreenField::Return3M));
    assert_eq!(ScreenField::parse("6m return"), Some(ScreenField::Return6M));
    assert_eq!(ScreenField::parse("Perf.1Y"), Some(ScreenField::Return1Y));
    assert_eq!(ScreenField::parse("excess_1y"), Some(ScreenField::Excess1Y));
    assert_eq!(ScreenField::parse("1m vs spy"), Some(ScreenField::Excess1M));
    assert_eq!(ScreenField::parse("3m-vs-spy"), Some(ScreenField::Excess3M));
    assert_eq!(ScreenField::parse("alpha_6m"), Some(ScreenField::Excess6M));
    assert_eq!(ScreenField::parse("nope"), None);
    assert_eq!(FilterOp::parse(">"), Some(FilterOp::Greater));
    assert_eq!(FilterOp::parse("below"), Some(FilterOp::Less));
    assert_eq!(FilterOp::parse("range"), Some(FilterOp::Between));
    assert_eq!(FilterOp::parse("nope"), None);
}

#[test]
fn validates_filter_shapes() {
    assert!(filter(
        ScreenField::MarketCap,
        FilterOp::Greater,
        ScreenValue::number(1e9)
    )
    .validate()
    .is_ok());
    assert!(filter(
        ScreenField::Pe,
        FilterOp::Between,
        ScreenValue::range(5.0, 25.0)
    )
    .validate()
    .is_ok());
    assert!(filter(
        ScreenField::Pe,
        FilterOp::Between,
        ScreenValue::range(25.0, 5.0)
    )
    .validate()
    .is_err());
    assert!(filter(
        ScreenField::Sector,
        FilterOp::Equals,
        ScreenValue::text("Finance")
    )
    .validate()
    .is_ok());
    assert!(filter(
        ScreenField::Sector,
        FilterOp::Greater,
        ScreenValue::number(1.0)
    )
    .validate()
    .is_err());
    assert!(filter(
        ScreenField::Price,
        FilterOp::Equals,
        ScreenValue::text("cheap")
    )
    .validate()
    .is_err());
    assert!(filter(
        ScreenField::Price,
        FilterOp::Greater,
        ScreenValue::number(f64::NAN)
    )
    .validate()
    .is_err());
}

#[test]
fn normalizes_bounds_and_drops_bad_filters() {
    let query = ScreenQuery {
        filters: vec![
            filter(
                ScreenField::MarketCap,
                FilterOp::Greater,
                ScreenValue::number(1e9),
            ),
            filter(
                ScreenField::Sector,
                FilterOp::Greater,
                ScreenValue::number(1.0),
            ),
        ],
        limit: 9_999,
        offset: 99_999,
        ..ScreenQuery::default()
    }
    .normalize();
    assert_eq!(query.filters.len(), 1);
    assert_eq!(query.limit, MAX_SCREEN_LIMIT);
    assert_eq!(query.offset, MAX_SCREEN_OFFSET);
    assert!(query.validate().is_ok());
}

#[test]
fn all_fields_are_unique_and_the_new_windows_stay_local() {
    let mut seen = Vec::new();
    for field in ScreenField::ALL {
        assert!(!seen.contains(&field), "{field:?} is listed twice");
        seen.push(field);
    }
    assert_eq!(ScreenField::ALL.len(), 33);
    for field in [
        ScreenField::Return6M,
        ScreenField::Return1Y,
        ScreenField::Excess1M,
        ScreenField::Excess3M,
        ScreenField::Excess6M,
        ScreenField::Excess1Y,
    ] {
        assert!(field.is_local_only(), "{field:?} should be local-only");
        assert!(field.is_numeric());
    }
    let query = ScreenQuery {
        sort: ScreenSort {
            field: ScreenField::Excess1Y,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(query.validate_for(ScreenProvider::Local).is_ok());
    assert!(query
        .validate_for(ScreenProvider::TradingView)
        .unwrap_err()
        .contains("only available in the local screener"));
}

#[test]
fn provider_capabilities_match_the_engines() {
    let raw = ScreenQuery {
        filters: vec![filter(
            ScreenField::RelativeVolume,
            FilterOp::Greater,
            ScreenValue::number(1.0),
        )],
        sort: ScreenSort {
            field: ScreenField::Week52High,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(raw.validate_for(ScreenProvider::TradingView).is_ok());
    assert!(raw.validate_for(ScreenProvider::Local).is_ok());

    let derived = ScreenQuery {
        filters: vec![filter(
            ScreenField::PriceVsSma50,
            FilterOp::Greater,
            ScreenValue::number(0.0),
        )],
        sort: ScreenSort {
            field: ScreenField::Price,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(derived.validate_for(ScreenProvider::Local).is_ok());
    assert!(derived
        .validate_for(ScreenProvider::TradingView)
        .unwrap_err()
        .contains("only available in the local screener"));

    let fundamental = ScreenQuery {
        filters: vec![filter(
            ScreenField::MarketCap,
            FilterOp::Greater,
            ScreenValue::number(1e9),
        )],
        sort: ScreenSort {
            field: ScreenField::Price,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(fundamental
        .validate_for(ScreenProvider::Local)
        .unwrap_err()
        .contains("not available in the local screener"));
    assert!(fundamental
        .validate_for_with(ScreenProvider::Local, false)
        .is_err());
    assert!(fundamental
        .validate_for_with(ScreenProvider::Local, true)
        .is_ok());
    // TradingView ignores the local capability flag.
    assert!(fundamental
        .validate_for_with(ScreenProvider::TradingView, false)
        .is_ok());

    let recommendation = ScreenQuery {
        filters: vec![filter(
            ScreenField::Recommendation,
            FilterOp::Greater,
            ScreenValue::number(0.1),
        )],
        sort: ScreenSort {
            field: ScreenField::Recommendation,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(recommendation
        .validate_for_with(ScreenProvider::Local, true)
        .unwrap_err()
        .contains("not available in the local screener"));
    assert!(recommendation
        .validate_for(ScreenProvider::TradingView)
        .is_ok());
}

#[test]
fn fundamentals_source_round_trips_and_parses_aliases() {
    for source in FundamentalsSource::ALL {
        assert_eq!(FundamentalsSource::parse(source.as_str()), Some(source));
    }
    assert_eq!(
        FundamentalsSource::parse(" Fh "),
        Some(FundamentalsSource::Finnhub)
    );
    assert_eq!(
        FundamentalsSource::parse("TV"),
        Some(FundamentalsSource::TradingView)
    );
    assert_eq!(
        FundamentalsSource::parse("off"),
        Some(FundamentalsSource::None)
    );
    assert_eq!(FundamentalsSource::parse("bogus"), None);
    assert!(FundamentalsSource::Finnhub.requires_key());
    assert!(!FundamentalsSource::TradingView.requires_key());
    assert!(!FundamentalsSource::None.is_enabled());
}

#[test]
fn uses_fundamentals_tracks_filters_and_sort() {
    let plain = ScreenQuery {
        filters: vec![filter(
            ScreenField::Price,
            FilterOp::Greater,
            ScreenValue::number(5.0),
        )],
        sort: ScreenSort {
            field: ScreenField::Volume,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(!plain.uses_fundamentals());

    let mut by_cap = plain.clone();
    by_cap.filters.push(filter(
        ScreenField::MarketCap,
        FilterOp::Greater,
        ScreenValue::number(1e9),
    ));
    assert!(by_cap.uses_fundamentals());

    let mut by_pe = plain;
    by_pe.sort.field = ScreenField::Pe;
    assert!(by_pe.uses_fundamentals());
}

#[test]
fn rejects_zero_limit() {
    let query = ScreenQuery {
        limit: 0,
        ..ScreenQuery::default()
    };
    assert!(query.validate().is_err());
}

#[test]
fn plain_symbols_and_chartability() {
    let mut row = ScreenRow {
        symbol: "NASDAQ:AAPL".to_string(),
        ..ScreenRow::default()
    };
    assert_eq!(row.plain_symbol(), "AAPL");
    assert!(row.chartable());
    row.symbol = "NYSE:BRK.B".to_string();
    assert_eq!(row.plain_symbol(), "BRK.B");
    assert!(row.chartable());
    row.symbol = "NYSE:BML/PL".to_string();
    assert!(!row.chartable());
    row.symbol = "OTC:ABCD".to_string();
    assert!(row.chartable());
    row.symbol = String::new();
    assert!(!row.chartable());
}

#[test]
fn saved_screen_names_are_trimmed_and_bounded() {
    assert_eq!(
        SavedScreen::clean_name("  Large caps  ").as_deref(),
        Some("Large caps")
    );
    assert_eq!(SavedScreen::clean_name("   "), None);
    assert_eq!(SavedScreen::clean_name("a\u{0}b"), Some("ab".to_string()));
    assert_eq!(SavedScreen::clean_name(&"x".repeat(100)).unwrap().len(), 60);
}

#[test]
fn parses_human_amounts() {
    assert_eq!(parse_amount("").unwrap(), None);
    assert_eq!(parse_amount("10b").unwrap(), Some(10e9));
    assert_eq!(parse_amount(" 1.5M ").unwrap(), Some(1.5e6));
    assert_eq!(parse_amount("$1,000").unwrap(), Some(1000.0));
    assert_eq!(parse_amount("2e9").unwrap(), Some(2e9));
    assert!(parse_amount("abc").is_err());
    assert!(parse_amount("-5").is_err());
}

#[test]
fn builds_range_and_one_sided_filters() {
    let input = ScreenInput {
        min_cap: Some(1e9),
        max_cap: Some(5e11),
        min_rsi: Some(20.0),
        max_rsi: Some(40.0),
        min_volume: Some(1e6),
        max_pe: Some(25.0),
        sector: Some("Finance".to_string()),
        ..ScreenInput::new()
    };
    let query = build_query(&input);
    assert!(query.validate().is_ok());
    assert_eq!(query.filters.len(), 5);
    assert!(query.filters.iter().any(|filter| {
        filter.field == ScreenField::MarketCap
            && filter.op == FilterOp::Between
            && filter.value == ScreenValue::range(1e9, 5e11)
    }));
    assert!(query
        .filters
        .iter()
        .any(|filter| filter.field == ScreenField::Rsi && filter.op == FilterOp::Between));
    assert!(query.filters.iter().any(|filter| {
        filter.field == ScreenField::Sector && filter.value == ScreenValue::text("Finance")
    }));
}

#[test]
fn swaps_inverted_bounds() {
    let input = ScreenInput {
        min_price: Some(50.0),
        max_price: Some(10.0),
        ..ScreenInput::new()
    };
    let query = build_query(&input);
    assert!(query.filters.iter().any(|filter| {
        filter.field == ScreenField::Price && filter.value == ScreenValue::range(10.0, 50.0)
    }));
}

#[test]
fn ignores_the_placeholder_sector() {
    let input = ScreenInput {
        sector: Some("Any sector".to_string()),
        ..ScreenInput::new()
    };
    assert!(build_query(&input).filters.is_empty());
}

#[test]
fn formats_compact_numbers() {
    assert_eq!(format_amount(Some(1.5e12)), "1.50T");
    assert_eq!(format_amount(Some(502.62e9)), "502.62B");
    assert_eq!(format_amount(Some(34_402_399.0)), "34.40M");
    assert_eq!(format_amount(None), "—");
    assert_eq!(format_price(Some(345.876)), "$345.88");
    assert_eq!(format_percent(Some(-0.28)), "-0.28%");
    assert_eq!(format_percent(Some(1.2)), "+1.20%");
}

#[test]
fn provider_parses_and_defaults_to_tradingview() {
    assert_eq!(ScreenProvider::default(), ScreenProvider::TradingView);
    assert_eq!(
        ScreenProvider::parse("tv"),
        Some(ScreenProvider::TradingView)
    );
    assert_eq!(
        ScreenProvider::parse("trading_view"),
        Some(ScreenProvider::TradingView)
    );
    assert_eq!(ScreenProvider::parse("alpaca"), Some(ScreenProvider::Local));
    assert_eq!(ScreenProvider::parse("local"), Some(ScreenProvider::Local));
    assert_eq!(ScreenProvider::parse("nope"), None);
}

#[test]
fn local_rejects_fundamentals_and_unsupported_sorts() {
    let query = ScreenQuery {
        filters: vec![filter(
            ScreenField::MarketCap,
            FilterOp::Greater,
            ScreenValue::number(1e9),
        )],
        ..ScreenQuery::default()
    };
    assert!(query.validate_for(ScreenProvider::TradingView).is_ok());
    assert!(query.validate_for(ScreenProvider::Local).is_err());

    let query = ScreenQuery {
        sort: ScreenSort {
            field: ScreenField::MarketCap,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(query.validate_for(ScreenProvider::Local).is_err());

    let query = ScreenQuery {
        filters: vec![filter(
            ScreenField::Price,
            FilterOp::Greater,
            ScreenValue::number(5.0),
        )],
        sort: ScreenSort {
            field: ScreenField::Price,
            descending: true,
        },
        ..ScreenQuery::default()
    };
    assert!(query.validate_for(ScreenProvider::Local).is_ok());
}

#[test]
fn legacy_saved_screens_default_to_tradingview() {
    let raw = r#"{"name":"Legacy","query":{"filters":[],"sort":{"field":"price","descending":true},"limit":10,"offset":0}}"#;
    let screen: SavedScreen = serde_json::from_str(raw).unwrap();
    assert_eq!(screen.provider, ScreenProvider::TradingView);
}

#[test]
fn screen_results_default_to_tradingview_when_provider_is_missing() {
    let result: ScreenResult = serde_json::from_str(r#"{"total":0,"rows":[]}"#).unwrap();
    assert_eq!(result.provider, ScreenProvider::TradingView);
}

#[test]
fn webull_accepts_only_its_verified_fields_and_market_cap_order() {
    let query = |filters: Vec<ScreenFilter>, sort: ScreenSort| ScreenQuery {
        filters,
        sort,
        ..ScreenQuery::default()
    };
    let price = ScreenFilter {
        field: ScreenField::Price,
        op: FilterOp::Between,
        value: ScreenValue::Range([10.0, 100.0]),
    };
    let pe = ScreenFilter {
        field: ScreenField::Pe,
        op: FilterOp::Less,
        value: ScreenValue::Number(30.0),
    };
    let market = ScreenSort {
        field: ScreenField::MarketCap,
        descending: true,
    };
    assert!(query(vec![price.clone()], market)
        .validate_for(ScreenProvider::Webull)
        .is_ok());
    // P/E is not one of the guest route's verified rules.
    assert!(query(vec![price.clone(), pe], market)
        .validate_for(ScreenProvider::Webull)
        .unwrap_err()
        .contains("not available in the Webull screener"));
    // Only a highest-first market-cap order is served.
    let by_volume = ScreenSort {
        field: ScreenField::Volume,
        descending: true,
    };
    assert!(query(vec![price.clone()], by_volume)
        .validate_for(ScreenProvider::Webull)
        .is_err());
    let ascending = ScreenSort {
        field: ScreenField::MarketCap,
        descending: false,
    };
    assert!(query(vec![price], ascending)
        .validate_for(ScreenProvider::Webull)
        .is_err());
    // There is no page cursor, so an offset cannot be served.
    let mut paged = query(Vec::new(), market);
    paged.offset = 100;
    assert!(paged.validate_for(ScreenProvider::Webull).is_err());
}
