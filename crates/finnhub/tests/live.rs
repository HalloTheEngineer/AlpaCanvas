//! Live Finnhub checks.
//!
//! These hit the real API and need a key, so they are ignored by default:
//!
//! ```bash
//! FINNHUB_API_KEY=... cargo test -p alpa-finnhub --test live -- --ignored
//! ```

use alpa_finnhub::{Cache, Client, Service};
use std::time::Duration;

fn service(key: &str, root: &std::path::Path) -> Service {
    Service::with_client(
        Client::new(key)
            .unwrap()
            .with_interval(Duration::from_millis(1100)),
        Cache::new_at(root),
    )
}

#[tokio::test]
#[ignore = "requires FINNHUB_API_KEY"]
async fn live_profiles_metrics_and_partial_coverage() {
    let Ok(key) = std::env::var("FINNHUB_API_KEY") else {
        eprintln!("FINNHUB_API_KEY is not set; skipping");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let service = service(&key, dir.path());

    let symbols = ["AAPL", "LCID", "SPY", "ZZZZZZ"]
        .map(str::to_string)
        .to_vec();
    let map = service.fundamentals(&symbols).await.unwrap();

    let apple = map.get("AAPL").expect("AAPL fundamentals");
    assert_eq!(apple.name.as_deref(), Some("Apple Inc."));
    assert!(apple.market_cap.unwrap_or_default() > 1e12);
    assert!(apple.pe.unwrap_or_default() > 0.0);
    assert_eq!(apple.sector.as_deref(), Some("Technology Services"));

    // A loss maker has no trailing P/E, but the profile and market cap stay.
    let lcid = map.get("LCID").expect("LCID fundamentals");
    assert_eq!(lcid.pe, None);
    assert!(lcid.market_cap.unwrap_or_default() > 0.0);
    assert_eq!(lcid.sector.as_deref(), Some("Consumer Durables"));

    // An unknown symbol is empty and does not fail the batch.
    assert!(!map.contains_key("ZZZZZZ"));

    // The snapshot keeps the raw metric map for the overview.
    let snapshot = service.snapshot("AAPL").await.unwrap();
    assert!(snapshot.metrics.len() > 100);
    assert!(snapshot.metric("epsTTM").unwrap_or_default() > 0.0);
}
