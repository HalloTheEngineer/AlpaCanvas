//! Earnings evidence from Webull's anonymous guest calendar.
//!
//! The data is a read-only cross-check: reported quarters and the next
//! scheduled event with its estimates. It never feeds the score by itself.

use crate::{ResearchError, Result};
use alpa_webull::{EarningsEvent as WebullEarningsEvent, WebullClient};
use async_trait::async_trait;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub const EARNINGS_SOURCE: &str = "Webull guest earnings calendar";
const LOOKBACK_DAYS: i64 = 540;
const LOOKAHEAD_DAYS: i64 = 400;
const RECENT_QUARTERS: usize = 6;
const STALE_ESTIMATE_DAYS: i64 = 120;

#[async_trait]
pub trait EarningsProvider: Send + Sync {
    async fn earnings(&self, symbol: &str, as_of: DateTime<Utc>) -> Result<EarningsReport>;
}

/// Production adapter over the Webull guest client.
pub struct WebullEarnings {
    client: Arc<WebullClient>,
}

impl WebullEarnings {
    pub fn discover() -> Self {
        Self {
            client: Arc::new(WebullClient::discover()),
        }
    }
}

#[async_trait]
impl EarningsProvider for WebullEarnings {
    async fn earnings(&self, symbol: &str, as_of: DateTime<Utc>) -> Result<EarningsReport> {
        let resolution = self
            .client
            .resolution(symbol)
            .await
            .map_err(|error| ResearchError::Data(format!("Webull lookup failed: {error}")))?;
        let instrument = match resolution.instrument {
            Some(instrument) => instrument,
            None if resolution.is_ambiguous() => {
                return Err(ResearchError::Data(format!(
                    "Webull lists {symbol} on {} equally preferred venues; earnings are skipped rather than guessed",
                    resolution.candidates.len()
                )))
            }
            None => {
                return Err(ResearchError::Data(format!(
                    "Webull has no listing for {symbol}"
                )))
            }
        };
        let (events, fetched_at) = self
            .client
            .earnings_with_fetch(
                &instrument,
                as_of.date_naive() - Duration::days(LOOKBACK_DAYS),
                as_of.date_naive() + Duration::days(LOOKAHEAD_DAYS),
            )
            .await
            .map_err(|error| ResearchError::Data(format!("Webull earnings failed: {error}")))?;
        Ok(EarningsReport::from_events_at(
            symbol,
            as_of,
            Some(fetched_at),
            events,
        ))
    }
}

/// Whether independent sources agree on a reported quarter. This is a
/// display-only check: it never changes the score, rating, or fair value.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckVerdict {
    /// Nothing to compare, or one source has no figure for the quarter.
    #[default]
    Insufficient,
    /// Every source with a figure reports the same EPS within tolerance.
    Agrees,
    /// Two reported figures differ beyond tolerance.
    Disagrees,
}

impl CheckVerdict {
    pub fn label(self) -> &'static str {
        match self {
            Self::Insufficient => "not verified",
            Self::Agrees => "sources agree",
            Self::Disagrees => "sources disagree",
        }
    }
}

/// One announced quarter from another provider's calendar or filing, used
/// only to check the reported actual. Quarter and year are that source's
/// fiscal labels.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EarningsAnnouncement {
    /// The listing the provider filed the announcement under. A check never
    /// compares two different listings, even when the fiscal label matches.
    #[serde(default)]
    pub symbol: String,
    /// Who supplied the figure, for example "Finnhub" or "SEC 10-Q".
    #[serde(default)]
    pub source: String,
    /// The basis the source states for its figure; never inferred.
    #[serde(default)]
    pub basis: ReportBasis,
    #[serde(default)]
    pub date: Option<NaiveDate>,
    #[serde(default)]
    pub fiscal_year: Option<i32>,
    #[serde(default)]
    pub fiscal_quarter: Option<i32>,
    #[serde(default)]
    pub actual_eps: Option<f64>,
    #[serde(default)]
    pub estimate_eps: Option<f64>,
    /// Reported revenue in dollars, when the source supplies it.
    #[serde(default)]
    pub actual_revenue: Option<f64>,
    /// Fiscal period end the figure covers, when the source states it.
    #[serde(default)]
    pub period_end: Option<NaiveDate>,
    /// Filing date, when the figure comes from a filing.
    #[serde(default)]
    pub filed: Option<NaiveDate>,
    /// Link to the filing index, when the source can be checked directly.
    #[serde(default)]
    pub filing: Option<String>,
}

/// The accounting basis a source states for its EPS figure. Webull and
/// Finnhub do not label their figures, so most sources report Unstated.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportBasis {
    GaapBasic,
    GaapDiluted,
    Adjusted,
    #[default]
    Unstated,
}

impl ReportBasis {
    pub const fn label(self) -> &'static str {
        match self {
            Self::GaapBasic => "GAAP basic",
            Self::GaapDiluted => "GAAP diluted",
            Self::Adjusted => "adjusted",
            Self::Unstated => "basis unstated",
        }
    }
}

/// One source's reported figure for a quarter, with the basis it states.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceCheck {
    pub source: String,
    pub actual_eps: Option<f64>,
    /// Reported revenue when the source supplies it; compared separately from
    /// EPS because it is a dollar total rather than a per-share measure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub actual_revenue: Option<f64>,
    /// Never inferred: a source that does not say whether its figure is GAAP
    /// or adjusted is recorded as unstated.
    #[serde(default)]
    pub basis: ReportBasis,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
}

/// A reported quarter checked against another provider's announcement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsCheck {
    pub quarter: String,
    pub release_date: NaiveDate,
    pub actual_eps: Option<f64>,
    pub sources: Vec<SourceCheck>,
    pub verdict: CheckVerdict,
    pub notes: Vec<String>,
    /// Fiscal period end of the filing used as the reference, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub period_end: Option<NaiveDate>,
    /// Filing date of that reference.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filed: Option<NaiveDate>,
    /// Filing index on sec.gov, for a reader who wants the source document.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filing: Option<String>,
}

impl EarningsCheck {
    /// Compact line for a table caption.
    pub fn summary_line(&self) -> String {
        let figures = self
            .sources
            .iter()
            .filter_map(|source| {
                let eps = source.actual_eps?;
                let revenue = source
                    .actual_revenue
                    .map(|value| format!(" / {:.1}M", value / 1e6))
                    .unwrap_or_default();
                Some(format!("{} {eps:+.2}{revenue}", source.source))
            })
            .collect::<Vec<_>>()
            .join(" · ");
        format!("{} · {} · {figures}", self.quarter, self.verdict.label())
    }

    /// The filing behind a check: its fiscal period end, filing date, and link
    /// to the filing index. Absent when only a quote provider supplied figures.
    pub fn citation(&self) -> Option<String> {
        let mut parts = Vec::new();
        if let Some(period_end) = self.period_end {
            parts.push(format!("period end {period_end}"));
        }
        if let Some(filed) = self.filed {
            parts.push(format!("filed {filed}"));
        }
        if let Some(filing) = self.filing.as_ref() {
            parts.push(filing.clone());
        }
        (!parts.is_empty()).then(|| parts.join(" · "))
    }

    /// One line for the CLI, the evidence list, and the review prompt.
    pub fn line(&self) -> String {
        let mut parts = vec![format!("{} {}", self.quarter, self.verdict.label())];
        for source in &self.sources {
            let figure = source
                .actual_eps
                .map(|value| format!("{value:+.2}"))
                .unwrap_or_else(|| "n/a".to_string());
            let revenue = source
                .actual_revenue
                .map(|value| format!(" / {:.1}M", value / 1e6))
                .unwrap_or_default();
            parts.push(format!(
                "{} {figure}{revenue} ({})",
                source.source,
                source.basis.label()
            ));
        }
        if let Some(citation) = self.citation() {
            parts.push(citation);
        }
        if !self.notes.is_empty() {
            parts.push(self.notes.join("; "));
        }
        parts.join(" · ")
    }
}

/// How far apart two announcement dates can be and still describe the same
/// event. A quarter is released once, but providers shift a date by days.
pub const MAX_ANNOUNCEMENT_DAYS: i64 = 45;

/// Compare listings the way Webull indexes them, so "BRK.B" and "BRK B" name
/// the same listing. An announcement without a symbol never matches.
fn listing_matches(left: &str, right: &str) -> bool {
    fn normalize(value: &str) -> String {
        value
            .trim()
            .to_ascii_uppercase()
            .replace(['.', '-', '/'], " ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }
    let left = normalize(left);
    !left.is_empty() && left == normalize(right)
}

/// Decimals a published EPS figure carries, treating a whole number as cents.
fn reported_decimals(value: f64) -> u32 {
    let text = format!("{value:.6}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    let decimals = text
        .split_once('.')
        .map_or(0, |(_, fraction)| fraction.len() as u32);
    decimals.clamp(2, 6)
}

/// Two reported EPS figures agree only when they round to the same value at
/// the coarser of the two published precisions. A full unit at that precision
/// is a disagreement, not a rounding difference.
/// Relative difference at which two reported revenue totals are treated as the
/// same figure. Provider summaries round to their own precision.
pub const REVENUE_AGREEMENT_TOLERANCE: f64 = 0.005;

/// Two reported revenue totals agree within a rounding-sized relative margin.
pub fn revenues_agree(left: f64, right: f64) -> bool {
    if !left.is_finite() || !right.is_finite() {
        return false;
    }
    (left - right).abs() <= REVENUE_AGREEMENT_TOLERANCE * left.abs().max(right.abs())
}

pub fn eps_figures_agree(left: f64, right: f64) -> bool {
    if !left.is_finite() || !right.is_finite() {
        return false;
    }
    let decimals = reported_decimals(left).min(reported_decimals(right));
    let factor = 10f64.powi(decimals as i32);
    (left * factor).round() == (right * factor).round()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsReport {
    pub source: String,
    /// When the research run asked for the calendar.
    pub as_of: DateTime<Utc>,
    /// When the served body was actually fetched from Webull. A cached body
    /// keeps its original time, so this can be older than as_of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fetched_at: Option<DateTime<Utc>>,
    pub symbol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<EarningsQuarter>,
    #[serde(default)]
    pub recent: Vec<EarningsQuarter>,
    #[serde(default)]
    pub warnings: Vec<String>,
    /// Display-only comparisons against another provider, when one supplied a
    /// matching announcement. Never feeds the score or the valuation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<EarningsCheck>,
}

/// Whether the reported and estimated EPS figures are known to share a basis.
/// Webull's guest calendar does not label its estimates, so its surprises stay
/// unconfirmed until a filing or another source shows the two match.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EpsBasis {
    Confirmed,
    #[default]
    Unconfirmed,
}

impl EpsBasis {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::Unconfirmed => "unconfirmed",
        }
    }

    pub const fn is_confirmed(self) -> bool {
        matches!(self, Self::Confirmed)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsQuarter {
    pub fiscal_year: i32,
    pub fiscal_quarter: i32,
    pub release_date: NaiveDate,
    pub release_at: Option<DateTime<Utc>>,
    pub actual_eps: Option<f64>,
    pub estimated_eps: Option<f64>,
    pub actual_revenue: Option<f64>,
    pub estimated_revenue: Option<f64>,
    pub estimate_date: Option<NaiveDate>,
    pub upcoming: bool,
    /// Raw ratio of the two figures. It is only meaningful next to the basis;
    /// use usable_eps_surprise for anything shown to a reader.
    #[serde(default)]
    pub surprise_eps: Option<f64>,
    #[serde(default)]
    pub surprise_revenue: Option<f64>,
    #[serde(default)]
    pub eps_basis: EpsBasis,
}

impl EarningsQuarter {
    pub fn label(&self) -> String {
        format!("FY{} Q{}", self.fiscal_year, self.fiscal_quarter)
    }

    /// The EPS surprise is only usable when both figures are on a confirmed
    /// basis and the estimate did not change sign, where a percentage of a
    /// near-zero estimate is not a meaningful comparison.
    pub fn usable_eps_surprise(&self) -> Option<f64> {
        if !self.eps_basis.is_confirmed() || self.eps_sign_flip() {
            return None;
        }
        self.surprise_eps.filter(|value| value.is_finite())
    }

    /// A move across zero between the estimate and the reported figure.
    pub fn eps_sign_flip(&self) -> bool {
        matches!(
            (self.actual_eps, self.estimated_eps),
            (Some(actual), Some(estimated))
                if actual.is_finite()
                    && estimated.is_finite()
                    && (actual > 0.0) != (estimated > 0.0)
        )
    }

    /// Why a surprise is withheld, for the CLI, saved reports, and the brief.
    pub fn surprise_note(&self) -> Option<String> {
        if self.actual_eps.is_none() || self.estimated_eps.is_none() {
            return None;
        }
        if self.eps_sign_flip() {
            return Some(format!(
                "{} EPS moved across zero, so a surprise percentage is not meaningful",
                self.label()
            ));
        }
        if !self.eps_basis.is_confirmed() {
            return Some(format!(
                "{} EPS surprise withheld: the estimate basis is unconfirmed",
                self.label()
            ));
        }
        None
    }
}

impl EarningsQuarter {
    /// Clear the raw percentage unless the basis rule allows it. Used before a
    /// report is serialized or after one is read, so no output path can show a
    /// figure the GUI would withhold.
    pub fn sanitize_surprise(&mut self) {
        if self.usable_eps_surprise().is_none() {
            self.surprise_eps = None;
        }
    }
}

impl EarningsReport {
    /// Apply the basis rule to every quarter in place.
    pub fn sanitize_surprises(&mut self) {
        for quarter in self.recent.iter_mut().chain(self.next.iter_mut()) {
            quarter.sanitize_surprise();
        }
    }

    /// Compare every reported quarter against another provider's announced
    /// figures. A quarter matches only the same listing and fiscal period,
    /// within a window around the release date, and the match must be unique:
    /// two different announcements for one quarter are reported as unverified
    /// instead of picking whichever came first.
    pub fn compare_announcements(&mut self, announcements: &[crate::EarningsAnnouncement]) {
        let mut checks = Vec::new();
        for quarter in &self.recent {
            let mut candidates: Vec<&crate::EarningsAnnouncement> = Vec::new();
            for announcement in announcements {
                if announcement.fiscal_year != Some(quarter.fiscal_year)
                    || announcement.fiscal_quarter != Some(quarter.fiscal_quarter)
                    || !listing_matches(&announcement.symbol, &self.symbol)
                    || !announcement.date.is_none_or(|date| {
                        (date - quarter.release_date).num_days().abs() <= MAX_ANNOUNCEMENT_DAYS
                    })
                {
                    continue;
                }
                // Providers repeat a row across pages; only a genuinely
                // different figure makes the match ambiguous.
                if candidates.iter().any(|kept| {
                    kept.source == announcement.source
                        && kept.date == announcement.date
                        && kept.actual_eps == announcement.actual_eps
                }) {
                    continue;
                }
                candidates.push(announcement);
            }
            if candidates.is_empty() {
                continue;
            }
            let mut sources = vec![SourceCheck {
                source: "Webull".to_string(),
                actual_eps: quarter.actual_eps,
                actual_revenue: quarter.actual_revenue,
                basis: ReportBasis::Unstated,
                reference: None,
            }];
            for candidate in &candidates {
                sources.push(SourceCheck {
                    source: if candidate.source.is_empty() {
                        "Reference".to_string()
                    } else {
                        candidate.source.clone()
                    },
                    actual_eps: candidate.actual_eps,
                    actual_revenue: candidate.actual_revenue,
                    basis: candidate.basis,
                    reference: candidate.date.map(|date| date.to_string()),
                });
            }
            let mut notes = Vec::new();
            // One source reporting two different figures is not a reference,
            // whichever figure happened to come first.
            let conflicted = candidates.iter().find(|candidate| {
                candidates.iter().any(|other| {
                    other.source == candidate.source && other.actual_eps != candidate.actual_eps
                })
            });
            let known = sources
                .iter()
                .map(|source| source.basis)
                .filter(|basis| *basis != ReportBasis::Unstated)
                .collect::<Vec<_>>();
            let reported = sources
                .iter()
                .filter_map(|source| source.actual_eps)
                .collect::<Vec<_>>();
            let revenues = sources
                .iter()
                .filter_map(|source| source.actual_revenue)
                .collect::<Vec<_>>();
            let verdict = if let Some(conflicted) = conflicted {
                notes.push(format!(
                    "{} reported more than one figure for this quarter, so none of them is used",
                    if conflicted.source.is_empty() {
                        "the reference"
                    } else {
                        &conflicted.source
                    }
                ));
                CheckVerdict::Insufficient
            } else if reported.len() < sources.len() {
                notes.push("at least one source has no reported figure".to_string());
                CheckVerdict::Insufficient
            } else if reported
                .windows(2)
                .any(|pair| !eps_figures_agree(pair[0], pair[1]))
            {
                CheckVerdict::Disagrees
            } else if revenues
                .windows(2)
                .any(|pair| !revenues_agree(pair[0], pair[1]))
            {
                notes.push("the reported revenue differs across sources".to_string());
                CheckVerdict::Disagrees
            } else if known.windows(2).any(|pair| pair[0] != pair[1]) {
                notes.push(
                    "the sources state different EPS bases, so their figures are not comparable"
                        .to_string(),
                );
                CheckVerdict::Insufficient
            } else {
                match known.first() {
                    Some(basis) => notes.push(format!(
                        "the reference states {} EPS; agreement covers the reported figure only and the estimate basis stays unconfirmed",
                        basis.label()
                    )),
                    None => notes.push(
                        "every source leaves the EPS basis unstated, so agreement covers the reported figures only and the estimate basis stays unconfirmed"
                            .to_string(),
                    ),
                }
                CheckVerdict::Agrees
            };
            // The citation comes from whichever reference is a filing.
            let cited = candidates
                .iter()
                .find(|candidate| candidate.filing.is_some() || candidate.period_end.is_some());
            checks.push(EarningsCheck {
                quarter: quarter.label(),
                release_date: quarter.release_date,
                actual_eps: quarter.actual_eps,
                sources,
                verdict,
                notes,
                period_end: cited.and_then(|candidate| candidate.period_end),
                filed: cited.and_then(|candidate| candidate.filed),
                filing: cited.and_then(|candidate| candidate.filing.clone()),
            });
        }
        self.checks = checks;
    }

    pub fn from_events(
        symbol: &str,
        as_of: DateTime<Utc>,
        events: Vec<WebullEarningsEvent>,
    ) -> Self {
        Self::from_events_at(symbol, as_of, None, events)
    }

    pub fn from_events_at(
        symbol: &str,
        as_of: DateTime<Utc>,
        fetched_at: Option<DateTime<Utc>>,
        events: Vec<WebullEarningsEvent>,
    ) -> Self {
        let today = as_of.date_naive();
        let mut quarters = events
            .into_iter()
            .map(|event| EarningsQuarter {
                fiscal_year: event.fiscal_year,
                fiscal_quarter: event.fiscal_quarter,
                release_date: event.release_date,
                release_at: event.release_at,
                actual_eps: event.actual_eps,
                estimated_eps: event.estimated_eps,
                actual_revenue: event.actual_revenue,
                estimated_revenue: event.estimated_revenue,
                estimate_date: event.estimate_date,
                upcoming: event.upcoming,
                surprise_eps: event.surprise_eps(),
                surprise_revenue: event.surprise_revenue(),
                // The guest calendar never states whether its estimates are
                // GAAP or adjusted.
                eps_basis: EpsBasis::Unconfirmed,
            })
            .collect::<Vec<_>>();
        quarters.sort_by_key(|quarter| quarter.release_date);
        let next = quarters
            .iter()
            .find(|quarter| quarter.upcoming && quarter.release_date >= today)
            .cloned();
        let mut recent = quarters
            .iter()
            .filter(|quarter| !quarter.upcoming && quarter.release_date <= today)
            .cloned()
            .collect::<Vec<_>>();
        recent.sort_by_key(|quarter| std::cmp::Reverse(quarter.release_date));
        recent.truncate(RECENT_QUARTERS);

        let mut warnings = Vec::new();
        match next.as_ref() {
            Some(next) => {
                if next.estimated_eps.is_none() && next.estimated_revenue.is_none() {
                    warnings.push(format!(
                        "{} has no EPS or revenue estimate yet",
                        next.label()
                    ));
                }
                match next.estimate_date {
                    Some(estimate_date) => {
                        let age = (today - estimate_date).num_days();
                        if age > STALE_ESTIMATE_DAYS {
                            warnings.push(format!("{} estimates are {age} days old", next.label()));
                        }
                    }
                    None => {
                        warnings.push(format!("{} estimates have no update date", next.label()))
                    }
                }
            }
            None => warnings
                .push("No scheduled earnings event was found in the forward window".to_string()),
        }
        if recent.is_empty() {
            warnings.push("No reported quarters were found in the lookback window".to_string());
        }
        if quarters
            .iter()
            .any(|quarter| quarter.actual_eps.is_some() && quarter.estimated_eps.is_none())
        {
            warnings.push(
                "Some reported quarters have no estimate, so surprise is unavailable".to_string(),
            );
        }
        warnings.push(
            "Webull does not state whether estimates are GAAP or adjusted, so EPS surprises are withheld"
                .to_string(),
        );
        // One general note covers the unconfirmed basis; a sign change is a
        // per-quarter event that deserves its own line.
        for quarter in next.iter().chain(recent.iter()) {
            if quarter.eps_sign_flip() {
                if let Some(note) = quarter.surprise_note() {
                    warnings.push(note);
                }
            }
        }

        Self {
            source: EARNINGS_SOURCE.to_string(),
            as_of,
            fetched_at,
            symbol: symbol.to_ascii_uppercase(),
            next,
            recent,
            warnings,
            checks: Vec::new(),
        }
    }

    pub fn last_reported(&self) -> Option<&EarningsQuarter> {
        self.recent.first()
    }

    pub fn evidence_lines(&self) -> Vec<String> {
        self.recent
            .iter()
            .map(|quarter| {
                let note = match quarter.usable_eps_surprise() {
                    Some(surprise) => format!(" (surprise {:+}%)", (surprise * 100.0).round()),
                    None => " (surprise withheld: EPS basis or sign unconfirmed)".to_string(),
                };
                format!(
                    "{} on {}: EPS {} vs {}; revenue {} vs {}{}",
                    quarter.label(),
                    quarter.release_date,
                    money(quarter.actual_eps),
                    money(quarter.estimated_eps),
                    dollars(quarter.actual_revenue),
                    dollars(quarter.estimated_revenue),
                    note
                )
            })
            .collect()
    }
}

fn money(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".to_string(), |value| format!("{value:+.2}"))
}

fn dollars(value: Option<f64>) -> String {
    value.map_or_else(|| "n/a".to_string(), |value| format!("{:.1}M", value / 1e6))
}

#[cfg(test)]
mod tests;
