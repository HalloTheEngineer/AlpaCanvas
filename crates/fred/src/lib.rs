//! Free FRED CSV client for the small macro panel used by research.
//!
//! The graph CSV endpoint does not need an API key. Series are cached for a
//! day; a stale cached series is preferred over failing the run when FRED is
//! temporarily unavailable.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};
use thiserror::Error;
use tokio::sync::Mutex;

const BASE: &str = "https://fred.stlouisfed.org/graph/fredgraph.csv?id=";
const MAX_BYTES: usize = 2 * 1024 * 1024;
const TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// A cached series older than this is not served, even when FRED is down. A
/// valuation built on a series from weeks ago is not better than no valuation.
const MAX_STALE: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How old the newest observation of each series may be before the run says
/// so. FRED publishes daily, monthly, and quarterly series, so the limit
/// follows the publication cadence rather than one number for all of them.
fn freshness_limit(id: &str) -> Duration {
    match id {
        "A191RL1Q225SBEA" => Duration::from_secs(150 * 24 * 60 * 60),
        "CPIAUCSL" | "UNRATE" => Duration::from_secs(60 * 24 * 60 * 60),
        _ => Duration::from_secs(10 * 24 * 60 * 60),
    }
}

#[derive(Debug, Error)]
pub enum Error {
    #[error("FRED request failed: {0}")]
    Http(String),
    #[error("FRED response is invalid: {0}")]
    Data(String),
    #[error("FRED cache error: {0}")]
    Cache(String),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Observation {
    pub date: NaiveDate,
    pub value: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MacroData {
    pub as_of: Option<DateTime<Utc>>,
    pub risk_free: Option<f64>,
    pub breakeven_inflation: Option<f64>,
    pub credit_spread: Option<f64>,
    pub cpi_yoy: Option<f64>,
    pub gdp_growth: Option<f64>,
    pub unemployment: Option<f64>,
    pub vix: Option<f64>,
    /// West Texas Intermediate spot, dollars per barrel.
    pub wti: Option<f64>,
    /// US dollars per euro.
    pub eur_usd: Option<f64>,
    /// The newest observation date each series contributed, so a caller can
    /// state how current the inputs are instead of implying the run time.
    #[serde(default)]
    pub latest: std::collections::BTreeMap<String, NaiveDate>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

pub struct FredClient {
    http: reqwest::Client,
    cache: PathBuf,
    interval: Duration,
    next: Mutex<Instant>,
}

impl FredClient {
    pub fn discover() -> Self {
        let cache = dirs::cache_dir()
            .map(|root| root.join("alpacanvas").join("fred"))
            .unwrap_or_else(std::env::temp_dir);
        Self::new(cache)
    }

    pub fn new(cache: impl Into<PathBuf>) -> Self {
        Self {
            http: reqwest::Client::builder()
                .user_agent(user_agent())
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_default(),
            cache: cache.into(),
            interval: Duration::from_millis(120),
            next: Mutex::new(Instant::now()),
        }
    }

    pub fn with_interval(mut self, interval: Duration) -> Self {
        self.interval = interval;
        self
    }

    pub async fn macro_data(&self, as_of: DateTime<Utc>) -> MacroData {
        let mut data = MacroData {
            as_of: Some(as_of),
            ..MacroData::default()
        };
        let series = [
            ("DGS10", "10-year Treasury"),
            ("T10YIE", "10-year breakeven"),
            ("BAA10Y", "Baa credit spread"),
            ("CPIAUCSL", "CPI"),
            ("A191RL1Q225SBEA", "real GDP"),
            ("UNRATE", "unemployment"),
            ("VIXCLS", "VIX"),
            ("DCOILWTICO", "WTI"),
            ("DEXUSEU", "euro-dollar"),
        ];
        let mut values = std::collections::BTreeMap::new();
        let mut failures = 0;
        for (id, label) in series {
            match self.series(id, as_of).await {
                Ok(rows) => {
                    let Some(newest) = latest(&rows, as_of).cloned() else {
                        data.warnings
                            .push(format!("{label} has no observation as of this date"));
                        continue;
                    };
                    if let Some(warning) = stale_warning(id, label, as_of.date_naive(), newest.date)
                    {
                        data.warnings.push(warning);
                    }
                    data.latest.insert(id.to_string(), newest.date);
                    values.insert(id, (rows, newest.value));
                }
                Err(error) => {
                    failures += 1;
                    data.warnings.push(format!("{label} unavailable: {error}"));
                }
            }
        }
        if failures == series.len() {
            data.warnings = vec![
                "FRED was unreachable; macro inputs are missing. Check the network or set ALPA_DATA_USER_AGENT to a contact string such as \"Your Name you@example.com\"."
                    .to_string(),
            ];
        }
        data.risk_free = values.get("DGS10").map(|(_, value)| *value / 100.0);
        data.breakeven_inflation = values.get("T10YIE").map(|(_, value)| *value / 100.0);
        data.credit_spread = values.get("BAA10Y").map(|(_, value)| *value / 100.0);
        data.gdp_growth = values
            .get("A191RL1Q225SBEA")
            .map(|(_, value)| *value / 100.0);
        data.unemployment = values.get("UNRATE").map(|(_, value)| *value / 100.0);
        data.vix = values.get("VIXCLS").map(|(_, value)| *value);
        data.wti = values.get("DCOILWTICO").map(|(_, value)| *value);
        data.eur_usd = values.get("DEXUSEU").map(|(_, value)| *value);
        data.cpi_yoy = values.get("CPIAUCSL").and_then(|(rows, _)| {
            let latest = latest(rows, as_of)?;
            let target = latest.date - chrono::Duration::days(365);
            let prior = rows
                .iter()
                .filter(|row| row.date <= target)
                .max_by_key(|row| row.date)?;
            (prior.value > 0.0).then_some(latest.value / prior.value - 1.0)
        });
        if data.cpi_yoy.is_none() {
            data.warnings
                .push("CPI year-over-year is unavailable".to_string());
        }
        data
    }

    pub async fn series(&self, id: &str, as_of: DateTime<Utc>) -> Result<Vec<Observation>> {
        let safe = id
            .chars()
            .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .collect::<String>();
        if safe.is_empty() {
            return Err(Error::Data("invalid FRED series id".to_string()));
        }
        let name = format!("{safe}.csv");
        let body = match self.cached(&name, &format!("{BASE}{safe}")).await {
            Ok(body) => body,
            Err(error) => return Err(error),
        };
        let text = String::from_utf8(body).map_err(|error| Error::Data(error.to_string()))?;
        Ok(parse_csv(&text, as_of))
    }

    async fn cached(&self, name: &str, url: &str) -> Result<Vec<u8>> {
        let path = self.cache.join(name);
        if let Some(body) = fresh(&path) {
            return Ok(body);
        }
        match self.get(url).await {
            Ok(body) => {
                if let Err(error) = save(&self.cache, name, &body) {
                    tracing::warn!(%error, "FRED cache write failed");
                }
                Ok(body)
            }
            // A cached series is a fallback, not a fresh observation, and it
            // expires: after MAX_STALE the provider error is what the caller
            // should see.
            Err(error) => match read_within(&path, MAX_STALE) {
                Some(body) => Ok(body),
                None => Err(error),
            },
        }
    }

    async fn get(&self, url: &str) -> Result<Vec<u8>> {
        self.wait().await;
        let response = self
            .http
            .get(url)
            .send()
            .await
            .map_err(|error| Error::Http(error.to_string()))?;
        if !response.status().is_success() {
            return Err(Error::Http(format!("HTTP {}", response.status().as_u16())));
        }
        if response.content_length().unwrap_or(0) as usize > MAX_BYTES {
            return Err(Error::Data("FRED response is too large".to_string()));
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| Error::Http(error.to_string()))?;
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

/// FRED's edge rejects unidentified clients, so the same contact string as the
/// SEC client is used. One variable configures both.
fn user_agent() -> String {
    [
        "ALPA_DATA_USER_AGENT",
        "ALPA_FRED_USER_AGENT",
        "ALPA_SEC_USER_AGENT",
    ]
    .iter()
    .find_map(|name| std::env::var(name).ok())
    .map(|value| value.trim().to_string())
    .filter(|value| !value.is_empty())
    .unwrap_or_else(|| {
        concat!(
            "AlpaCanvas/",
            env!("CARGO_PKG_VERSION"),
            " (contact not configured; set ALPA_DATA_USER_AGENT)"
        )
        .to_string()
    })
}

fn parse_csv(text: &str, as_of: DateTime<Utc>) -> Vec<Observation> {
    let as_of_date = as_of.date_naive();
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let (date, value) = line.split_once(',')?;
            let date = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").ok()?;
            if date > as_of_date {
                return None;
            }
            let value = value.trim();
            if value.is_empty() || value == "." {
                return None;
            }
            let value = value.parse::<f64>().ok()?;
            value.is_finite().then_some(Observation { date, value })
        })
        .collect()
}

/// A warning when the newest observation is older than the series' cadence
/// allows. FRED lags publication, so a few days is normal; weeks is not.
fn stale_warning(id: &str, label: &str, as_of: NaiveDate, newest: NaiveDate) -> Option<String> {
    let age = as_of.signed_duration_since(newest).num_days();
    let limit = freshness_limit(id).as_secs() / 86_400;
    (age > 0 && u64::try_from(age).unwrap_or(u64::MAX) > limit)
        .then(|| format!("{label} is stale: newest observation is {age} days old"))
}

fn latest(rows: &[Observation], as_of: DateTime<Utc>) -> Option<&Observation> {
    rows.iter()
        .filter(|row| row.date <= as_of.date_naive())
        .max_by_key(|row| row.date)
}

fn fresh(path: &Path) -> Option<Vec<u8>> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).ok()?;
    (age < TTL).then(|| fs::read(path).ok()).flatten()
}

/// A cached body no older than `max_age`, for an outage fallback.
fn read_within(path: &Path, max_age: Duration) -> Option<Vec<u8>> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    let age = SystemTime::now().duration_since(modified).ok()?;
    (age < max_age).then(|| fs::read(path).ok()).flatten()
}

fn save(root: &Path, name: &str, body: &[u8]) -> Result<()> {
    // A unique temporary file per write keeps concurrent app and CLI refreshes
    // from moving each other's half-written series into place.
    alpa_store::atomic_write(root, name, body).map_err(|error| Error::Cache(error.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn parses_csv_and_skips_missing_values() {
        let text = "observation_date,DGS10\n2026-01-01,4.25\n2026-01-02,.\n2026-01-03,4.30\n";
        let as_of = Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap();
        let rows = parse_csv(text, as_of);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].value, 4.25);
    }

    #[test]
    fn an_old_observation_is_reported_as_stale() {
        let as_of = NaiveDate::from_ymd_opt(2026, 12, 27).unwrap();
        // A daily series two days behind is publication lag, not staleness.
        assert!(stale_warning(
            "DGS10",
            "10-year Treasury",
            as_of,
            as_of - chrono::Duration::days(2)
        )
        .is_none());
        assert_eq!(
            stale_warning(
                "DGS10",
                "10-year Treasury",
                as_of,
                as_of - chrono::Duration::days(40)
            ),
            Some("10-year Treasury is stale: newest observation is 40 days old".to_string())
        );
        // A quarterly series keeps a wider allowance.
        assert!(stale_warning(
            "A191RL1Q225SBEA",
            "real GDP",
            as_of,
            as_of - chrono::Duration::days(120)
        )
        .is_none());
    }

    #[test]
    fn an_expired_cache_is_not_served_during_an_outage() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("DGS10.csv");
        std::fs::write(&path, "date,DGS10\n").unwrap();
        assert!(read_within(&path, Duration::from_secs(60)).is_some());
        // Past the bound the file is ignored, so the caller sees the provider
        // error instead of a series from weeks ago.
        assert!(read_within(&path, Duration::ZERO).is_none());
    }

    #[test]
    fn latest_uses_the_as_of_date() {
        let text = "observation_date,DGS10\n2026-01-01,4.25\n2026-01-03,4.30\n";
        let as_of = Utc.with_ymd_and_hms(2026, 1, 2, 0, 0, 0).unwrap();
        let rows = parse_csv(text, as_of);
        assert_eq!(latest(&rows, as_of).unwrap().value, 4.25);
    }
}
