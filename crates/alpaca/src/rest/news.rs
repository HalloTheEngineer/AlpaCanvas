//! Alpaca news headlines.

use super::AlpacaClient;
use crate::error::Result;
use alpa_domain::{NewsArticle, NewsSource, Symbol};
use chrono::{DateTime, Utc};
use serde::Deserialize;

impl AlpacaClient {
    /// Fetch recent news for the given symbols. An empty symbol list asks for
    /// market-wide headlines.
    pub async fn news(&self, symbols: &[Symbol], limit: u32) -> Result<Vec<NewsArticle>> {
        let mut params = Vec::with_capacity(4);
        if !symbols.is_empty() {
            let list = symbols
                .iter()
                .map(|symbol| symbol.as_str().replace('/', ""))
                .collect::<Vec<_>>()
                .join(",");
            params.push(("symbols", list));
        }
        params.push(("limit", limit.clamp(1, 50).to_string()));
        params.push(("exclude_contentless", "true".to_string()));
        let response: NewsResponse = self
            .get(&self.auth.data_url, "/v1beta1/news", &params)
            .await?;
        Ok(response
            .news
            .into_iter()
            .filter_map(AlpacaNews::into_article)
            .collect())
    }
}

#[derive(Debug, Deserialize)]
struct NewsResponse {
    #[serde(default)]
    news: Vec<AlpacaNews>,
}

#[derive(Debug, Deserialize)]
struct AlpacaNews {
    /// The API sends an integer id for most articles; the rest of the feed is
    /// text, so the id is read as either rather than failing the whole page.
    #[serde(default, deserialize_with = "text")]
    id: String,
    #[serde(default)]
    headline: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    updated_at: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    symbols: Vec<String>,
    #[serde(default)]
    images: Vec<AlpacaImage>,
}

#[derive(Debug, Deserialize)]
struct AlpacaImage {
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    size: String,
}

/// A field the API writes as a string or a number.
fn text<'de, D>(deserializer: D) -> Result<String, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let value = Option::<serde_json::Value>::deserialize(deserializer)?;
    Ok(match value {
        Some(serde_json::Value::String(text)) => text,
        Some(serde_json::Value::Number(number)) => number.to_string(),
        Some(serde_json::Value::Bool(flag)) => flag.to_string(),
        _ => String::new(),
    })
}

impl AlpacaNews {
    fn into_article(self) -> Option<NewsArticle> {
        if self.headline.trim().is_empty() {
            return None;
        }
        let published_at = parse_time(self.created_at.as_deref())
            .or_else(|| parse_time(self.updated_at.as_deref()))
            .unwrap_or_else(Utc::now);
        let image_url = self
            .images
            .iter()
            .find(|image| image.size == "large")
            .or_else(|| self.images.first())
            .and_then(|image| image.url.clone());
        Some(NewsArticle {
            id: if self.id.is_empty() {
                self.url.clone().unwrap_or_else(|| self.headline.clone())
            } else {
                self.id
            },
            source: NewsSource::Alpaca,
            publisher: if self.source.is_empty() {
                self.author
            } else {
                self.source
            },
            headline: self.headline.trim().to_string(),
            summary: self.summary.trim().to_string(),
            url: self.url,
            reader_url: None,
            symbols: self.symbols,
            published_at,
            image_url,
            urgent: false,
            premium: false,
        })
    }
}

fn parse_time(value: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(value?)
        .ok()
        .map(|time| time.with_timezone(&Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_alpaca_news_items() {
        let response: NewsResponse = serde_json::from_str(
            r#"{"news":[
                {"id":"abc","headline":"Apple ships something",
                 "summary":"A summary","author":"Jane","source":"benzinga",
                 "created_at":"2026-12-04T14:30:00Z","updated_at":"2026-12-04T14:31:00Z",
                 "url":"https://example.com/story","symbols":["AAPL"],
                 "images":[{"size":"small","url":"https://example.com/small.png"},
                           {"size":"large","url":"https://example.com/large.png"}]},
                {"id":"empty","headline":"   ","symbols":["MSFT"]}
            ]}"#,
        )
        .unwrap();
        let articles = response
            .news
            .into_iter()
            .filter_map(AlpacaNews::into_article)
            .collect::<Vec<_>>();
        assert_eq!(articles.len(), 1);
        let article = &articles[0];
        assert_eq!(article.source, NewsSource::Alpaca);
        assert_eq!(article.publisher, "benzinga");
        assert_eq!(article.headline, "Apple ships something");
        assert_eq!(article.symbols, vec!["AAPL"]);
        assert_eq!(
            article.image_url.as_deref(),
            Some("https://example.com/large.png")
        );
        assert!(article.matches_symbol("AAPL"));
    }

    #[test]
    fn missing_times_fall_back_to_now() {
        let item = AlpacaNews {
            id: "id".to_string(),
            headline: "Headline".to_string(),
            summary: String::new(),
            author: String::new(),
            source: String::new(),
            created_at: None,
            updated_at: None,
            url: None,
            symbols: Vec::new(),
            images: Vec::new(),
        };
        let article = item.into_article().unwrap();
        assert!(article.published_at <= Utc::now());
        assert_eq!(article.publisher, "");
    }
}
