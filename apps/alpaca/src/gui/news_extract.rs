//! Generic article extraction for the native news reader.
//!
//! TradingView exposes a typed article AST, but Alpaca, RSS, and publisher
//! links do not. This module fetches the original page and runs a Rust port of
//! Mozilla Readability. When extraction produces too little text the caller
//! falls back to the embedded browser.

use alpa_domain::{NewsBlock, NewsBody, NewsSpan};
use std::time::Duration;

const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_BYTES: usize = 6 * 1024 * 1024;
const MIN_TEXT: usize = 200;
const USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/126.0 Safari/537.36 AlpaCanvas";

/// A successfully extracted article.
pub struct ExtractedArticle {
    pub body: NewsBody,
    pub image_url: Option<String>,
}

/// Fetch and extract readable text from a publisher URL.
pub fn fetch(url: &str) -> Result<ExtractedArticle, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(USER_AGENT)
        .timeout(FETCH_TIMEOUT)
        .redirect(reqwest::redirect::Policy::limited(8))
        .build()
        .map_err(|error| format!("article client: {error}"))?;
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("article request: {error}"))?;
    if !response.status().is_success() {
        return Err(format!("article HTTP {}", response.status().as_u16()));
    }
    let bytes = response
        .bytes()
        .map_err(|error| format!("article body: {error}"))?;
    if bytes.len() > MAX_BYTES {
        return Err("article body too large".to_string());
    }
    let html = String::from_utf8_lossy(&bytes);
    extract(&html, url)
}

/// Extract readable blocks from HTML already held in memory.
pub fn extract(html: &str, url: &str) -> Result<ExtractedArticle, String> {
    let config = dom_smoothie::Config {
        max_elements_to_parse: 12_000,
        ..Default::default()
    };
    let mut readability = dom_smoothie::Readability::new(html, Some(url), Some(config))
        .map_err(|error| format!("readability: {error}"))?;
    let article = readability
        .parse()
        .map_err(|error| format!("readability: {error}"))?;
    let text = article.text_content.trim();
    if text.len() < MIN_TEXT {
        return Err("article text too short".to_string());
    }
    let body = blocks_from_text(text);
    if body.is_empty() {
        return Err("article text empty".to_string());
    }
    Ok(ExtractedArticle {
        body,
        image_url: article.image.and_then(|image| absolute_image(url, &image)),
    })
}

fn absolute_image(base: &str, image: &str) -> Option<String> {
    if image.starts_with("http://") || image.starts_with("https://") {
        return Some(image.to_string());
    }
    let base = url::Url::parse(base).ok()?;
    base.join(image).ok().map(|url| url.to_string())
}

fn blocks_from_text(text: &str) -> NewsBody {
    let mut blocks = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        blocks.push(NewsBlock::Paragraph {
            spans: vec![NewsSpan::text(line)],
        });
    }
    NewsBody { blocks }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_paragraphs_from_simple_html() {
        let body = "<html><body><article><h1>Title</h1>            <p>First paragraph with enough words to be useful for a reader.</p>            <p>Second paragraph continues the story and keeps the extraction above the minimum length.</p>            <p>Third paragraph makes sure Readability has enough material to work with.</p>            </article></body></html>";
        let article = extract(body, "https://example.com/story").expect("article");
        assert!(article.body.plain_text().contains("First paragraph"));
        assert!(article.body.plain_text().contains("Third paragraph"));
    }

    #[test]
    fn rejects_empty_pages() {
        assert!(extract("<html><body></body></html>", "https://example.com").is_err());
    }
}
