//! Asynchronous TradingView symbol search for the GUI.

use super::search::{clear_search_results, short_name, show_search_results, SearchHit};
use super::*;
use alpa_client::{NetworkSource, NetworkTap};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct TvSearchState {
    generation: StdCell<u64>,
}

/// Debounce a TradingView search and show the results if it is still current.
#[allow(clippy::too_many_arguments)]
pub(crate) fn schedule(
    state: Rc<TvSearchState>,
    entry: gtk4::Entry,
    menu: gtk4::Box,
    overlay: gtk4::Overlay,
    list: ListBox,
    hits: Rc<RefCell<Vec<SearchHit>>>,
    index: Rc<StdCell<usize>>,
    network: std::sync::Arc<alpa_client::NetworkMonitor>,
) {
    let query = entry.text().trim().to_string();
    clear_search_results(&menu, &hits, &index);
    if query.is_empty() {
        return;
    }
    let generation = state.generation.get().wrapping_add(1);
    state.generation.set(generation);

    glib::timeout_add_local_once(Duration::from_millis(180), move || {
        if state.generation.get() != generation {
            return;
        }
        let query_for_worker = query.clone();
        let (tx, rx) = async_channel::bounded::<Vec<SearchHit>>(1);
        let tap = NetworkTap::new(&network);
        std::thread::spawn(move || {
            let started = Instant::now();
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
                        .block_on(alpa_tradingview::search(&query_for_worker, 8))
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
                    dedup_hits(hits)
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

        let state = state.clone();
        let entry = entry.clone();
        let menu = menu.clone();
        let overlay = overlay.clone();
        let list = list.clone();
        let hits = hits.clone();
        let index = index.clone();
        glib::spawn_future_local(async move {
            let Ok(matches) = rx.recv().await else {
                return;
            };
            if state.generation.get() != generation || entry.text().trim() != query {
                return;
            }
            show_search_results(&entry, &menu, &overlay, &list, &hits, &index, matches);
        });
    });
}

fn dedup_hits(hits: Vec<alpa_tradingview::SearchHit>) -> Vec<SearchHit> {
    let mut seen = HashSet::new();
    let mut output = Vec::new();
    for hit in hits {
        if !chartable(&hit.kind) {
            continue;
        }
        let symbol = display_symbol(&hit);
        if symbol.is_empty() || !seen.insert(symbol.to_ascii_uppercase()) {
            continue;
        }
        output.push(SearchHit {
            symbol,
            name: hit_name(&hit),
        });
        if output.len() >= 8 {
            break;
        }
    }
    output
}

/// Keep the search aligned with the app's equity and crypto scope.
fn chartable(kind: &str) -> bool {
    matches!(
        kind.to_ascii_lowercase().as_str(),
        "stock" | "crypto" | "spot" | "fund" | "dr"
    )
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
/// exchange prefix; every other listing stays exchange-qualified so
/// TradingView resolves the intended venue.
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
        short_name(&hit.exchange)
    } else {
        short_name(name)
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
    fn deduplicates_after_mapping() {
        let hits = vec![
            hit("NASDAQ:AAPL", "NASDAQ", "stock", "Apple Inc."),
            hit("BATS:AAPL", "BATS", "stock", "Apple Inc."),
            hit("CRYPTO:BTCUSD", "CRYPTO", "crypto", "Bitcoin"),
        ];
        let mapped = dedup_hits(hits);
        assert_eq!(mapped.len(), 2);
        assert_eq!(mapped[0].symbol, "AAPL");
        assert_eq!(mapped[1].symbol, "BTC/USD");
    }

    #[test]
    fn filters_non_chartable_asset_classes() {
        let hits = vec![
            hit("ICEEUR:89A", "ICEEUR", "futures", "Apple futures"),
            hit("MUN:US37833BW9", "MUN", "bond", "Apple bond"),
            hit("NASDAQ:AAPL", "NASDAQ", "stock", "Apple Inc."),
        ];
        let mapped = dedup_hits(hits);
        assert_eq!(mapped.len(), 1);
        assert_eq!(mapped[0].symbol, "AAPL");
    }
}
