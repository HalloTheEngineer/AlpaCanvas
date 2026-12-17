//! Fetch and normalize RSS, Atom, and JSON Feed documents.

use alpa_domain::{NewsArticle, NewsSource};
use chrono::{DateTime, Utc};
use feed_rs::parser;
use futures_util::stream::{iter, StreamExt};
use reqwest::header::{ETAG, IF_NONE_MATCH};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use thiserror::Error;
use url::Url;

pub const MAX_FEEDS: usize = 50;
pub const MAX_ITEMS_PER_FEED: usize = 50;
const MAX_URL_LEN: usize = 2_048;
const MAX_BYTES: usize = 2 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(15);
const USER_AGENT: &str = "AlpaCanvas/0.31 (read-only news feed reader)";
const ACCEPT: &str = "application/rss+xml, application/atom+xml, application/xml, text/xml, application/json;q=0.9, */*;q=0.5";

/// A user-configured feed. The id is stable and derived from the URL.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeedConfig {
    pub id: String,
    pub title: String,
    pub url: String,
    pub enabled: bool,
}

impl FeedConfig {
    /// Build a feed entry from a URL, using a short URL hash as its identity.
    pub fn from_url(url: &str) -> Result<Self, FeedError> {
        let url = validate_url(url)?;
        let id = format!("feed-{}", &digest(url.as_str())[..12]);
        let title = url
            .host_str()
            .unwrap_or("Feed")
            .trim_start_matches("www.")
            .to_string();
        Ok(Self {
            id,
            title,
            url: url.to_string(),
            enabled: true,
        })
    }
}

#[derive(Debug, Error)]
pub enum FeedError {
    #[error("invalid feed URL: {0}")]
    InvalidUrl(String),
    #[error("feed request failed: {0}")]
    Request(#[from] reqwest::Error),
    #[error("feed response is too large")]
    TooLarge,
    #[error("feed returned HTTP {0}")]
    Status(u16),
    #[error("could not parse feed: {0}")]
    Parse(String),
}

/// Network visibility hook so feed traffic appears in the developer panel.
pub trait FeedObserver: Send + Sync {
    fn request(&self, url: &str);
    fn response(&self, url: &str, status: u16, elapsed_ms: u64, bytes: usize);
    fn error(&self, url: &str, message: &str);
}

/// Observer for callers without a network panel.
pub struct NoopObserver;

impl FeedObserver for NoopObserver {
    fn request(&self, _url: &str) {}
    fn response(&self, _url: &str, _status: u16, _elapsed_ms: u64, _bytes: usize) {}
    fn error(&self, _url: &str, _message: &str) {}
}

/// Result of one feed fetch. Articles are empty on a 304 response.
#[derive(Debug, Default)]
pub struct FeedFetch {
    pub articles: Vec<NewsArticle>,
    pub etag: Option<String>,
    pub status: u16,
    pub elapsed_ms: u64,
    pub bytes: usize,
}

/// Validate a user-supplied feed URL. Only ordinary http and https URLs with
/// a host are allowed, and credentials embedded in the URL are rejected.
pub fn validate_url(value: &str) -> Result<Url, FeedError> {
    let value = value.trim();
    if value.is_empty() || value.len() > MAX_URL_LEN {
        return Err(FeedError::InvalidUrl("empty or too long".to_string()));
    }
    let url = Url::parse(value).map_err(|error| FeedError::InvalidUrl(error.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none_or(str::is_empty) {
        return Err(FeedError::InvalidUrl(
            "expected an http or https URL".to_string(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(FeedError::InvalidUrl(
            "embedded credentials are not allowed".to_string(),
        ));
    }
    Ok(url)
}

/// Fetch one feed and normalize its newest entries.
pub async fn fetch_one(
    client: &Client,
    feed: &FeedConfig,
    etag: Option<&str>,
    observer: &dyn FeedObserver,
) -> Result<FeedFetch, FeedError> {
    let url = validate_url(&feed.url)?;
    observer.request(url.as_str());
    let started = Instant::now();
    let mut request = client
        .get(url.clone())
        .header("user-agent", USER_AGENT)
        .header("accept", ACCEPT)
        .timeout(TIMEOUT);
    if let Some(etag) = etag.filter(|value| !value.is_empty()) {
        request = request.header(IF_NONE_MATCH, etag);
    }
    let result = async {
        let response = request.send().await?;
        let status = response.status().as_u16();
        let etag = response
            .headers()
            .get(ETAG)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let mut fetched = FeedFetch {
            etag,
            status,
            ..FeedFetch::default()
        };
        if status == 304 {
            return Ok(fetched);
        }
        if !(200..300).contains(&status) {
            return Err(FeedError::Status(status));
        }
        let declared = response.content_length().unwrap_or(0) as usize;
        if declared > MAX_BYTES {
            return Err(FeedError::TooLarge);
        }
        let body = response.bytes().await?;
        if body.len() > MAX_BYTES {
            return Err(FeedError::TooLarge);
        }
        fetched.bytes = body.len();
        let parsed = parser::Builder::new()
            .base_uri(Some(url.as_str()))
            .build()
            .parse(body.as_ref())
            .map_err(|error| FeedError::Parse(error.to_string()))?;
        let publisher = parsed
            .title
            .as_ref()
            .map(|title| clean_text(&title.content))
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| feed.title.clone());
        let fetched_at = Utc::now();
        for entry in parsed.entries {
            if fetched.articles.len() >= MAX_ITEMS_PER_FEED {
                break;
            }
            if let Some(article) = normalize_entry(feed, &publisher, &entry, fetched_at) {
                fetched.articles.push(article);
            }
        }
        Ok(fetched)
    }
    .await;
    let elapsed_ms = (started.elapsed().as_millis().min(u128::from(u64::MAX))) as u64;
    match &result {
        Ok(fetched) => observer.response(url.as_str(), fetched.status, elapsed_ms, fetched.bytes),
        Err(error) => observer.error(url.as_str(), &error.to_string()),
    }
    result
}

/// Fetch several feeds with bounded concurrency. Etags are updated in place
/// so unchanged feeds can be skipped on the next poll.
pub async fn fetch_all(
    client: &Client,
    feeds: &[FeedConfig],
    etags: &mut HashMap<String, String>,
    observer: &dyn FeedObserver,
) -> (Vec<NewsArticle>, Vec<String>) {
    let mut jobs = Vec::new();
    for feed in feeds.iter().filter(|feed| feed.enabled) {
        let etag = etags.get(&feed.id).cloned();
        let feed = feed.clone();
        jobs.push(async move {
            let result = fetch_one(client, &feed, etag.as_deref(), observer).await;
            (feed, result)
        });
    }
    let mut articles = Vec::new();
    let mut errors = Vec::new();
    let mut stream = iter(jobs).buffer_unordered(4);
    while let Some((feed, result)) = stream.next().await {
        match result {
            Ok(fetched) => {
                if let Some(etag) = fetched.etag {
                    etags.insert(feed.id.clone(), etag);
                } else {
                    etags.remove(&feed.id);
                }
                alpa_domain::merge_news(&mut articles, fetched.articles);
            }
            Err(error) => errors.push(format!("{}: {error}", feed.title)),
        }
    }
    (articles, errors)
}

fn normalize_entry(
    feed: &FeedConfig,
    publisher: &str,
    entry: &feed_rs::model::Entry,
    fetched_at: DateTime<Utc>,
) -> Option<NewsArticle> {
    let headline = entry
        .title
        .as_ref()
        .map(|title| clean_text(&title.content))
        .unwrap_or_default();
    if headline.is_empty() {
        return None;
    }
    let identity = if entry.id.is_empty() {
        entry
            .links
            .first()
            .map(|link| link.href.as_str())
            .unwrap_or(&headline)
    } else {
        entry.id.as_str()
    };
    let id = format!("rss:{}:{}", feed.id, &digest(identity)[..16]);
    let summary = entry
        .summary
        .as_ref()
        .map(|text| clean_text(&text.content))
        .filter(|text| !text.is_empty())
        .or_else(|| {
            entry
                .content
                .as_ref()
                .and_then(|content| content.body.as_ref())
                .map(|body| clean_text(body))
                .filter(|text| !text.is_empty())
        })
        .unwrap_or_default();
    let url = entry
        .links
        .iter()
        .find(|link| link.rel.is_none() || link.rel.as_deref() == Some("alternate"))
        .or_else(|| entry.links.first())
        .map(|link| link.href.clone())
        .filter(|href| !href.is_empty());
    let published_at = entry
        .published
        .as_ref()
        .or(entry.updated.as_ref())
        .and_then(|when| DateTime::from_timestamp(when.timestamp().as_second(), 0))
        .unwrap_or(fetched_at);
    let published_at = if published_at > fetched_at + chrono::Duration::hours(1) {
        fetched_at
    } else {
        published_at
    };
    let symbols = entry
        .categories
        .iter()
        .map(|category| clean_text(category.label.as_deref().unwrap_or(&category.term)))
        .filter(|label| {
            !label.is_empty()
                && label.len() <= 12
                && label
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric())
        })
        .map(|label| label.to_ascii_uppercase())
        .take(8)
        .collect();
    Some(NewsArticle {
        id,
        source: NewsSource::Rss,
        publisher: publisher.to_string(),
        headline: truncate(&headline, 200),
        summary: truncate(&summary, 280),
        url,
        reader_url: None,
        symbols,
        published_at,
        image_url: None,
        urgent: false,
        premium: false,
    })
}

fn digest(value: &str) -> String {
    let bytes = Sha256::digest(value.as_bytes());
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Strip markup, decode common entities, collapse whitespace, and cap length.
pub fn normalize_body(value: &str) -> String {
    truncate(&clean_text(value), 280)
}

fn clean_text(value: &str) -> String {
    let mut text = String::with_capacity(value.len());
    let mut tag = false;
    let mut chars = value.char_indices().peekable();
    while let Some((_, character)) = chars.next() {
        if character == '<' {
            tag = true;
            text.push(' ');
            continue;
        }
        if character == '>' {
            tag = false;
            continue;
        }
        if tag {
            continue;
        }
        if character == '&' {
            let mut entity = String::new();
            while let Some((_, next)) = chars.peek() {
                if entity.len() >= 10 || (!next.is_ascii_alphanumeric() && *next != '#') {
                    break;
                }
                entity.push(*next);
                chars.next();
            }
            if chars.peek().is_some_and(|(_, next)| *next == ';') {
                chars.next();
            }
            match entity.as_str() {
                "amp" | "#38" => text.push('&'),
                "lt" | "#60" => text.push('<'),
                "gt" | "#62" => text.push('>'),
                "quot" | "#34" => text.push('"'),
                "apos" | "#39" => text.push('\''),
                "nbsp" | "#160" => text.push(' '),
                _ => {
                    text.push('&');
                    text.push_str(&entity);
                }
            }
            continue;
        }
        text.push(character);
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_string();
    }
    let mut output: String = value.chars().take(limit.saturating_sub(1)).collect();
    output.push('…');
    output
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
