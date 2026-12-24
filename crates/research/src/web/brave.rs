//! Brave Search API adapter for the web-search tool.

use super::{SearchResult, WebSearchProvider};
use crate::{ResearchError, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

const ENDPOINT: &str = "https://api.search.brave.com/res/v1/web/search";
const MAX_RESULTS: usize = 8;
const MAX_TITLE: usize = 300;
const MAX_SNIPPET: usize = 1_200;

pub struct BraveSearch {
    client: Client,
    key: String,
    endpoint: String,
}

impl BraveSearch {
    pub fn new(key: impl Into<String>) -> Result<Self> {
        Self::with_endpoint(key, ENDPOINT)
    }

    pub fn with_endpoint(key: impl Into<String>, endpoint: impl Into<String>) -> Result<Self> {
        let key = key.into();
        let key = key.trim();
        if key.is_empty() || key.len() > 512 || key.chars().any(char::is_control) {
            return Err(ResearchError::Config(
                "Brave Search keys must be 1-512 printable characters".to_string(),
            ));
        }
        let endpoint = endpoint.into();
        if !endpoint.starts_with("https://") && !endpoint.starts_with("http://127.0.0.1") {
            return Err(ResearchError::Config(
                "Brave Search endpoint must use HTTPS".to_string(),
            ));
        }
        let client = Client::builder()
            .timeout(Duration::from_secs(15))
            .user_agent("AlpaCanvas/research")
            .build()
            .map_err(|error| ResearchError::Web(format!("search client failed: {error}")))?;
        Ok(Self {
            client,
            key: key.to_string(),
            endpoint,
        })
    }

    fn parse(value: &Value) -> Vec<SearchResult> {
        let Some(rows) = value
            .get("web")
            .and_then(|web| web.get("results"))
            .and_then(Value::as_array)
        else {
            return Vec::new();
        };
        let mut output = Vec::new();
        for row in rows.iter().take(MAX_RESULTS) {
            let Some(url) = row.get("url").and_then(Value::as_str) else {
                continue;
            };
            let Ok(parsed) = url::Url::parse(url) else {
                continue;
            };
            if !matches!(parsed.scheme(), "http" | "https") {
                continue;
            }
            let title = row
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("Untitled result");
            let snippet = row
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("No description supplied");
            output.push(SearchResult {
                title: bounded(title, MAX_TITLE),
                url: bounded(url, 2_048),
                snippet: bounded(snippet, MAX_SNIPPET),
                source: parsed.host_str().map(ToString::to_string),
                published_at: None,
            });
        }
        output
    }
}

#[async_trait]
impl WebSearchProvider for BraveSearch {
    async fn search(&self, query: &str, cancel: CancellationToken) -> Result<Vec<SearchResult>> {
        let query = query.trim();
        if query.is_empty() || query.chars().count() > 500 {
            return Err(ResearchError::Web(
                "search queries must be 1-500 characters".to_string(),
            ));
        }
        let request = self
            .client
            .get(&self.endpoint)
            .query(&[
                ("q", query),
                ("count", "8"),
                ("safesearch", "moderate"),
                ("text_decorations", "false"),
            ])
            .header("Accept", "application/json")
            .header("X-Subscription-Token", &self.key);
        let response = tokio::select! {
            _ = cancel.cancelled() => return Err(ResearchError::Cancelled),
            response = request.send() => response,
        };
        let response = response
            .map_err(|error| ResearchError::Web(format!("Brave search request failed: {error}")))?;
        let status = response.status();
        if !status.is_success() {
            return Err(ResearchError::Web(format!(
                "Brave search returned HTTP {status}"
            )));
        }
        let value: Value = response
            .json()
            .await
            .map_err(|error| ResearchError::Web(format!("Brave search JSON failed: {error}")))?;
        Ok(Self::parse(&value))
    }
}

fn bounded(text: &str, limit: usize) -> String {
    text.chars()
        .take(limit)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parses_and_bounds_results() {
        let value = json!({
            "web": {"results": [
                {"title": "A", "url": "https://example.com/a", "description": "first"},
                {"title": "B", "url": "http://example.com/b", "description": "second"},
                {"title": "bad", "url": "javascript:alert(1)", "description": "skip"},
                {"title": "bad", "url": "not a url", "description": "skip"}
            ]}
        });
        let rows = BraveSearch::parse(&value);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].source.as_deref(), Some("example.com"));
        assert_eq!(rows[1].url, "http://example.com/b");
    }

    #[test]
    fn results_are_capped() {
        let value = json!({
            "web": {"results": (0..20)
                .map(|index| json!({"title": "t", "url": format!("https://example.com/{index}"), "description": "d"}))
                .collect::<Vec<_>>()}
        });
        assert_eq!(BraveSearch::parse(&value).len(), MAX_RESULTS);
    }

    #[test]
    fn empty_and_invalid_payloads_are_empty() {
        assert!(BraveSearch::parse(&json!({})).is_empty());
        assert!(BraveSearch::parse(&json!({"web": {}})).is_empty());
    }

    #[test]
    fn keys_must_be_printable_and_endpoints_https() {
        assert!(BraveSearch::new("").is_err());
        assert!(BraveSearch::new("bad\nkey").is_err());
        assert!(BraveSearch::with_endpoint("key", "http://example.com").is_err());
        assert!(BraveSearch::with_endpoint("key", "https://example.com").is_ok());
    }
}
