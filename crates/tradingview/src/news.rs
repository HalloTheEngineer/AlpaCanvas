//! Public TradingView news headlines.
//!
//! TradingView's news endpoint is separate from the chart socket. It is
//! public and unauthenticated, but it needs an exchange-qualified symbol such
//! as `NASDAQ:AAPL`. The helper below resolves a plain app symbol through the
//! public symbol search first.

use crate::error::{Result, TvError};
use crate::market::search;
use crate::types::SearchHit;
use alpa_domain::{NewsArticle, NewsSource};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::Value;
use std::time::{Duration, Instant};

pub const NEWS_URL: &str = "https://news-headlines.tradingview.com/v2/headlines";
const NEWS_TIMEOUT: Duration = Duration::from_secs(15);

/// A news response plus transport metadata for the developer network panel.
#[derive(Debug, Clone)]
pub struct NewsFeed {
    pub articles: Vec<NewsArticle>,
    pub url: String,
    pub status: u16,
    pub bytes: usize,
    pub elapsed_ms: u64,
}

/// Resolve a plain or exchange-qualified app symbol to the primary listing
/// TradingView uses for news.
pub async fn news_symbol(symbol: &str) -> Result<String> {
    Ok(resolve(symbol).await?.symbol)
}

/// The resolved listing, including the company name a reader recognizes.
pub async fn resolve(symbol: &str) -> Result<SearchHit> {
    let query = symbol.rsplit(':').next().unwrap_or(symbol);
    let hits = search(query, 10).await?;
    pick_hit(&hits, symbol)
}

fn pick_hit(hits: &[SearchHit], requested: &str) -> Result<SearchHit> {
    let wanted = symbol_tail(requested);
    let usable = |hit: &&SearchHit| {
        symbol_tail(&hit.symbol) == wanted
            && !matches!(
                hit.kind.as_str(),
                "futures" | "index" | "dr" | "forex" | "bond" | "economic"
            )
    };
    hits.iter()
        .find(usable)
        .or_else(|| hits.iter().find(|hit| symbol_tail(&hit.symbol) == wanted))
        .cloned()
        .ok_or_else(|| TvError::Symbol(requested.to_string()))
}

/// Fetch recent headlines for a resolved TradingView symbol.
pub async fn headlines(symbol: Option<&str>, limit: usize) -> Result<NewsFeed> {
    let client = reqwest::Client::builder()
        .user_agent(crate::auth::USER_AGENT)
        .timeout(NEWS_TIMEOUT)
        .build()?;
    let mut query = vec![("client", "web".to_string()), ("lang", "en".to_string())];
    if let Some(symbol) = symbol.map(str::trim).filter(|symbol| !symbol.is_empty()) {
        query.push(("symbol", symbol.to_string()));
    }
    let started = Instant::now();
    let request = client
        .get(NEWS_URL)
        .header(reqwest::header::ORIGIN, "https://www.tradingview.com")
        .header(
            reqwest::header::REFERER,
            "https://www.tradingview.com/news/",
        )
        .header(reqwest::header::ACCEPT, "application/json")
        .query(&query)
        .build()?;
    let url = request.url().to_string();
    let response = client.execute(request).await?;
    let status = response.status();
    let bytes = response.bytes().await?;
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if !status.is_success() {
        return Err(TvError::Protocol(format!(
            "news HTTP {}: {}",
            status.as_u16(),
            String::from_utf8_lossy(&bytes)
                .chars()
                .take(160)
                .collect::<String>()
        )));
    }
    let value: Value = serde_json::from_slice(&bytes)?;
    let mut articles = value
        .get("items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(parse_item)
        .collect::<Vec<_>>();
    articles.truncate(limit.clamp(1, 200));
    Ok(NewsFeed {
        articles,
        url,
        status: status.as_u16(),
        bytes: bytes.len(),
        elapsed_ms,
    })
}

fn parse_item(value: &Value) -> Option<NewsArticle> {
    let headline = value.get("title").and_then(Value::as_str)?.trim();
    if headline.is_empty() {
        return None;
    }
    let published = value.get("published").and_then(Value::as_i64)?;
    let published_at: DateTime<Utc> = Utc.timestamp_opt(published, 0).single()?;
    let provider = value
        .get("provider")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let source = value
        .get("source")
        .and_then(Value::as_str)
        .filter(|source| !source.is_empty())
        .unwrap_or(provider);
    let reader_url = value
        .get("storyPath")
        .and_then(Value::as_str)
        .filter(|path| !path.is_empty())
        .map(|path| format!("https://www.tradingview.com{path}"));
    let url = value
        .get("link")
        .and_then(Value::as_str)
        .filter(|link| !link.is_empty())
        .map(str::to_string)
        .or_else(|| reader_url.clone());
    let symbols = value
        .get("relatedSymbols")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|symbol| symbol.get("symbol").and_then(Value::as_str))
        .map(str::to_string)
        .collect::<Vec<_>>();
    let id = value
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .or_else(|| url.clone())?;
    let permission = value
        .get("permission")
        .and_then(Value::as_str)
        .unwrap_or_default();
    Some(NewsArticle {
        id,
        source: NewsSource::TradingView,
        publisher: source.to_string(),
        headline: headline.to_string(),
        summary: String::new(),
        url,
        reader_url,
        symbols,
        published_at,
        image_url: None,
        urgent: value
            .get("urgency")
            .and_then(Value::as_i64)
            .is_some_and(|urgency| urgency == 1),
        premium: permission.eq_ignore_ascii_case("pro"),
    })
}

fn symbol_tail(symbol: &str) -> String {
    symbol
        .rsplit(':')
        .next()
        .unwrap_or(symbol)
        .replace(['/', '-'], "")
        .to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(symbol: &str, kind: &str) -> SearchHit {
        SearchHit {
            symbol: symbol.to_string(),
            name: String::new(),
            description: String::new(),
            exchange: symbol.split(':').next().unwrap_or_default().to_string(),
            kind: kind.to_string(),
            provider: Some("ice".to_string()),
        }
    }

    #[test]
    fn picks_primary_listing_over_futures_and_depositary_receipts() {
        let hits = vec![
            hit("TSX:AAPL", "dr"),
            hit("BMV:AAPL", "futures"),
            hit("NASDAQ:AAPL", "stock"),
        ];
        assert_eq!(pick_hit(&hits, "AAPL").unwrap().symbol, "NASDAQ:AAPL");
        assert!(pick_hit(&hits, "SPY").is_err());
    }

    #[test]
    fn parses_headlines_and_story_paths() {
        let value = serde_json::json!({
            "items": [{
                "id": "DJN_DN20260604009289:0",
                "title": "Apple's Plan for AI Dominance",
                "provider": "dow-jones",
                "source": "Dow Jones Newswires",
                "published": 1780619400,
                "urgency": 1,
                "permission": "provider",
                "link": "https://example.com/story",
                "relatedSymbols": [{"symbol": "NASDAQ:AAPL", "logoid": "apple"}],
                "storyPath": "/news/DJN_DN20260604009289:0/"
            }, {
                "id": "no-link",
                "title": "Story without a link",
                "provider": "marketbeat",
                "published": 1780619300,
                "permission": "pro",
                "storyPath": "/news/no-link/"
            }, {
                "id": "blank",
                "title": "   ",
                "published": 1780619200
            }]
        });
        let articles = value
            .get("items")
            .and_then(Value::as_array)
            .unwrap()
            .iter()
            .filter_map(parse_item)
            .collect::<Vec<_>>();
        assert_eq!(articles.len(), 2);
        assert_eq!(articles[0].publisher, "Dow Jones Newswires");
        assert_eq!(articles[0].symbols, vec!["NASDAQ:AAPL"]);
        assert!(articles[0].urgent);
        assert!(!articles[0].premium);
        assert!(articles[0].matches_symbol("AAPL"));
        assert_eq!(
            articles[1].url.as_deref(),
            Some("https://www.tradingview.com/news/no-link/")
        );
        assert!(articles[1].premium);
    }
}
