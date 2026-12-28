//! Cache-aware Finnhub fundamentals service used by the screener and overview.

use crate::{
    cache::Cache,
    client::{Client, Quote},
    error::{Error, Result},
    market::{
        EarningsCalendar, EarningsSurprise, InsiderTransaction, NewsItem, PriceTargetConsensus,
        Recommendation, Upgrade,
    },
    snapshot::Snapshot,
};
use alpa_domain::FundamentalsMap;
use chrono::{Duration, Utc};
use std::collections::{BTreeMap, HashSet};

pub const METRIC_TTL: Duration = Duration::hours(24);
pub const PROFILE_TTL: Duration = Duration::days(30);
pub const MAX_SYMBOLS: usize = 150;

/// A small façade over the client and cache. Callers pass a stored API key;
/// the service never logs or returns it.
pub struct Service {
    client: Client,
    cache: Cache,
}

impl Service {
    pub fn discover(key: impl Into<String>) -> Result<Self> {
        // The UI test harness and self-hosted gateways can point Finnhub at a
        // loopback server; production leaves the variable unset.
        let base = std::env::var("FINNHUB_BASE_URL")
            .ok()
            .filter(|value| !value.trim().is_empty());
        let client = match base.as_deref() {
            Some(base) => Client::with_base(key, base)?,
            None => Client::new(key)?,
        };
        Ok(Self {
            client,
            cache: Cache::discover_for(base.as_deref()),
        })
    }

    pub fn new(key: impl Into<String>, cache_root: impl Into<std::path::PathBuf>) -> Result<Self> {
        Ok(Self {
            client: Client::new(key)?,
            cache: Cache::new_at(cache_root),
        })
    }

    pub fn with_client(client: Client, cache: Cache) -> Self {
        Self { client, cache }
    }

    /// Fill the five screener fields for the supplied symbols.
    pub async fn fundamentals(&self, symbols: &[String]) -> Result<FundamentalsMap> {
        let snapshots = self.snapshots(symbols).await?;
        Ok(snapshots
            .into_iter()
            .filter_map(|(symbol, snapshot)| {
                let fundamentals = snapshot.fundamentals();
                (!fundamentals.is_empty()).then_some((symbol, fundamentals))
            })
            .collect())
    }

    /// A richer snapshot for the stock overview.
    pub async fn snapshot(&self, symbol: &str) -> Result<Snapshot> {
        let mut snapshots = self.snapshots(&[symbol.to_string()]).await?;
        snapshots
            .remove(&symbol.trim().to_ascii_uppercase())
            .ok_or_else(|| Error::Protocol(format!("no snapshot for {symbol}")))
    }

    /// Batch profiles and metrics, used for cross-sectional peer factors.
    pub async fn snapshot_batch(&self, symbols: &[String]) -> Result<BTreeMap<String, Snapshot>> {
        self.snapshots(symbols).await
    }

    pub async fn quote(&self, symbol: &str) -> Result<Quote> {
        self.client.quote(symbol).await
    }

    pub async fn price_targets(&self, symbol: &str) -> Result<PriceTargetConsensus> {
        self.client.price_target(symbol).await
    }

    pub async fn recommendation(&self, symbol: &str) -> Result<Vec<Recommendation>> {
        self.client.recommendation(symbol).await
    }

    pub async fn earnings(&self, symbol: &str) -> Result<Vec<EarningsSurprise>> {
        self.client.earnings(symbol).await
    }

    pub async fn earnings_calendar(
        &self,
        symbol: &str,
        from: &str,
        to: &str,
    ) -> Result<Vec<EarningsCalendar>> {
        self.client.earnings_calendar(symbol, from, to).await
    }

    /// Every symbol's earnings in a window, for a market-wide calendar.
    pub async fn earnings_calendar_range(
        &self,
        from: &str,
        to: &str,
    ) -> Result<Vec<EarningsCalendar>> {
        self.client.earnings_calendar_range(from, to).await
    }

    pub async fn news(&self, symbol: &str, from: &str, to: &str) -> Result<Vec<NewsItem>> {
        self.client.company_news(symbol, from, to).await
    }

    pub async fn insiders(&self, symbol: &str) -> Result<Vec<InsiderTransaction>> {
        self.client.insiders(symbol).await
    }

    pub async fn upgrades(&self, symbol: &str) -> Result<Vec<Upgrade>> {
        self.client.upgrades(symbol).await
    }

    pub async fn peers(&self, symbol: &str) -> Result<Vec<String>> {
        self.client.peers(symbol).await
    }

    async fn snapshots(&self, symbols: &[String]) -> Result<BTreeMap<String, Snapshot>> {
        let wanted = normalize(symbols);
        if wanted.is_empty() {
            return Ok(BTreeMap::new());
        }

        let mut entries = self.cache.load();
        let now = Utc::now();
        let mut dirty = false;
        let mut failures = Vec::new();

        for symbol in &wanted {
            let entry = entries.entry(symbol.clone()).or_default();
            entry.snapshot.symbol = symbol.clone();

            if !entry.profile_fresh(now, PROFILE_TTL) {
                match self.client.profile(symbol).await {
                    Ok(profile) => {
                        entry.snapshot.profile = profile;
                        entry.profile_at = Some(now);
                        dirty = true;
                    }
                    Err(error) => {
                        if fatal(&error) {
                            if dirty {
                                let _ = self.cache.merge_and_save(&entries);
                            }
                            return Err(error);
                        }
                        failures.push(format!("{symbol}: {error}"));
                    }
                }
            }

            if !entry.metrics_fresh(now, METRIC_TTL) {
                match self.client.metrics(symbol).await {
                    Ok(metrics) => {
                        entry.snapshot.metrics = metrics;
                        entry.metrics_at = Some(now);
                        dirty = true;
                    }
                    Err(error) => {
                        if fatal(&error) {
                            if dirty {
                                let _ = self.cache.merge_and_save(&entries);
                            }
                            return Err(error);
                        }
                        failures.push(format!("{symbol}: {error}"));
                    }
                }
            }
        }

        if dirty {
            let _ = self.cache.merge_and_save(&entries);
        }

        let mut output = BTreeMap::new();
        for symbol in &wanted {
            if let Some(entry) = entries.get(symbol) {
                output.insert(symbol.clone(), entry.snapshot.clone());
            }
        }
        if output.values().all(Snapshot::is_empty) && !failures.is_empty() {
            return Err(Error::Http(failures.join("; ")));
        }
        Ok(output)
    }
}

/// Whether a provider-side failure should stop the whole fetch.
fn fatal(error: &Error) -> bool {
    matches!(error, Error::Auth | Error::RateLimit)
}

fn normalize(symbols: &[String]) -> Vec<String> {
    let mut output = Vec::new();
    let mut seen = HashSet::new();
    for symbol in symbols {
        let symbol = symbol.trim().to_ascii_uppercase();
        if symbol.is_empty()
            || symbol.len() > 16
            || !symbol.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '.' | '-')
            })
            || !seen.insert(symbol.clone())
        {
            continue;
        }
        output.push(symbol);
        if output.len() >= MAX_SYMBOLS {
            break;
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Client;
    use chrono::Duration as ChronoDuration;
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    async fn server() -> (String, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let requests = Arc::new(AtomicUsize::new(0));
        let count = requests.clone();
        let handle = tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut buffer = vec![0u8; 16_384];
                let Ok(read) = socket.read(&mut buffer).await else {
                    continue;
                };
                let request = String::from_utf8_lossy(&buffer[..read]).to_string();
                count.fetch_add(1, Ordering::SeqCst);
                let body = if request.contains("profile2") {
                    r#"{"name":"Apple Inc.","finnhubIndustry":"Technology","marketCapitalization":4834420.76}"#.to_string()
                } else {
                    r#"{"metric":{"peTTM":36.6,"dividendYieldIndicatedAnnual":0.5}}"#.to_string()
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                let _ = socket.write_all(response.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });
        (format!("http://{address}/api/v1"), requests, handle)
    }

    fn service(base: &str, root: &std::path::Path) -> Service {
        Service::with_client(
            Client::with_base("test-key", base)
                .unwrap()
                .with_interval(std::time::Duration::ZERO),
            Cache::new_at(root),
        )
    }

    #[tokio::test]
    async fn fundamentals_are_fetched_once_then_served_from_cache() {
        let (base, requests, server) = server().await;
        let dir = tempfile::tempdir().unwrap();
        let service = service(&base, dir.path());
        let map = service.fundamentals(&["AAPL".to_string()]).await.unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        let apple = &map["AAPL"];
        assert_eq!(apple.market_cap, Some(4_834_420.76e6));
        assert_eq!(apple.pe, Some(36.6));
        assert_eq!(apple.sector.as_deref(), Some("Technology Services"));

        let map = service.fundamentals(&["AAPL".to_string()]).await.unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 2);
        assert_eq!(map["AAPL"].pe, Some(36.6));
        server.abort();
    }

    #[tokio::test]
    async fn stale_metrics_refetch_without_the_profile() {
        let (base, requests, server) = server().await;
        let dir = tempfile::tempdir().unwrap();
        let service = service(&base, dir.path());
        service.fundamentals(&["AAPL".to_string()]).await.unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 2);

        let cache = Cache::new_at(dir.path());
        let mut entries = cache.load();
        let entry = entries.get_mut("AAPL").unwrap();
        entry.metrics_at = Some(Utc::now() - ChronoDuration::days(2));
        cache.save(&entries).unwrap();

        service.fundamentals(&["AAPL".to_string()]).await.unwrap();
        assert_eq!(requests.load(Ordering::SeqCst), 3);
        server.abort();
    }

    #[tokio::test]
    async fn snapshots_keep_profile_and_metrics() {
        let (base, _requests, server) = server().await;
        let dir = tempfile::tempdir().unwrap();
        let service = service(&base, dir.path());
        let snapshot = service.snapshot("aapl").await.unwrap();
        assert_eq!(snapshot.symbol, "AAPL");
        assert_eq!(snapshot.profile.name.as_deref(), Some("Apple Inc."));
        assert_eq!(snapshot.metric("peTTM"), Some(36.6));
        server.abort();
    }

    #[tokio::test]
    async fn invalid_symbols_are_skipped() {
        let (base, requests, server) = server().await;
        let dir = tempfile::tempdir().unwrap();
        let service = service(&base, dir.path());
        let map = service
            .fundamentals(&["".to_string(), "BTC/USD".to_string()])
            .await
            .unwrap();
        assert!(map.is_empty());
        assert_eq!(requests.load(Ordering::SeqCst), 0);
        server.abort();
    }
}
