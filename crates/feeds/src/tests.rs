//! Feed parsing tests.

use super::*;
use std::sync::{Arc, Mutex};

#[test]
fn rejects_unsafe_or_malformed_urls() {
    assert!(validate_url("https://example.com/feed.xml").is_ok());
    assert!(validate_url("  http://localhost:8765/feed  ").is_ok());
    assert!(validate_url("file:///etc/passwd").is_err());
    assert!(validate_url("ftp://example.com/feed").is_err());
    assert!(validate_url("https://user:pass@example.com/feed").is_err());
    assert!(validate_url("not a url").is_err());
    assert!(validate_url("").is_err());
}

#[test]
fn feed_ids_are_stable_per_url() {
    let first = FeedConfig::from_url("https://example.com/feed.xml").unwrap();
    let second = FeedConfig::from_url("https://example.com/feed.xml").unwrap();
    let other = FeedConfig::from_url("https://example.com/other.xml").unwrap();
    assert_eq!(first.id, second.id);
    assert_ne!(first.id, other.id);
    assert_eq!(first.title, "example.com");
}

#[test]
fn normalizes_markup_entities_and_whitespace() {
    assert_eq!(
        normalize_body("<p>Apple &amp; <b>MSFT</b></p>  <script>bad</script>"),
        "Apple & MSFT bad"
    );
    let long = "x".repeat(500);
    assert_eq!(normalize_body(&long).chars().count(), 280);
}

fn rss_body() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel>
<title>Example Wire</title>
<link>https://example.com</link>
<item>
  <title>Apple expands services</title>
  <description>A summary &amp; more</description>
  <link>https://example.com/story/1</link>
  <guid>story-1</guid>
  <pubDate>Fri, 05 Dec 2025 14:30:00 +0000</pubDate>
  <category>AAPL</category>
</item>
<item>
  <title>Second story</title>
  <link>https://example.com/story/2</link>
  <guid>story-2</guid>
</item>
</channel></rss>"#
        .to_string()
}

#[test]
fn parses_rss_entries_into_provider_neutral_articles() {
    let feed = FeedConfig::from_url("https://example.com/feed.xml").unwrap();
    let parsed = parser::Builder::new()
        .build()
        .parse(rss_body().as_bytes())
        .unwrap();
    assert_eq!(parsed.title.as_ref().unwrap().content, "Example Wire");
    let now = Utc::now();
    let articles = parsed
        .entries
        .iter()
        .filter_map(|entry| normalize_entry(&feed, "Example Wire", entry, now))
        .collect::<Vec<_>>();
    assert_eq!(articles.len(), 2);
    assert_eq!(articles[0].source, NewsSource::Rss);
    assert_eq!(articles[0].headline, "Apple expands services");
    assert_eq!(articles[0].summary, "A summary & more");
    assert_eq!(articles[0].publisher, "Example Wire");
    assert!(articles[0].id.starts_with(&format!("rss:{}:", feed.id)));
    assert!(articles[0].matches_symbol("AAPL"));
    assert_eq!(articles[1].published_at, now);
}

#[derive(Clone, Default)]
struct CountingObserver {
    events: Arc<Mutex<Vec<String>>>,
}

impl FeedObserver for CountingObserver {
    fn request(&self, _url: &str) {
        self.events.lock().unwrap().push("request".to_string());
    }
    fn response(&self, _url: &str, status: u16, _elapsed_ms: u64, _bytes: usize) {
        self.events
            .lock()
            .unwrap()
            .push(format!("response:{status}"));
    }
    fn error(&self, _url: &str, message: &str) {
        self.events.lock().unwrap().push(format!("error:{message}"));
    }
}

#[tokio::test]
async fn fetch_one_honors_etag_and_reports_network_events() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut buffer = vec![0u8; 8192];
            let read = socket.read(&mut buffer).await.unwrap();
            let request = String::from_utf8_lossy(&buffer[..read]).to_string();
            seen.push(request.contains("if-none-match: \"v1\""));
            let (status, body) = if seen.last() == Some(&true) {
                ("304 Not Modified", String::new())
            } else {
                ("200 OK", rss_body())
            };
            let response = format!(
                "HTTP/1.1 {status}\r\netag: \"v1\"\r\ncontent-type: application/rss+xml\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            socket.write_all(response.as_bytes()).await.unwrap();
            socket.flush().await.ok();
        }
        seen
    });

    let client = Client::new();
    let feed = FeedConfig {
        id: "test-feed".to_string(),
        title: "Test".to_string(),
        url: format!("http://{address}/feed.xml"),
        enabled: true,
    };
    let observer = CountingObserver::default();
    let first = fetch_one(&client, &feed, None, &observer).await.unwrap();
    assert_eq!(first.status, 200);
    assert_eq!(first.articles.len(), 2);
    assert_eq!(first.etag.as_deref(), Some("\"v1\""));
    let second = fetch_one(&client, &feed, first.etag.as_deref(), &observer)
        .await
        .unwrap();
    assert_eq!(second.status, 304);
    assert!(second.articles.is_empty());
    let seen = server.await.unwrap();
    assert_eq!(seen, vec![false, true]);
    assert_eq!(
        observer.events.lock().unwrap().as_slice(),
        &[
            "request".to_string(),
            "response:200".to_string(),
            "request".to_string(),
            "response:304".to_string(),
        ]
    );
}
