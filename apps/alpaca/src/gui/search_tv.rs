//! Asynchronous TradingView asset search, independent of GTK widgets.

use super::search::{SearchCategory, SearchHit, SEARCH_RESULT_LIMIT};
use alpa_client::{NetworkMonitor, NetworkSource, NetworkTap};
use std::sync::Arc;
use std::time::Instant;

const CANDIDATE_LIMIT: usize = 100;

/// Run one provider search on a worker thread. The modal owns debounce and
/// generation checks, so a stale response can be discarded before rendering.
pub(crate) fn schedule(
    query: String,
    network: Arc<NetworkMonitor>,
    category: SearchCategory,
) -> async_channel::Receiver<Vec<SearchHit>> {
    let (tx, rx) = async_channel::bounded::<Vec<SearchHit>>(1);
    std::thread::spawn(move || {
        let started = Instant::now();
        let tap = NetworkTap::new(&network);
        tap.http_request(
            NetworkSource::TradingViewHttp,
            "GET",
            alpa_tradingview::SEARCH_URL,
            1,
        );
        let search = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| {
                runtime
                    .block_on(alpa_tradingview::search(&query, CANDIDATE_LIMIT))
                    .map_err(|error| error.to_string())
            });
        let duration = started.elapsed().as_millis() as u64;
        let hits = match search {
            Ok(hits) => {
                tap.http_response(
                    NetworkSource::TradingViewHttp,
                    "GET",
                    alpa_tradingview::SEARCH_URL,
                    200,
                    duration,
                    &[],
                    1,
                );
                dedup_hits(hits, category)
            }
            Err(error) => {
                tap.http_error(
                    NetworkSource::TradingViewHttp,
                    "GET",
                    alpa_tradingview::SEARCH_URL,
                    1,
                    duration,
                    &error,
                );
                Vec::new()
            }
        };
        let _ = tx.send_blocking(hits);
    });
    rx
}

fn dedup_hits(hits: Vec<alpa_tradingview::SearchHit>, category: SearchCategory) -> Vec<SearchHit> {
    let mut seen = std::collections::HashSet::new();
    let mut output = Vec::new();
    for hit in hits {
        let Some(hit_category) = SearchCategory::from_kind(&hit.kind) else {
            continue;
        };
        if category != SearchCategory::All && category != hit_category {
            continue;
        }
        let symbol = display_symbol(&hit);
        if symbol.is_empty() || !seen.insert(symbol.to_ascii_uppercase()) {
            continue;
        }
        let tail = hit
            .symbol
            .rsplit(':')
            .next()
            .unwrap_or(&hit.symbol)
            .to_string();
        let ticker = if symbol.contains('/') {
            symbol.clone()
        } else {
            tail
        };
        output.push(SearchHit {
            symbol,
            ticker,
            name: hit_name(&hit),
            category: hit_category,
            exchange: hit.exchange.clone(),
            provider: hit
                .provider
                .clone()
                .unwrap_or_else(|| "TradingView".to_string()),
            webull: None,
        });
        if output.len() >= SEARCH_RESULT_LIMIT {
            break;
        }
    }
    output
}

/// Prefer a symbol both providers understand: US listings drop the exchange
/// prefix and crypto pairs use Alpaca's slash form. Other listings stay
/// exchange-qualified so TradingView can resolve them.
fn display_symbol(hit: &alpa_tradingview::SearchHit) -> String {
    let tail = hit
        .symbol
        .rsplit(':')
        .next()
        .unwrap_or(&hit.symbol)
        .to_string();
    if hit.kind.eq_ignore_ascii_case("crypto") || hit.kind.eq_ignore_ascii_case("spot") {
        let upper = tail.to_ascii_uppercase();
        if let Some(base) = upper.strip_suffix("USD") {
            if !base.is_empty() && !base.ends_with('T') {
                return format!("{base}/USD");
            }
        }
    }
    chart_symbol(&hit.exchange, &tail, &hit.symbol)
}

/// The symbol form AlpaCanvas should chart. US major listings drop the
/// exchange prefix; every other listing stays exchange-qualified so TradingView
/// resolves the intended venue.
pub(crate) fn chart_symbol(exchange: &str, ticker: &str, symbol: &str) -> String {
    match exchange.to_ascii_uppercase().as_str() {
        "NASDAQ" | "NYSE" | "AMEX" | "ARCA" | "NYSE ARCA" | "BATS" | "CBOE" => ticker.to_string(),
        _ => symbol.to_string(),
    }
}

fn hit_name(hit: &alpa_tradingview::SearchHit) -> String {
    let name = if hit.description.trim().is_empty() {
        hit.name.trim()
    } else {
        hit.description.trim()
    };
    if name.is_empty() {
        hit.exchange.trim().to_string()
    } else {
        name.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(
        symbol: &str,
        exchange: &str,
        kind: &str,
        description: &str,
    ) -> alpa_tradingview::SearchHit {
        alpa_tradingview::SearchHit {
            symbol: symbol.to_string(),
            name: symbol.to_string(),
            description: description.to_string(),
            exchange: exchange.to_string(),
            kind: kind.to_string(),
            provider: None,
        }
    }

    #[test]
    fn maps_us_and_crypto_symbols_to_provider_neutral_forms() {
        assert_eq!(
            display_symbol(&hit("NASDAQ:AAPL", "NASDAQ", "stock", "Apple Inc.")),
            "AAPL"
        );
        assert_eq!(
            display_symbol(&hit("CRYPTO:BTCUSD", "CRYPTO", "spot", "Bitcoin")),
            "BTC/USD"
        );
        assert_eq!(
            display_symbol(&hit("TSX:SHOP", "TSX", "stock", "Shopify")),
            "TSX:SHOP"
        );
        // USDT pairs are not Alpaca symbols; keep the exchange-qualified form.
        assert_eq!(
            display_symbol(&hit("CRYPTO:BTCUSDT", "CRYPTO", "crypto", "Bitcoin")),
            "CRYPTO:BTCUSDT"
        );
    }

    #[test]
    fn deduplicates_after_mapping_and_preserves_metadata() {
        let hits = vec![
            hit("NASDAQ:AAPL", "NASDAQ", "stock", "Apple Inc."),
            hit("BATS:AAPL", "BATS", "stock", "Apple Inc."),
            hit("CRYPTO:BTCUSD", "CRYPTO", "crypto", "Bitcoin"),
        ];
        let mapped = dedup_hits(hits, SearchCategory::All);
        assert_eq!(mapped.len(), 2);
        assert_eq!(mapped[0].symbol, "AAPL");
        assert_eq!(mapped[0].ticker, "AAPL");
        assert_eq!(mapped[0].exchange, "NASDAQ");
        assert_eq!(mapped[0].category, SearchCategory::Stocks);
        assert_eq!(mapped[0].provider, "TradingView");
        assert_eq!(mapped[1].symbol, "BTC/USD");
        assert_eq!(mapped[1].ticker, "BTC/USD");
        assert_eq!(mapped[1].category, SearchCategory::Crypto);
    }

    #[test]
    fn filters_non_chartable_asset_classes() {
        let hits = vec![
            hit("ICEEUR:89A", "ICEEUR", "futures", "Apple futures"),
            hit("MUN:US37833BW9", "MUN", "bond", "Apple bond"),
            hit("NASDAQ:AAPL", "NASDAQ", "stock", "Apple Inc."),
        ];
        let mapped = dedup_hits(hits, SearchCategory::All);
        assert_eq!(mapped.len(), 1);
        assert_eq!(mapped[0].symbol, "AAPL");
    }

    #[test]
    fn filters_category_before_truncating_results() {
        let mut hits: Vec<_> = (0..SEARCH_RESULT_LIMIT + 10)
            .map(|index| {
                hit(
                    &format!("NASDAQ:S{index}"),
                    "NASDAQ",
                    "stock",
                    "Example stock",
                )
            })
            .collect();
        hits.push(hit("CRYPTO:BTCUSD", "CRYPTO", "crypto", "Bitcoin"));

        let mapped = dedup_hits(hits, SearchCategory::Crypto);
        assert_eq!(mapped.len(), 1);
        assert_eq!(mapped[0].symbol, "BTC/USD");
    }

    #[test]
    fn maps_supported_categories() {
        assert_eq!(
            SearchCategory::from_kind("dr"),
            Some(SearchCategory::Stocks)
        );
        assert_eq!(
            SearchCategory::from_kind("fund"),
            Some(SearchCategory::Funds)
        );
        assert_eq!(
            SearchCategory::from_kind("spot"),
            Some(SearchCategory::Crypto)
        );
        assert_eq!(SearchCategory::from_kind("futures"), None);
        assert_eq!(SearchCategory::from_kind("bond"), None);
    }
}
