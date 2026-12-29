//! SEC EDGAR client for annual company facts.

use crate::{
    cache::Cache,
    error::{Error, Result},
    facts::{self, AnnualFundamentals},
    interim::{self, Interim},
};
use chrono::{DateTime, Utc};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tokio::sync::Mutex;

const MAX_BYTES: usize = 24 * 1024 * 1024;
const TICKERS_URL: &str = "https://www.sec.gov/files/company_tickers.json";
const FACTS: &str = "https://data.sec.gov/api/xbrl/companyfacts";
const SUBMISSIONS: &str = "https://data.sec.gov/submissions";
const ARCHIVES: &str = "https://www.sec.gov/Archives/edgar/data";
const TICKERS_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const FACTS_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const SUBMISSIONS_TTL: Duration = Duration::from_secs(24 * 60 * 60);
const FILING_TTL: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// A balance sheet older than this is worth reading an interim filing for.
const INTERIM_AFTER_DAYS: i64 = 180;
/// How many 6-K filings are searched for the newest statements.
const INTERIM_FILINGS: usize = 4;
/// How many documents of one filing are read.
const INTERIM_DOCS: usize = 4;

pub struct SecClient {
    http: reqwest::Client,
    cache: Cache,
    user_agent: String,
    interval: Duration,
    next: Mutex<Instant>,
}

impl SecClient {
    pub fn discover() -> Self {
        let cache = dirs::cache_dir()
            .map(|root| root.join("alpacanvas").join("sec"))
            .unwrap_or_else(std::env::temp_dir);
        Self::new(cache, user_agent())
    }

    pub fn new(cache_root: impl Into<PathBuf>, user_agent: impl Into<String>) -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent(concat!("AlpaCanvas/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            cache: Cache::at(cache_root),
            user_agent: user_agent.into(),
            interval: Duration::from_millis(120),
            next: Mutex::new(Instant::now()),
        }
    }

    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    pub async fn annual_fundamentals(
        &self,
        symbol: &str,
        as_of: DateTime<Utc>,
    ) -> Result<AnnualFundamentals> {
        let symbol = symbol.trim().to_ascii_uppercase();
        let (cik, entity) = self.cik_for(&symbol).await?;
        let url = format!("{FACTS}/CIK{cik:010}.json");
        let name = format!("companyfacts-{cik:010}.json");
        let body = self
            .cached(&name, FACTS_TTL, &url)
            .await
            .map_err(|error| match error {
                Error::Auth => Error::Auth,
                other => other,
            })?;
        let value: serde_json::Value = serde_json::from_slice(&body)?;
        let mut parsed = facts::parse(&symbol, &value, as_of)?;
        if parsed.entity_name.is_empty() {
            parsed.entity_name = entity;
        }
        // A foreign issuer files its quarters as 6-K exhibits, which EDGAR does
        // not publish as company facts. When the machine-readable balance is
        // old, the newest interim statements are read instead.
        let stale = parsed.balance.is_none_or(|balance| {
            (as_of.date_naive() - balance.period_end).num_days() > INTERIM_AFTER_DAYS
        });
        if stale {
            // A filing that cannot be read leaves the dated XBRL figure.
            if let Ok(Some(report)) = self.interim_report(cik, as_of).await {
                if parsed
                    .balance
                    .is_none_or(|current| report.balance.period_end > current.period_end)
                {
                    parsed.balance = Some(report.balance);
                }
                // The 6-K also carries the nine-month figures, so a foreign
                // filer gets a trailing total instead of only an annual one.
                if let Some(ttm) = interim::trailing(&report, &parsed.years) {
                    if parsed
                        .ttm
                        .is_none_or(|current| ttm.period_end > current.period_end)
                    {
                        parsed.ttm = Some(ttm);
                    }
                }
            }
        }
        Ok(parsed)
    }

    /// The newest interim statements filed in a 6-K, when they can be read.
    async fn interim_report(&self, cik: u64, as_of: DateTime<Utc>) -> Result<Option<Interim>> {
        let name = format!("submissions-{cik:010}.json");
        let url = format!("{SUBMISSIONS}/CIK{cik:010}.json");
        let body = self.cached(&name, SUBMISSIONS_TTL, &url).await?;
        let value: serde_json::Value = serde_json::from_slice(&body)?;
        let recent = value
            .pointer("/filings/recent")
            .ok_or_else(|| Error::Data("submissions have no recent filings".to_string()))?;
        let forms = recent
            .get("form")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| Error::Data("submissions have no form list".to_string()))?;
        let accessions = recent
            .get("accessionNumber")
            .and_then(serde_json::Value::as_array);
        let dates = recent
            .get("filingDate")
            .and_then(serde_json::Value::as_array);
        let mut filings = Vec::new();
        for (index, form) in forms.iter().enumerate() {
            if form.as_str() != Some("6-K") {
                continue;
            }
            let accession = accessions
                .and_then(|rows| rows.get(index))
                .and_then(serde_json::Value::as_str);
            let filed = dates
                .and_then(|rows| rows.get(index))
                .and_then(serde_json::Value::as_str)
                .and_then(|date| chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
            let (Some(accession), Some(filed)) = (accession, filed) else {
                continue;
            };
            if filed > as_of.date_naive() {
                continue;
            }
            filings.push(accession.to_string());
            if filings.len() == INTERIM_FILINGS {
                break;
            }
        }
        for accession in filings {
            if let Some(report) = self.interim_filing(cik, &accession, as_of).await? {
                return Ok(Some(report));
            }
        }
        Ok(None)
    }

    /// The balance sheet inside one filing's exhibits.
    async fn interim_filing(
        &self,
        cik: u64,
        accession: &str,
        as_of: DateTime<Utc>,
    ) -> Result<Option<Interim>> {
        let directory = accession.replace('-', "");
        let index_url = format!("{ARCHIVES}/{cik}/{directory}/index.json");
        let name = format!("filing-{directory}-index.json");
        let body = self.cached(&name, FILING_TTL, &index_url).await?;
        let value: serde_json::Value = serde_json::from_slice(&body)?;
        let items = value
            .pointer("/directory/item")
            .and_then(serde_json::Value::as_array)
            .ok_or_else(|| Error::Data("filing index has no items".to_string()))?;
        let mut documents = items
            .iter()
            .filter_map(|item| item.get("name").and_then(serde_json::Value::as_str))
            .filter(|name| name.to_ascii_lowercase().ends_with(".htm"))
            .map(str::to_string)
            .collect::<Vec<_>>();
        documents.sort_by_key(|name| {
            if name.to_ascii_lowercase().contains("ex99") {
                0
            } else {
                1
            }
        });
        // A filing sometimes splits the statements across exhibits: the balance
        // sheet in one document, the income statement in another. Each document
        // is tried alone first, then all of them joined, so a split still reads.
        let mut combined = String::new();
        for document in documents.into_iter().take(INTERIM_DOCS) {
            let url = format!("{ARCHIVES}/{cik}/{directory}/{document}");
            let name = format!("filing-{directory}-{document}");
            let body = self.cached(&name, FILING_TTL, &url).await?;
            let html = String::from_utf8_lossy(&body);
            let text = interim::plain(&html);
            if let Some(report) = interim::parse(&text, as_of.date_naive()) {
                return Ok(Some(report));
            }
            combined.push_str(&text);
            combined.push('\n');
        }
        if combined.is_empty() {
            return Ok(None);
        }
        Ok(interim::parse(&combined, as_of.date_naive()))
    }

    async fn cik_for(&self, symbol: &str) -> Result<(u64, String)> {
        let body = self
            .cached("company_tickers.json", TICKERS_TTL, TICKERS_URL)
            .await?;
        let value: serde_json::Value = serde_json::from_slice(&body)?;
        let rows = value
            .as_object()
            .ok_or_else(|| Error::Data("SEC ticker map is not an object".to_string()))?;
        for row in rows.values() {
            let ticker = row.get("ticker").and_then(serde_json::Value::as_str);
            if ticker.is_some_and(|ticker| ticker.eq_ignore_ascii_case(symbol)) {
                let cik = row
                    .get("cik_str")
                    .and_then(serde_json::Value::as_u64)
                    .ok_or_else(|| Error::Data("SEC ticker row has no CIK".to_string()))?;
                let title = row
                    .get("title")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(symbol)
                    .to_string();
                return Ok((cik, title));
            }
        }
        Err(Error::Data(format!("no SEC CIK found for {symbol}")))
    }

    async fn cached(&self, name: &str, ttl: Duration, url: &str) -> Result<Vec<u8>> {
        if let Some(body) = self.cache.read_fresh(name, ttl) {
            return Ok(body);
        }
        match self.get(url).await {
            Ok(body) => {
                let _ = self.cache.write(name, &body);
                Ok(body)
            }
            Err(error) => {
                if let Some(body) = self.cache.read_stale(name) {
                    return Ok(body);
                }
                Err(error)
            }
        }
    }

    async fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.wait().await;
        let response = self
            .http
            .get(url)
            .header("User-Agent", &self.user_agent)
            .header("Accept-Encoding", "gzip, deflate")
            .send()
            .await
            .map_err(|error| Error::Http(error.to_string()))?;
        let status = response.status();
        if matches!(status.as_u16(), 401 | 403) {
            return Err(Error::Auth);
        }
        if status.as_u16() == 429 {
            return Err(Error::RateLimit);
        }
        if !status.is_success() {
            return Err(Error::Http(format!("HTTP {}", status.as_u16())));
        }
        if response.content_length().unwrap_or(0) as usize > MAX_BYTES {
            return Err(Error::Data("SEC response is too large".to_string()));
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| Error::Http(error.to_string()))?;
        if body.len() > MAX_BYTES {
            return Err(Error::Data("SEC response is too large".to_string()));
        }
        Ok(body.to_vec())
    }

    async fn wait(&self) {
        if self.interval.is_zero() {
            return;
        }
        let mut next = self.next.lock().await;
        let now = Instant::now();
        if *next > now {
            tokio::time::sleep(*next - now).await;
        }
        *next = Instant::now() + self.interval;
    }
}

/// EDGAR requires a contact string in the User-Agent. One setting covers both
/// free data clients; the SEC-specific variable stays supported.
pub(crate) fn user_agent() -> String {
    ["ALPA_DATA_USER_AGENT", "ALPA_SEC_USER_AGENT"]
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(default_user_agent)
}

fn default_user_agent() -> String {
    concat!(
        "AlpaCanvas/",
        env!("CARGO_PKG_VERSION"),
        " (contact not configured; set ALPA_DATA_USER_AGENT)"
    )
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_agent_names_the_app_and_points_at_the_override() {
        let value = user_agent();
        assert!(value.contains("AlpaCanvas"));
        if std::env::var("ALPA_DATA_USER_AGENT").is_err()
            && std::env::var("ALPA_SEC_USER_AGENT").is_err()
        {
            assert!(value.contains("ALPA_DATA_USER_AGENT"));
        }
    }
}
