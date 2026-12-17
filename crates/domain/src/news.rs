//! Provider-neutral news stories.
//!
//! Alpaca, TradingView, and future RSS providers all normalize into
//! [`NewsArticle`] so the desktop shell can merge, deduplicate, and filter
//! stories without knowing which API produced them.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The API that produced a story.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NewsSource {
    Alpaca,
    TradingView,
    Rss,
}

impl NewsSource {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Alpaca => "Alpaca",
            Self::TradingView => "TradingView",
            Self::Rss => "RSS",
        }
    }
}

/// One normalized news story.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NewsArticle {
    /// Provider story id, used for read state and deduplication.
    pub id: String,
    /// API that produced the story.
    pub source: NewsSource,
    /// Publisher or wire service, for example `Dow Jones Newswires`.
    #[serde(default)]
    pub publisher: String,
    pub headline: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub url: Option<String>,
    /// Provider-hosted story page used to load a native article body.
    ///
    /// For TradingView this is the story path even when `url` points at the
    /// original publisher. Other providers leave it unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reader_url: Option<String>,
    /// Provider symbols related to the story, in the provider's own form.
    #[serde(default)]
    pub symbols: Vec<String>,
    pub published_at: DateTime<Utc>,
    #[serde(default)]
    pub image_url: Option<String>,
    #[serde(default)]
    pub urgent: bool,
    /// A story that TradingView marks as requiring a paid plan.
    #[serde(default)]
    pub premium: bool,
}

impl NewsArticle {
    /// True when a story relates to `symbol`, comparing exchange prefixes and
    /// crypto slash forms loosely.
    pub fn matches_symbol(&self, symbol: &str) -> bool {
        let wanted = normalize_symbol(symbol);
        !wanted.is_empty()
            && self
                .symbols
                .iter()
                .any(|candidate| normalize_symbol(candidate) == wanted)
    }

    fn merge_from(&mut self, other: &NewsArticle) {
        if self.summary.len() < other.summary.len() {
            self.summary = other.summary.clone();
        }
        if self.url.is_none()
            || (is_tradingview_url(self.url.as_deref())
                && !is_tradingview_url(other.url.as_deref()))
        {
            self.url = other.url.clone();
        }
        if self.reader_url.is_none() {
            self.reader_url = other.reader_url.clone();
        }
        if self.image_url.is_none() {
            self.image_url = other.image_url.clone();
        }
        if self.publisher.is_empty() {
            self.publisher = other.publisher.clone();
        }
        self.urgent |= other.urgent;
        self.premium |= other.premium;
        for symbol in &other.symbols {
            if !self
                .symbols
                .iter()
                .any(|existing| existing.eq_ignore_ascii_case(symbol))
            {
                self.symbols.push(symbol.clone());
            }
        }
    }
}

/// Merge `incoming` into `target`, deduplicating by story id or normalized
/// URL, and keep the result newest first.
pub fn merge_news(target: &mut Vec<NewsArticle>, incoming: impl IntoIterator<Item = NewsArticle>) {
    for article in incoming {
        if let Some(existing) = target
            .iter_mut()
            .find(|existing| same_story(existing, &article))
        {
            existing.merge_from(&article);
        } else {
            target.push(article);
        }
    }
    target.sort_by(|left, right| {
        right
            .published_at
            .cmp(&left.published_at)
            .then_with(|| left.headline.cmp(&right.headline))
    });
}

fn same_story(left: &NewsArticle, right: &NewsArticle) -> bool {
    if !left.id.is_empty() && left.id.eq_ignore_ascii_case(&right.id) {
        return true;
    }
    match (&left.url, &right.url) {
        (Some(left), Some(right)) if normalize_url(left) == normalize_url(right) => return true,
        _ => {}
    }
    // The same wire story is republished under different URLs by Alpaca,
    // TradingView, and RSS. Match it by headline and publisher within a short
    // publication window so the original link survives.
    let left_headline = normalize_headline(&left.headline);
    let same_headline =
        !left_headline.is_empty() && left_headline == normalize_headline(&right.headline);
    let same_publisher = left.publisher.eq_ignore_ascii_case(&right.publisher);
    let close_in_time = (left.published_at - right.published_at).num_minutes().abs() <= 15;
    same_headline && same_publisher && close_in_time
}

fn normalize_headline(headline: &str) -> String {
    headline
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn is_tradingview_url(url: Option<&str>) -> bool {
    url.is_some_and(|url| {
        let host = url
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or(url)
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .split('@')
            .next_back()
            .unwrap_or_default()
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        host == "tradingview.com" || host.ends_with(".tradingview.com")
    })
}

fn normalize_url(url: &str) -> String {
    let mut url = url.trim().trim_end_matches('/').to_ascii_lowercase();
    if let Some(index) = url.find(['?', '#']) {
        url.truncate(index);
    }
    url
}

fn normalize_symbol(symbol: &str) -> String {
    symbol
        .rsplit(':')
        .next()
        .unwrap_or(symbol)
        .replace(['/', '-'], "")
        .trim()
        .to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn story(id: &str, url: &str, symbols: &[&str], published: i64) -> NewsArticle {
        NewsArticle {
            id: id.to_string(),
            source: NewsSource::TradingView,
            publisher: "Dow Jones".to_string(),
            headline: format!("Story {id}"),
            summary: String::new(),
            url: Some(url.to_string()),
            reader_url: None,
            symbols: symbols.iter().map(|symbol| symbol.to_string()).collect(),
            published_at: Utc.timestamp_opt(published, 0).unwrap(),
            image_url: None,
            urgent: false,
            premium: false,
        }
    }

    #[test]
    fn merges_duplicate_ids_and_unions_symbols() {
        let mut articles = vec![story("one", "https://example.com/a", &["NASDAQ:AAPL"], 10)];
        let mut duplicate = story("ONE", "https://example.com/b", &["AAPL"], 10);
        duplicate.summary = "Longer summary".to_string();
        merge_news(&mut articles, [duplicate]);
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].summary, "Longer summary");
        assert_eq!(articles[0].symbols.len(), 2);
    }

    #[test]
    fn merges_duplicate_urls_ignoring_tracking_and_fragment() {
        let mut articles = vec![story(
            "one",
            "https://example.com/story?utm_source=x",
            &["AAPL"],
            10,
        )];
        merge_news(
            &mut articles,
            [story("two", "https://example.com/story#top", &["MSFT"], 9)],
        );
        assert_eq!(articles.len(), 1);
        assert_eq!(articles[0].symbols, vec!["AAPL", "MSFT"]);
    }

    #[test]
    fn keeps_distinct_stories_newest_first() {
        let mut articles = Vec::new();
        merge_news(
            &mut articles,
            [
                story("old", "https://example.com/old", &["AAPL"], 10),
                story("new", "https://example.com/new", &["AAPL"], 20),
            ],
        );
        assert_eq!(articles[0].id, "new");
        assert_eq!(articles[1].id, "old");
    }

    #[test]
    fn merges_matching_headlines_and_prefers_the_original_url() {
        let mut articles = vec![story(
            "tv",
            "https://www.tradingview.com/news/DJN:0/",
            &["NASDAQ:AAPL"],
            10,
        )];
        articles[0].publisher = "Dow Jones".to_string();
        let mut original = story("alpaca", "https://example.com/original", &["AAPL"], 12);
        original.source = NewsSource::Alpaca;
        original.publisher = "Dow Jones".to_string();
        original.headline = articles[0].headline.clone();
        original.reader_url = Some("https://www.tradingview.com/news/DJN:0/".to_string());
        merge_news(&mut articles, [original]);
        assert_eq!(articles.len(), 1);
        assert_eq!(
            articles[0].url.as_deref(),
            Some("https://example.com/original")
        );
        assert_eq!(
            articles[0].reader_url.as_deref(),
            Some("https://www.tradingview.com/news/DJN:0/")
        );
    }

    #[test]
    fn matches_exchange_prefixed_and_crypto_symbols() {
        let article = story("crypto", "https://example.com/btc", &["CRYPTO:BTCUSD"], 10);
        assert!(article.matches_symbol("BTC/USD"));
        assert!(article.matches_symbol("CRYPTO:BTCUSD"));
        assert!(!article.matches_symbol("ETH/USD"));
    }
}
