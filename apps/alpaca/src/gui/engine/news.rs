//! Provider-isolated news refresh.
//!
//! Alpaca news is fetched in one request for the whole symbol set. TradingView
//! needs one public request per primary listing, so it is capped to a few
//! symbols per refresh. A failing provider never discards the other's stories.

use super::tv::TvMarket;
use super::types::Update;
use alpa_client::{AlpacaClient, NetworkSource, NetworkTap};
use alpa_domain::{merge_news, Symbol};
use async_channel::Sender;
use chrono::Utc;

const TV_SYMBOL_LIMIT: usize = 3;
const ALPACA_LIMIT: u32 = 50;
const TV_SPACING: std::time::Duration = std::time::Duration::from_millis(400);

pub(super) async fn refresh(
    client: &AlpacaClient,
    tv: &mut TvMarket,
    updates: &Sender<Update>,
    network: &NetworkTap,
    symbols: &[String],
) {
    let symbols = unique_symbols(symbols);
    let mut articles = Vec::new();
    let mut errors = Vec::new();

    if !symbols.is_empty() {
        let requested = symbols
            .iter()
            .map(|symbol| Symbol::from(symbol.as_str()))
            .collect::<Vec<_>>();
        match client.news(&requested, ALPACA_LIMIT).await {
            Ok(items) => merge_news(&mut articles, items),
            Err(error) => errors.push(format!("Alpaca news: {error}")),
        }
    }

    for (index, symbol) in symbols.iter().take(TV_SYMBOL_LIMIT).enumerate() {
        if index > 0 {
            tokio::time::sleep(TV_SPACING).await;
        }
        network.http_request(
            NetworkSource::TradingViewHttp,
            "GET",
            alpa_tradingview::NEWS_URL,
            0,
        );
        match tv.news(symbol).await {
            Ok(feed) => {
                network.http_response_meta(
                    NetworkSource::TradingViewHttp,
                    "GET",
                    &feed.url,
                    feed.status,
                    feed.elapsed_ms,
                    feed.bytes,
                    0,
                    Some(format!("{} stories", feed.articles.len())),
                    false,
                );
                merge_news(&mut articles, feed.articles);
            }
            Err(error) => {
                network.http_error(
                    NetworkSource::TradingViewHttp,
                    "GET",
                    alpa_tradingview::NEWS_URL,
                    0,
                    0,
                    &error.to_string(),
                );
                errors.push(format!("TradingView news for {symbol}: {error}"));
            }
        }
    }

    let _ = updates
        .send(Update::News {
            articles,
            errors,
            at: Utc::now(),
        })
        .await;
}

fn unique_symbols(symbols: &[String]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut unique = Vec::new();
    for symbol in symbols {
        let symbol = symbol.trim();
        if symbol.is_empty() {
            continue;
        }
        let key = symbol.to_ascii_uppercase();
        if seen.insert(key) {
            unique.push(symbol.to_string());
        }
    }
    unique.truncate(50);
    unique
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unique_symbols_trim_and_drop_duplicates() {
        let symbols = vec![
            " AAPL ".to_string(),
            "aapl".to_string(),
            "BTC/USD".to_string(),
            String::new(),
        ];
        assert_eq!(
            unique_symbols(&symbols),
            vec!["AAPL".to_string(), "BTC/USD".to_string()]
        );
    }
}
