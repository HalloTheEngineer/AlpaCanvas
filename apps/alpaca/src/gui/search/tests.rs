use super::*;

fn asset(symbol: &str, name: &str, asset_class: &str) -> Asset {
    Asset {
        symbol: symbol.to_string(),
        name: name.to_string(),
        asset_class: asset_class.to_string(),
        exchange: if asset_class == "crypto" {
            "CRYPTO"
        } else {
            "NASDAQ"
        }
        .to_string(),
        status: "active".to_string(),
        tradable: true,
        fractionable: true,
    }
}

fn hit(symbol: &str, provider: &str) -> SearchHit {
    SearchHit {
        symbol: symbol.to_string(),
        ticker: symbol.to_string(),
        name: "Example".to_string(),
        category: SearchCategory::Stocks,
        exchange: "NASDAQ".to_string(),
        provider: provider.to_string(),
        webull: None,
    }
}

#[test]
fn provider_hits_append_without_duplicating_local_results() {
    let local = vec![hit("AAPL", "Alpaca")];
    let merged = merge_hits(&local, vec![hit("AAPL", "Webull"), hit("AAOI", "Webull")]);
    assert_eq!(
        merged
            .iter()
            .map(|hit| (hit.symbol.as_str(), hit.provider.as_str()))
            .collect::<Vec<_>>(),
        vec![("AAPL", "Alpaca"), ("AAOI", "Webull")]
    );
    // Local ranking stays first, and the list never exceeds the limit.
    let merged = merge_hits(
        &[],
        (0..SEARCH_RESULT_LIMIT + 5)
            .map(|index| hit(&format!("S{index}"), "Webull"))
            .collect(),
    );
    assert_eq!(merged.len(), SEARCH_RESULT_LIMIT);
}

#[test]
fn category_filter_precedes_the_result_limit() {
    let mut assets: Vec<_> = (0..SEARCH_RESULT_LIMIT + 10)
        .map(|index| asset(&format!("S{index}"), "Example asset", "us_equity"))
        .collect();
    assets.push(asset("BTC/USD", "Example asset crypto", "crypto"));

    let crypto = search_hits_filtered(
        "example",
        &assets,
        &[],
        SearchCategory::Crypto,
        SEARCH_RESULT_LIMIT,
    );
    assert_eq!(crypto.len(), 1);
    assert_eq!(crypto[0].symbol, "BTC/USD");

    let all = search_hits_filtered(
        "example",
        &assets,
        &[],
        SearchCategory::All,
        SEARCH_RESULT_LIMIT,
    );
    assert_eq!(all.len(), SEARCH_RESULT_LIMIT);
}

#[test]
fn equivalent_us_listings_deduplicate_with_asset_metadata() {
    let assets = vec![asset("AAPL", "Apple Inc.", "us_equity")];
    let watchlists = vec![ui_state::Watchlist::new(
        1,
        "Main",
        vec!["NASDAQ:AAPL".to_string()],
    )];

    let hits = search_hits_filtered(
        "apple",
        &assets,
        &watchlists,
        SearchCategory::All,
        SEARCH_RESULT_LIMIT,
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].symbol, "AAPL");
    assert_eq!(hits[0].name, "Apple Inc.");
    assert_eq!(hits[0].exchange, "NASDAQ");
    assert_eq!(hits[0].provider, "Alpaca");
}

#[test]
fn equivalent_crypto_listings_deduplicate_with_asset_metadata() {
    let assets = vec![asset("BTC/USD", "Bitcoin", "crypto")];
    let watchlists = vec![ui_state::Watchlist::new(
        1,
        "Main",
        vec!["CRYPTO:BTCUSD".to_string()],
    )];

    let hits = search_hits_filtered(
        "bitcoin",
        &assets,
        &watchlists,
        SearchCategory::All,
        SEARCH_RESULT_LIMIT,
    );
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].symbol, "BTC/USD");
    assert_eq!(hits[0].category, SearchCategory::Crypto);
    assert_eq!(hits[0].exchange, "CRYPTO");
    assert_eq!(hits[0].provider, "Alpaca");
}

#[test]
fn unsupported_watchlisted_asset_classes_are_omitted() {
    let assets = vec![asset("US37833BW9", "Apple bond", "bond")];
    let watchlists = vec![ui_state::Watchlist::new(
        1,
        "Main",
        vec!["US37833BW9".to_string()],
    )];

    let hits = search_hits_filtered(
        "apple",
        &assets,
        &watchlists,
        SearchCategory::All,
        SEARCH_RESULT_LIMIT,
    );
    assert!(hits.is_empty());
}
