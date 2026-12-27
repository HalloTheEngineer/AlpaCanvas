use crate::{
    EarningsObservation, Evidence, EvidenceKind, MarketSnapshot, RecommendationSummary,
    ResearchError, Result, ANALYST_FACTOR, EARNINGS_FACTOR,
};
use alpa_finnhub::{EarningsCalendar, EarningsSurprise, Recommendation, Service};
use async_trait::async_trait;
use chrono::{Duration, NaiveDate, Utc};
use serde_json::{json, Value};
use std::{future::Future, sync::Arc};
use tokio_util::sync::CancellationToken;

#[async_trait]
pub trait MarketDataProvider: Send + Sync {
    fn name(&self) -> &str;

    async fn snapshot(
        &self,
        symbol: &str,
        horizon_days: u32,
        cancel: CancellationToken,
    ) -> Result<MarketSnapshot>;
}

/// Finnhub-backed public market data. Endpoint failures degrade coverage rather
/// than being hidden or replaced with fabricated values.
pub struct FinnhubMarketData {
    service: Arc<Service>,
}

impl FinnhubMarketData {
    pub fn new(service: Service) -> Self {
        Self {
            service: Arc::new(service),
        }
    }

    async fn settle<T>(
        &self,
        future: impl Future<Output = std::result::Result<T, alpa_finnhub::Error>>,
        cancel: &CancellationToken,
        label: &str,
        warnings: &mut Vec<String>,
    ) -> Result<Option<T>> {
        let result = tokio::select! {
            _ = cancel.cancelled() => Err(ResearchError::Cancelled),
            result = future => result.map_err(|error| ResearchError::Data(error.to_string())),
        };
        match result {
            Ok(value) => Ok(Some(value)),
            Err(ResearchError::Cancelled) => Err(ResearchError::Cancelled),
            Err(error) => {
                warnings.push(format!("{label} unavailable: {error}"));
                Ok(None)
            }
        }
    }
}

#[async_trait]
impl MarketDataProvider for FinnhubMarketData {
    fn name(&self) -> &str {
        "finnhub"
    }

    async fn snapshot(
        &self,
        symbol: &str,
        horizon_days: u32,
        cancel: CancellationToken,
    ) -> Result<MarketSnapshot> {
        let symbol = symbol.trim().to_ascii_uppercase();
        let mut output = MarketSnapshot::empty(&symbol);
        let mut warnings = Vec::new();

        if let Some(snapshot) = self
            .settle(
                self.service.snapshot(&symbol),
                &cancel,
                "Company profile and metrics",
                &mut warnings,
            )
            .await?
        {
            output.name = snapshot.profile.name.clone();
            output.metrics = snapshot
                .metrics
                .iter()
                .filter_map(|(key, value)| numeric(value).map(|value| (key.clone(), value)))
                .collect();
            if !snapshot.profile.is_empty() {
                let name = snapshot.profile.name.clone().unwrap_or(symbol.clone());
                let mut evidence = Evidence::new(
                    "finnhub:profile",
                    EvidenceKind::MarketData,
                    "Finnhub company profile",
                    format!("{name} company profile"),
                    format!(
                        "Exchange: {}; industry: {}; country: {}",
                        snapshot.profile.exchange.as_deref().unwrap_or("unknown"),
                        snapshot.profile.industry.as_deref().unwrap_or("unknown"),
                        snapshot.profile.country.as_deref().unwrap_or("unknown")
                    ),
                );
                evidence.url = snapshot
                    .profile
                    .weburl
                    .clone()
                    .filter(|url| valid_web_url(url));
                evidence.metadata = json!({"factor": "profile"});
                output.evidence.push(evidence);
            }
            if snapshot.is_empty() {
                warnings.push("No company profile or metrics were returned".to_string());
            }
            push_metrics_evidence(&mut output);
        }

        self.load_peers(&symbol, &cancel, &mut output, &mut warnings)
            .await?;

        if let Some(quote) = self
            .settle(
                self.service.quote(&symbol),
                &cancel,
                "Current quote",
                &mut warnings,
            )
            .await?
        {
            output.price = Some(quote.price);
            output.price_at = quote.at;
        }

        if let Some(rows) = self
            .settle(
                self.service.recommendation(&symbol),
                &cancel,
                "Analyst recommendations",
                &mut warnings,
            )
            .await?
        {
            if let Some(latest) = rows
                .iter()
                .max_by(|left, right| left.period.cmp(&right.period))
            {
                output.recommendation = Some(recommendation_summary(latest));
                let mut evidence = Evidence::new(
                    format!("finnhub:recommendation:{}", latest.period),
                    EvidenceKind::MarketData,
                    "Finnhub analyst recommendations",
                    format!("Analyst recommendations · {}", latest.period),
                    recommendation_text(latest),
                );
                evidence.metadata = json!({"factor": ANALYST_FACTOR, "period": latest.period});
                output.evidence.push(evidence);
            } else {
                warnings.push("No analyst recommendations were returned".to_string());
            }
        }

        if let Some(rows) = self
            .settle(
                self.service.earnings(&symbol),
                &cancel,
                "Earnings surprises",
                &mut warnings,
            )
            .await?
        {
            apply_earnings(&mut output, rows, &mut warnings);
        }

        // Announced quarters are only used to check Webull's reported actual.
        let today = Utc::now().date_naive();
        let from = (today - Duration::days(400)).format("%Y-%m-%d").to_string();
        let to = (today + Duration::days(14)).format("%Y-%m-%d").to_string();
        if let Some(rows) = self
            .settle(
                self.service.earnings_calendar(&symbol, &from, &to),
                &cancel,
                "Earnings calendar",
                &mut warnings,
            )
            .await?
        {
            apply_announcements(&mut output, rows);
        }

        let now = Utc::now();
        let days = i64::from(horizon_days.clamp(1, 90));
        if let Some(rows) = self
            .settle(
                self.service.news(
                    &symbol,
                    &(now - Duration::days(days)).format("%Y-%m-%d").to_string(),
                    &now.format("%Y-%m-%d").to_string(),
                ),
                &cancel,
                "Company news",
                &mut warnings,
            )
            .await?
        {
            let mut rows = rows;
            rows.sort_by_key(|row| std::cmp::Reverse(row.datetime));
            let empty = rows.is_empty();
            for row in rows.into_iter().take(10) {
                let mut evidence = Evidence::new(
                    format!("finnhub:news:{}", row.id),
                    EvidenceKind::News,
                    if row.source.is_empty() {
                        "Finnhub company news"
                    } else {
                        &row.source
                    },
                    if row.headline.is_empty() {
                        "Untitled company news"
                    } else {
                        &row.headline
                    },
                    if row.summary.is_empty() {
                        "No summary supplied"
                    } else {
                        &row.summary
                    },
                );
                evidence.published_at = row.published();
                evidence.url = valid_web_url(&row.url).then(|| row.url.clone());
                evidence.metadata = json!({"factor": "news", "category": row.category});
                output.evidence.push(evidence);
            }
            if empty {
                warnings.push("No company news was returned for the research window".to_string());
            }
        }

        if let Some(rows) = self
            .settle(
                self.service.insiders(&symbol),
                &cancel,
                "Insider transactions",
                &mut warnings,
            )
            .await?
        {
            let mut rows = rows;
            rows.sort_by(|left, right| right.filing_date.cmp(&left.filing_date));
            let mut balance = crate::InsiderBalance::default();
            for row in &rows {
                let code = row.transaction_code.trim().to_ascii_uppercase();
                let shares = row.share.unwrap_or(0.0).abs();
                if code == "P" {
                    balance.buys += 1;
                    balance.bought_shares += shares;
                } else if code == "S" {
                    balance.sells += 1;
                    balance.sold_shares += shares;
                }
            }
            if balance.buys + balance.sells > 0 {
                output.insiders = Some(balance);
            }
            for (index, row) in rows.into_iter().take(10).enumerate() {
                let mut evidence = Evidence::new(
                    format!("finnhub:insider:{}:{}", row.filing_date, index),
                    EvidenceKind::Filing,
                    "Finnhub insider transactions",
                    format!("{} · {}", row.name, row.transaction_code),
                    format!(
                        "Filed {}; transaction {}; shares {:?}; change {:?}; price {:?}",
                        row.filing_date,
                        row.transaction_date,
                        row.share,
                        row.change,
                        row.transaction_price
                    ),
                );
                evidence.metadata = json!({"factor": "insiders", "is_sale": row.is_sale()});
                output.evidence.push(evidence);
            }
        }

        warnings.push(
            "Coverage excludes full financial statements, estimate revisions, transcripts, and dedicated sentiment data"
                .to_string(),
        );
        output.warnings = warnings;
        Ok(output)
    }
}

impl FinnhubMarketData {
    /// Best-effort peer metric maps for cross-sectional standardization.
    async fn load_peers(
        &self,
        symbol: &str,
        cancel: &CancellationToken,
        output: &mut MarketSnapshot,
        warnings: &mut Vec<String>,
    ) -> Result<()> {
        let Some(rows) = self
            .settle(self.service.peers(symbol), cancel, "Peer list", warnings)
            .await?
        else {
            return Ok(());
        };
        let mut peers = rows
            .into_iter()
            .map(|peer| peer.trim().to_ascii_uppercase())
            .filter(|peer| !peer.is_empty() && peer != symbol)
            .collect::<Vec<_>>();
        peers.sort();
        peers.dedup();
        // Fetch a couple of extra candidates because same-issuer classes and
        // duplicate names are filtered after the profiles arrive.
        peers.truncate(10);
        if peers.is_empty() {
            return Ok(());
        }
        let Some(snapshots) = self
            .settle(
                self.service.snapshot_batch(&peers),
                cancel,
                "Peer metrics",
                warnings,
            )
            .await?
        else {
            return Ok(());
        };
        let keys = crate::metric_keys();
        let target_name = output.name.clone();
        let mut seen_issuers = std::collections::BTreeSet::new();
        let mut excluded = 0_usize;
        for (peer, snapshot) in snapshots {
            let peer_name = snapshot.profile.name.as_deref();
            if same_issuer(target_name.as_deref(), peer_name) {
                excluded += 1;
                continue;
            }
            if let Some(issuer) = peer_name.and_then(normalized_issuer) {
                if !seen_issuers.insert(issuer) {
                    excluded += 1;
                    continue;
                }
            }
            if output.peers.len() >= 8 {
                break;
            }
            let metrics = snapshot
                .metrics
                .iter()
                .filter(|(key, _)| keys.contains(key.as_str()))
                .filter_map(|(key, value)| numeric(value).map(|value| (key.clone(), value)))
                .collect::<std::collections::BTreeMap<_, _>>();
            if !metrics.is_empty() {
                output.peers.push(crate::PeerSnapshot {
                    symbol: peer,
                    metrics,
                });
            }
        }
        if excluded > 0 {
            warnings.push(format!(
                "Excluded {excluded} peer snapshot(s) that share the target issuer or duplicate another peer"
            ));
        }
        if output.peers.len() < 5 {
            warnings.push(format!(
                "Only {} peer(s) were usable; pillar z-scores fall back to policy priors for some metrics",
                output.peers.len()
            ));
        }
        Ok(())
    }
}

/// Company names often differ only by legal suffix or share-class marker.
/// Normalizing those lets the peer filter drop both classes of the same issuer.
fn normalized_issuer(name: &str) -> Option<String> {
    const SUFFIXES: &[&str] = &[
        "inc",
        "incorporated",
        "corp",
        "corporation",
        "co",
        "company",
        "ltd",
        "limited",
        "plc",
        "holdings",
        "holding",
        "group",
        "the",
        "class",
        "series",
        "common",
        "stock",
        "a",
        "b",
        "c",
    ];
    let mut tokens = name
        .to_lowercase()
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    while tokens
        .last()
        .is_some_and(|token| SUFFIXES.contains(&token.as_str()))
    {
        tokens.pop();
    }
    let normalized = tokens.join(" ");
    (!normalized.is_empty()).then_some(normalized)
}

fn same_issuer(target: Option<&str>, peer: Option<&str>) -> bool {
    match (
        target.and_then(normalized_issuer),
        peer.and_then(normalized_issuer),
    ) {
        (Some(target), Some(peer)) => target == peer,
        _ => false,
    }
}

fn push_metrics_evidence(output: &mut MarketSnapshot) {
    if output.metrics.is_empty() {
        return;
    }
    let highlights = [
        "peTTM",
        "pb",
        "evEbitdaTTM",
        "grossMarginTTM",
        "operatingMarginTTM",
        "netProfitMarginTTM",
        "roeTTM",
        "revenueGrowthTTMYoy",
        "epsGrowthTTMYoy",
        "52WeekPriceReturnDaily",
        "3MonthADReturnStd",
    ]
    .iter()
    .filter_map(|key| {
        output
            .metrics
            .get(*key)
            .map(|value| format!("{key} {value:.2}"))
    })
    .collect::<Vec<_>>()
    .join(", ");
    let mut evidence = Evidence::new(
        "finnhub:metrics",
        EvidenceKind::MarketData,
        "Finnhub basic financials",
        "Basic financial metrics",
        format!(
            "{} metric(s) available{}",
            output.metrics.len(),
            if highlights.is_empty() {
                String::new()
            } else {
                format!(": {highlights}")
            }
        ),
    );
    evidence.metadata = json!({"factor": "metrics"});
    output.evidence.push(evidence);
}

/// Keep the announced quarters that another source can be matched against.
fn apply_announcements(output: &mut MarketSnapshot, rows: Vec<EarningsCalendar>) {
    output.announcements = rows
        .into_iter()
        .filter_map(|row| {
            let date = NaiveDate::parse_from_str(&row.date, "%Y-%m-%d").ok()?;
            Some(crate::EarningsAnnouncement {
                symbol: row.symbol,
                // Finnhub does not say whether its figure is GAAP or adjusted.
                source: "Finnhub".to_string(),
                basis: crate::ReportBasis::Unstated,
                date: Some(date),
                fiscal_year: row.year.and_then(|value| i32::try_from(value).ok()),
                fiscal_quarter: row.quarter.and_then(|value| i32::try_from(value).ok()),
                actual_eps: row.eps_actual,
                estimate_eps: row.eps_estimate,
                actual_revenue: row.revenue_actual,
                period_end: None,
                filed: None,
                filing: None,
            })
        })
        .collect();
}

fn apply_earnings(
    output: &mut MarketSnapshot,
    rows: Vec<EarningsSurprise>,
    warnings: &mut Vec<String>,
) {
    let mut rows = rows;
    rows.sort_by(|left, right| left.period.cmp(&right.period));
    let rows = rows.into_iter().rev().take(8).collect::<Vec<_>>();
    if rows.is_empty() {
        warnings.push("No earnings surprises were returned".to_string());
        return;
    }
    for (index, row) in rows.iter().enumerate() {
        output.earnings.push(EarningsObservation {
            period: row.period.clone(),
            surprise_percent: row.surprise_percent.filter(|value| value.is_finite()),
        });
        let mut evidence = Evidence::new(
            format!("finnhub:earnings:{}:{}", row.period, index),
            EvidenceKind::Earnings,
            "Finnhub earnings surprises",
            format!("EPS earnings · {}", row.period),
            format!(
                "Estimate {:?}; actual {:?}; surprise {:?}; surprise percent {:?}",
                row.estimate, row.actual, row.surprise, row.surprise_percent
            ),
        );
        evidence.metadata = json!({
            "period": row.period,
            ("factor"): row.surprise_percent.filter(|value| value.is_finite()).map(|_| EARNINGS_FACTOR),
        });
        output.evidence.push(evidence);
    }
}

fn recommendation_summary(row: &Recommendation) -> RecommendationSummary {
    let total = row.total();
    let score = (total > 0).then(|| {
        let weighted = row.strong_buy as f64 + row.buy as f64 * 0.5
            - row.sell as f64 * 0.5
            - row.strong_sell as f64;
        weighted / total as f64
    });
    RecommendationSummary {
        strong_buy: row.strong_buy,
        buy: row.buy,
        hold: row.hold,
        sell: row.sell,
        strong_sell: row.strong_sell,
        score,
    }
}

fn recommendation_text(row: &Recommendation) -> String {
    format!(
        "{} total: {} strong buy, {} buy, {} hold, {} sell, {} strong sell",
        row.total(),
        row.strong_buy,
        row.buy,
        row.hold,
        row.sell,
        row.strong_sell
    )
}

fn numeric(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse::<f64>().ok(),
        _ => None,
    }
    .filter(|value| value.is_finite())
}

fn valid_web_url(value: &str) -> bool {
    reqwest::Url::parse(value)
        .map(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recommendation_score_uses_half_weight_for_regular_ratings() {
        let row = Recommendation {
            strong_buy: 6,
            buy: 2,
            hold: 1,
            sell: 1,
            strong_sell: 0,
            ..Recommendation::default()
        };
        let summary = recommendation_summary(&row);
        assert_eq!(summary.score, Some(0.65));
        assert_eq!(
            recommendation_text(&row),
            "10 total: 6 strong buy, 2 buy, 1 hold, 1 sell, 0 strong sell"
        );
    }

    #[test]
    fn dual_class_names_share_an_issuer() {
        assert!(same_issuer(
            Some("Alphabet Inc."),
            Some("Alphabet Inc. Class A")
        ));
        assert!(same_issuer(
            Some("Berkshire Hathaway Inc. Class A"),
            Some("Berkshire Hathaway Inc. Class B")
        ));
        assert!(same_issuer(
            Some("Meta Platforms, Inc."),
            Some("Meta Platforms, Inc. Class A")
        ));
        assert!(!same_issuer(
            Some("Alphabet Inc."),
            Some("Meta Platforms, Inc.")
        ));
        assert!(!same_issuer(None, Some("Alphabet Inc.")));
        assert_eq!(
            normalized_issuer("Alphabet Inc. Class A").as_deref(),
            Some("alphabet")
        );
    }

    #[test]
    fn announced_quarters_are_kept_for_the_earnings_check() {
        let mut output = MarketSnapshot::empty("AAOI");
        apply_announcements(
            &mut output,
            vec![
                EarningsCalendar {
                    symbol: "AAOI".to_string(),
                    date: "2026-11-05".to_string(),
                    quarter: Some(3),
                    year: Some(2026),
                    eps_actual: Some(0.07),
                    eps_estimate: Some(0.01),
                    ..EarningsCalendar::default()
                },
                // A row without a usable date cannot be matched to a quarter.
                EarningsCalendar {
                    date: "unknown".to_string(),
                    ..EarningsCalendar::default()
                },
            ],
        );
        assert_eq!(output.announcements.len(), 1);
        let row = &output.announcements[0];
        assert_eq!(row.fiscal_year, Some(2026));
        assert_eq!(row.fiscal_quarter, Some(3));
        assert_eq!(row.actual_eps, Some(0.07));
    }

    #[test]
    fn earnings_are_recent_first_and_keep_provenance() {
        let mut output = MarketSnapshot::empty("AAPL");
        let rows = vec![
            EarningsSurprise {
                period: "2026-06-30".to_string(),
                surprise_percent: Some(2.0),
                ..EarningsSurprise::default()
            },
            EarningsSurprise {
                period: "2026-09-30".to_string(),
                surprise_percent: Some(4.0),
                ..EarningsSurprise::default()
            },
        ];
        apply_earnings(&mut output, rows, &mut Vec::new());
        assert_eq!(output.earnings[0].period, "2026-09-30");
        assert_eq!(output.earnings[1].period, "2026-06-30");
        assert!(output
            .evidence
            .iter()
            .all(|row| row.metadata["factor"] == EARNINGS_FACTOR));
    }
}
