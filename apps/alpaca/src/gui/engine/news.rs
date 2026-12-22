//! Provider-isolated news refresh.
//!
//! Alpaca news is fetched in one request for the whole symbol set. TradingView
//! needs one public request per primary listing, so it is capped to a few
//! symbols per refresh. RSS feeds are fetched with bounded concurrency. A
//! failing provider never discards the other's stories.

use super::tv::TvMarket;
use super::types::Update;
use crate::gui::news::NewsPrefs;
use alpa_client::{AlpacaClient, NetworkSource, NetworkTap};
use alpa_domain::{merge_news, NewsArticle, Symbol};
use alpa_feeds::{fetch_all, FeedObserver};
use async_channel::Sender;
use chrono::Utc;
use std::collections::HashMap;

const TV_SYMBOL_LIMIT: usize = 3;
const ALPACA_LIMIT: u32 = 50;
const TV_SPACING: std::time::Duration = std::time::Duration::from_millis(400);

struct FeedTap(NetworkTap);

impl FeedObserver for FeedTap {
    fn request(&self, url: &str) {
        self.0.http_request(NetworkSource::FeedHttp, "GET", url, 0);
    }

    fn response(&self, url: &str, status: u16, elapsed_ms: u64, bytes: usize) {
        self.0.http_response_meta(
            NetworkSource::FeedHttp,
            "GET",
            url,
            status,
            elapsed_ms,
            bytes,
            0,
            Some(format!("{} bytes", bytes)),
            false,
        );
    }

    fn error(&self, url: &str, message: &str) {
        self.0
            .http_error(NetworkSource::FeedHttp, "GET", url, 0, 0, message);
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn refresh(
    client: &AlpacaClient,
    tv: &mut TvMarket,
    updates: &Sender<Update>,
    network: &NetworkTap,
    feed_client: &reqwest::Client,
    feed_etags: &mut HashMap<String, String>,
    symbols: &[String],
    prefs: &NewsPrefs,
    previous: &[NewsArticle],
    generation: Option<u64>,
) -> Vec<NewsArticle> {
    let symbols = unique_symbols(symbols);
    let mut articles = previous.to_vec();
    let mut errors = Vec::new();

    if prefs.sources.alpaca && !symbols.is_empty() {
        let requested = symbols
            .iter()
            .map(|symbol| Symbol::from(symbol.as_str()))
            .collect::<Vec<_>>();
        match client.news(&requested, ALPACA_LIMIT).await {
            Ok(items) => merge_news(&mut articles, items),
            Err(error) => errors.push(format!("Alpaca news: {error}")),
        }
    }

    if prefs.sources.tradingview {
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
    }

    if prefs.sources.rss && !prefs.feeds.is_empty() {
        let (items, feed_errors) = fetch_all(
            feed_client,
            &prefs.feeds,
            feed_etags,
            &FeedTap(network.clone()),
        )
        .await;
        merge_news(&mut articles, items);
        errors.extend(feed_errors);
    }

    let _ = updates
        .send(Update::News {
            articles: articles.clone(),
            errors,
            at: Utc::now(),
            generation,
        })
        .await;
    articles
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
