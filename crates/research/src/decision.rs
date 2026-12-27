//! Decision-facing interpretation shared by CLI, saved reports, and GTK.

use crate::{DebateVerdict, PriceModel, ResearchReport, RunStatus};

const EARNINGS_STALE_DAYS: i64 = 120;
use chrono::{DateTime, NaiveDate, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceReadiness {
    Ready,
    ReviewRequired,
    InsufficientEvidence,
}

impl EvidenceReadiness {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ready => "Evidence ready for review",
            Self::ReviewRequired => "Review required",
            Self::InsufficientEvidence => "Insufficient evidence",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValuationRead {
    Upside,
    NearFairValue,
    Downside,
    ModelsDisagree,
    Indicative,
    Unavailable,
}

impl ValuationRead {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Upside => "Upside to fair value",
            Self::NearFairValue => "Near estimated fair value",
            Self::Downside => "Downside to fair value",
            Self::ModelsDisagree => "Models disagree",
            Self::Indicative => "Indicative valuation",
            Self::Unavailable => "Valuation unavailable",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FactorOutlook {
    Positive,
    Mixed,
    Negative,
    Unavailable,
}

impl FactorOutlook {
    pub fn from_score(score: Option<i32>) -> Self {
        match score {
            Some(20..) => Self::Positive,
            Some(..=-20) => Self::Negative,
            Some(_) => Self::Mixed,
            None => Self::Unavailable,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Positive => "Positive factor outlook",
            Self::Mixed => "Mixed factor outlook",
            Self::Negative => "Negative factor outlook",
            Self::Unavailable => "Factor outlook unavailable",
        }
    }
}

/// Earnings evidence shown beside the outlook and valuation reads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EarningsRead {
    pub source: String,
    pub as_of: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_release: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_eps_estimate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_revenue_estimate: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_eps: Option<f64>,
    /// Only set when the reported and estimated EPS share a confirmed basis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_surprise: Option<f64>,
    /// Why the surprise is withheld, for example an unconfirmed basis or an
    /// EPS sign change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_surprise_note: Option<String>,
    /// Whether the build that wrote this brief applied the EPS basis check.
    /// Briefs saved before it lack the flag, and their percentage cannot be
    /// trusted even when it carries no note.
    #[serde(default)]
    pub surprise_checked: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stale: Option<String>,
}

impl EarningsRead {
    pub fn line(&self) -> String {
        let mut parts = Vec::new();
        if let Some(date) = self.next_release {
            let estimates = match (self.next_eps_estimate, self.next_revenue_estimate) {
                (Some(eps), Some(revenue)) => {
                    format!(" · est EPS {eps:+.2} · est revenue {:.1}M", revenue / 1e6)
                }
                (Some(eps), None) => format!(" · est EPS {eps:+.2}"),
                (None, Some(revenue)) => format!(" · est revenue {:.1}M", revenue / 1e6),
                (None, None) => " · no estimates yet".to_string(),
            };
            parts.push(format!("Next report {date}{estimates}"));
        }
        if let (Some(label), Some(eps)) = (self.last_label.as_ref(), self.last_eps) {
            let surprise = match self.last_surprise {
                Some(value) => format!(" · surprise {:+.1}%", value * 100.0),
                None => self
                    .last_surprise_note
                    .as_ref()
                    .map(|_| " · surprise withheld".to_string())
                    .unwrap_or_default(),
            };
            parts.push(format!("{label} EPS {eps:+.2}{surprise}"));
        }
        if parts.is_empty() {
            "Earnings schedule unavailable".to_string()
        } else {
            parts.join(" · ")
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionBrief {
    pub valuation: ValuationRead,
    pub fair_value_gap: Option<f64>,
    pub outlook: FactorOutlook,
    pub horizon_trading_days: u32,
    pub readiness: EvidenceReadiness,
    pub quote_at: Option<DateTime<Utc>>,
    pub financial_period_end: Option<NaiveDate>,
    pub financial_filed: Option<NaiveDate>,
    pub reasons: Vec<String>,
    pub next_check: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invalidation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitivity: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<DecisionComparison>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub earnings: Option<EarningsRead>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionComparison {
    pub run_id: String,
    pub issued_at: DateTime<Utc>,
    pub changes: Vec<String>,
}

impl DecisionComparison {
    pub(crate) fn build(
        current: &ResearchReport,
        previous: &ResearchReport,
        comparable_policy: bool,
    ) -> Self {
        let mut changes = Vec::new();
        if !comparable_policy {
            changes.push(
                "Factor scoring policy changed; scores are not directly comparable".to_string(),
            );
        } else if let Some((new, old)) = current.score.zip(previous.score) {
            changes.push(format!("Factor score {old:+} → {new:+}"));
        }
        if let Some((new, old)) = current
            .fair_value
            .as_ref()
            .and_then(|model| model.available())
            .zip(
                previous
                    .fair_value
                    .as_ref()
                    .and_then(|model| model.available()),
            )
        {
            if new.version == old.version {
                changes.push(format!(
                    "Reference price {:.2} → {:.2}; base fair value {:.2} → {:.2}",
                    old.current_price, new.current_price, old.base, new.base
                ));
            } else {
                changes.push(
                    "Valuation methodology changed; estimates are not directly comparable"
                        .to_string(),
                );
            }
        }
        let current_period = current
            .decision
            .as_ref()
            .and_then(|brief| brief.financial_period_end);
        let previous_period = previous
            .decision
            .as_ref()
            .and_then(|brief| brief.financial_period_end);
        if let Some((new, old)) = current_period
            .zip(previous_period)
            .filter(|(new, old)| new != old)
        {
            changes.push(format!("Financial period {old} → {new}"));
        }
        if changes.is_empty() {
            changes.push("No comparable score or valuation was available".to_string());
        }
        Self {
            run_id: previous.run_id.clone(),
            issued_at: previous.created_at,
            changes,
        }
    }
}

impl DecisionBrief {
    pub(crate) fn build(
        report: &ResearchReport,
        price: Option<f64>,
        quote_at: Option<DateTime<Utc>>,
        period: Option<&alpa_sec::AnnualYear>,
        review_requested: bool,
    ) -> Self {
        let mut reasons = Vec::new();
        let has_price = price.is_some_and(|price| price.is_finite() && price > 0.0);
        let quote_usable = has_price
            && quote_is_current(quote_at, report.completed_at.unwrap_or(report.created_at));
        if !quote_usable {
            reasons.push(
                if !has_price {
                    "A usable current quote is missing"
                } else if quote_at.is_none() {
                    "The quote has no observation timestamp"
                } else {
                    "The quote is stale or later than the report's data window"
                }
                .to_string(),
            );
        }
        if report.status != RunStatus::Completed {
            reasons.push("The thesis or research run is incomplete".to_string());
        }
        if report.debate.as_ref().is_some_and(|review| {
            review.verdict == DebateVerdict::Challenge || !review.unsupported_claims.is_empty()
        }) {
            reasons.push("The red-team review flagged claims that need checking".to_string());
        } else if review_requested && report.debate.is_none() {
            reasons.push("The red-team review was unavailable".to_string());
        }

        let mut valuation = ValuationRead::Unavailable;
        let mut fair_value_gap = None;
        if let Some(value) = report
            .fair_value
            .as_ref()
            .and_then(|model| model.available())
        {
            if quote_usable {
                let gap = value.base / value.current_price - 1.0;
                fair_value_gap = gap.is_finite().then_some(gap);
                let missing_balance_sheet =
                    period.is_none_or(|year| year.cash.is_none() || year.debt.is_none());
                if missing_balance_sheet {
                    reasons.push("Reported cash or debt is missing; enterprise valuation methods are unavailable".to_string());
                }
                let missing_rate = value.macro_snapshot.risk_free.is_none();
                if missing_rate {
                    reasons.push(
                        "No observed risk-free rate; valuation uses a policy assumption"
                            .to_string(),
                    );
                }
                let models_disagree = value
                    .models
                    .iter()
                    .any(|model| model.value > value.current_price * 1.10)
                    && value
                        .models
                        .iter()
                        .any(|model| model.value < value.current_price * 0.90);
                valuation = if models_disagree || (value.high - value.low) / value.base > 1.5 {
                    reasons.push(
                        "Valuation models or assumptions produce materially different conclusions"
                            .to_string(),
                    );
                    ValuationRead::ModelsDisagree
                } else if missing_balance_sheet
                    || missing_rate
                    || value.models.len() < 2
                    || value.confidence < 0.60
                    || period
                        .and_then(|period| period.period_end)
                        .is_none_or(|end| {
                            report.created_at.date_naive().signed_duration_since(end)
                                > TimeDelta::days(550)
                        })
                {
                    reasons.push(
                        "Valuation has limited model support or dated financials".to_string(),
                    );
                    ValuationRead::Indicative
                } else if gap >= 0.10 {
                    ValuationRead::Upside
                } else if gap <= -0.10 {
                    ValuationRead::Downside
                } else {
                    ValuationRead::NearFairValue
                };
            }
        } else {
            reasons.push("No supported fair-value estimate was available".to_string());
        }
        let earnings = report.earnings.as_ref().map(|calendar| {
            let next = calendar.next.as_ref();
            let last = calendar.recent.first();
            let stale = next
                .and_then(|quarter| quarter.estimate_date)
                .map(|date| (calendar.as_of.date_naive() - date).num_days())
                .filter(|days| *days > EARNINGS_STALE_DAYS)
                .map(|days| format!("{days} days old"));
            if next.is_some()
                && next.is_some_and(|quarter| {
                    quarter.estimated_eps.is_none() && quarter.estimated_revenue.is_none()
                })
            {
                reasons.push("The next earnings event has no estimates yet".to_string());
            }
            if next.is_none() {
                reasons.push(
                    "No scheduled earnings event was found in the forward window".to_string(),
                );
            }
            if let Some(stale) = stale.as_ref() {
                reasons.push(format!("Earnings estimates are {stale}"));
            }
            let surprise = last.and_then(|quarter| quarter.usable_eps_surprise());
            let surprise_note = last.and_then(|quarter| quarter.surprise_note());
            // An unconfirmed basis is stated in the earnings line itself; a
            // sign change is an event worth adding to the review list.
            if last.is_some_and(|quarter| quarter.eps_sign_flip()) {
                if let Some(note) = surprise_note.as_ref() {
                    reasons.push(note.clone());
                }
            }
            EarningsRead {
                source: calendar.source.clone(),
                as_of: Some(calendar.as_of),
                next_release: next.map(|quarter| quarter.release_date),
                next_eps_estimate: next.and_then(|quarter| quarter.estimated_eps),
                next_revenue_estimate: next.and_then(|quarter| quarter.estimated_revenue),
                last_label: last.map(|quarter| quarter.label()),
                last_eps: last.and_then(|quarter| quarter.actual_eps),
                last_surprise: surprise,
                last_surprise_note: surprise_note,
                surprise_checked: true,
                stale,
            }
        });
        let outlook = FactorOutlook::from_score(report.score);
        if outlook == FactorOutlook::Unavailable {
            reasons.push("Factor coverage was insufficient for a horizon outlook".to_string());
        }
        let readiness = if !quote_usable
            || (outlook == FactorOutlook::Unavailable && valuation == ValuationRead::Unavailable)
        {
            EvidenceReadiness::InsufficientEvidence
        } else if !reasons.is_empty() {
            EvidenceReadiness::ReviewRequired
        } else {
            EvidenceReadiness::Ready
        };
        Self {
            valuation,
            fair_value_gap,
            outlook,
            horizon_trading_days: report.horizon_trading_days(),
            readiness,
            quote_at,
            financial_period_end: period.and_then(|period| period.period_end),
            financial_filed: period.and_then(|period| period.filed),
            reasons,
            previous: None,
            sensitivity: report
                .fair_value
                .as_ref()
                .and_then(|model| model.available())
                .and_then(|value| value.largest_dcf_sensitivity.as_ref())
                .map(|shock| {
                    format!(
                        "{} moves DCF fair value {:+.1}%",
                        shock.assumption,
                        shock.value_change * 100.0
                    )
                }),
            invalidation: report
                .debate
                .as_ref()
                .and_then(|review| review.invalidation.clone()),
            next_check: (report.status == RunStatus::Completed)
                .then(|| {
                    report
                        .earnings
                        .as_ref()
                        .and_then(|calendar| calendar.next.as_ref())
                        .map(|quarter| {
                            format!(
                                "Check the {} estimates before the {} report",
                                quarter.label(),
                                quarter.release_date
                            )
                        })
                        .or_else(|| report.catalysts.first().cloned())
                })
                .flatten(),
            earnings,
        }
    }

    pub fn valuation_line(&self) -> String {
        let label = self.valuation.label();
        self.fair_value_gap.map_or_else(
            || label.to_string(),
            |gap| format!("{label} · {:+.1}% to base fair value", gap * 100.0),
        )
    }

    pub fn outlook_line(&self) -> String {
        format!(
            "{} trading days · {}",
            self.horizon_trading_days,
            self.outlook.label()
        )
    }

    pub fn sources_line(&self) -> String {
        let quote = self
            .quote_at
            .map(|at| at.format("%Y-%m-%d %H:%M UTC").to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let period = self
            .financial_period_end
            .map(|date| date.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let filed = self
            .financial_filed
            .map(|date| date.to_string())
            .unwrap_or_else(|| "unknown".to_string());
        let earnings = self.earnings.as_ref().map_or_else(
            || "earnings: unavailable".to_string(),
            |read| {
                let at = read
                    .as_of
                    .map(|at| at.format("%Y-%m-%d").to_string())
                    .unwrap_or_else(|| "unknown".to_string());
                format!("earnings: {} · {at}", read.source)
            },
        );
        format!("Quote: {quote} · financial period end: {period} · filed: {filed} · {earnings}")
    }
}

pub(crate) fn quote_is_current(at: Option<DateTime<Utc>>, as_of: DateTime<Utc>) -> bool {
    let Some(at) = at else { return false };
    if at > as_of + TimeDelta::minutes(5) {
        return false;
    }
    // Allow delayed close data to settle. On weekends and holidays the latest
    // completed exchange session still provides the relevant reference close.
    let local = as_of.with_timezone(&chrono_tz::America::New_York);
    let trading_day = local.date_naive();
    let ten_thirty = chrono::NaiveTime::from_hms_opt(10, 30, 0).expect("valid market time");
    if local.time() >= ten_thirty
        && alpa_domain::calendar::regular_close(trading_day).is_some_and(|close| as_of < close)
    {
        return at >= as_of - TimeDelta::hours(1);
    }
    let settled = as_of - TimeDelta::minutes(20);
    (0..10)
        .filter_map(|days| {
            settled
                .date_naive()
                .checked_sub_days(chrono::Days::new(days))
        })
        .filter_map(alpa_domain::calendar::regular_close)
        .find(|close| *close <= settled)
        .is_some_and(|close| at >= close - TimeDelta::minutes(20))
}

impl ResearchReport {
    pub fn decision_brief(&self) -> DecisionBrief {
        if let Some(mut brief) = self.decision.clone() {
            suppress_legacy_surprise(&mut brief);
            return brief;
        }
        let target = match self.price_model.as_ref() {
            Some(PriceModel::Available(target)) => Some(target),
            _ => None,
        };
        let price = target.map(|target| target.current_price).or_else(|| {
            self.fair_value
                .as_ref()?
                .available()
                .map(|value| value.current_price)
        });
        DecisionBrief::build(
            self,
            price,
            target.and_then(|target| target.as_of),
            None,
            false,
        )
    }
}

/// A brief saved before the basis check can still carry a surprise percentage
/// for an unconfirmed basis. It is shown without the percentage; the saved file
/// is left as it was.
pub(crate) fn suppress_legacy_surprise(brief: &mut DecisionBrief) {
    let Some(earnings) = brief.earnings.as_mut() else {
        return;
    };
    // A checked brief can carry a percentage with no note: that is the
    // confirmed-basis case. Only a brief without the flag is untrustworthy.
    if earnings.last_surprise.is_some() && !earnings.surprise_checked {
        earnings.last_surprise = None;
        earnings.last_surprise_note =
            Some("EPS surprise withheld: this saved brief predates the basis check".to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_brief_without_a_basis_note_hides_its_percentage() {
        let mut brief = DecisionBrief {
            earnings: Some(EarningsRead {
                source: "Webull guest earnings calendar".to_string(),
                as_of: Some("2026-12-26T00:00:00Z".parse().unwrap()),
                next_release: None,
                next_eps_estimate: None,
                next_revenue_estimate: None,
                last_label: Some("FY2026 Q3".to_string()),
                last_eps: Some(0.07),
                last_surprise: Some(6.0),
                last_surprise_note: None,
                surprise_checked: false,
                stale: None,
            }),
            ..empty_brief()
        };
        suppress_legacy_surprise(&mut brief);
        let earnings = brief.earnings.as_ref().unwrap();
        assert!(earnings.last_surprise.is_none());
        assert!(earnings
            .last_surprise_note
            .as_deref()
            .unwrap()
            .contains("predates the basis check"));
        assert!(!earnings.line().contains('%'));
    }

    #[test]
    fn a_checked_brief_keeps_a_confirmed_percentage() {
        let mut brief = DecisionBrief {
            earnings: Some(EarningsRead {
                source: "Webull guest earnings calendar".to_string(),
                as_of: Some("2026-12-26T00:00:00Z".parse().unwrap()),
                next_release: None,
                next_eps_estimate: None,
                next_revenue_estimate: None,
                last_label: Some("FY2026 Q3".to_string()),
                last_eps: Some(0.07),
                last_surprise: Some(0.06),
                last_surprise_note: None,
                surprise_checked: true,
                stale: None,
            }),
            ..empty_brief()
        };
        suppress_legacy_surprise(&mut brief);
        let earnings = brief.earnings.as_ref().unwrap();
        // A build that applied the check can legitimately save a percentage
        // with no note; it is not a legacy brief.
        assert_eq!(earnings.last_surprise, Some(0.06));
        assert!(earnings.last_surprise_note.is_none());
        assert!(earnings.line().contains("surprise +6.0%"));
    }

    fn empty_brief() -> DecisionBrief {
        DecisionBrief {
            valuation: ValuationRead::Unavailable,
            fair_value_gap: None,
            outlook: FactorOutlook::Unavailable,
            horizon_trading_days: 63,
            readiness: EvidenceReadiness::InsufficientEvidence,
            quote_at: None,
            financial_period_end: None,
            financial_filed: None,
            reasons: Vec::new(),
            next_check: None,
            invalidation: None,
            sensitivity: None,
            previous: None,
            earnings: None,
        }
    }

    #[test]
    fn earnings_line_names_the_next_report_and_last_surprise() {
        let read = EarningsRead {
            source: "Webull guest earnings calendar".to_string(),
            as_of: Some("2026-12-26T00:00:00Z".parse().unwrap()),
            next_release: Some(NaiveDate::from_ymd_opt(2027, 2, 24).unwrap()),
            next_eps_estimate: Some(0.39),
            next_revenue_estimate: Some(399_880_670.0),
            last_label: Some("FY2026 Q3".to_string()),
            last_eps: Some(0.07),
            last_surprise: Some(6.0),
            last_surprise_note: None,
            surprise_checked: true,
            stale: None,
        };
        let line = read.line();
        assert!(line.contains("Next report 2027-02-24"));
        assert!(line.contains("est EPS +0.39"));
        assert!(line.contains("FY2026 Q3 EPS +0.07"));
        assert!(line.contains("surprise +600.0%"));
    }

    #[test]
    fn an_unconfirmed_basis_withholds_the_surprise_percentage() {
        let read = EarningsRead {
            source: "Webull guest earnings calendar".to_string(),
            as_of: Some("2026-12-26T00:00:00Z".parse().unwrap()),
            next_release: None,
            next_eps_estimate: None,
            next_revenue_estimate: None,
            last_label: Some("FY2026 Q3".to_string()),
            last_eps: Some(0.07),
            last_surprise: None,
            last_surprise_note: Some("FY2026 Q3 EPS surprise withheld".to_string()),
            surprise_checked: true,
            stale: None,
        };
        let line = read.line();
        assert!(line.contains("FY2026 Q3 EPS +0.07"));
        assert!(line.contains("surprise withheld"));
        assert!(!line.contains('%'));
    }

    #[test]
    fn recent_close_is_usable_on_holidays_but_old_intraday_quote_is_not() {
        let quote = Some("2026-11-25T20:59:00Z".parse().unwrap());
        assert!(quote_is_current(
            quote,
            "2026-11-26T19:00:00Z".parse().unwrap()
        ));
        assert!(!quote_is_current(
            quote,
            "2026-11-27T17:00:00Z".parse().unwrap()
        ));
        assert!(!quote_is_current(
            None,
            "2026-11-27T17:00:00Z".parse().unwrap()
        ));
    }
}
