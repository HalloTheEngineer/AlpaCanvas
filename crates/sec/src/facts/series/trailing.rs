//! Trailing totals built from reported quarters.
//!
//! A missing fiscal fourth quarter is the annual total minus the three
//! reported quarters — arithmetic over reported figures, not an estimate.

use super::{annual_durations, quarterly_eps, quarterly_flow};
use crate::facts::Ttm;
use chrono::NaiveDate;
use serde_json::Value;
use std::collections::BTreeMap;

/// Quarterly values of a flow fact, with a missing fiscal fourth quarter filled
/// from the annual total minus the three quarters reported inside that year.
///
/// A company that reports three quarters in 10-Qs leaves the fourth only in the
/// 10-K total. That subtraction is arithmetic on two reported figures, not an
/// estimate, so the sum stays a trailing twelve months.
pub(crate) fn trailing_flow(
    quarters: BTreeMap<NaiveDate, f64>,
    annual: BTreeMap<NaiveDate, f64>,
) -> BTreeMap<NaiveDate, f64> {
    let mut quarters = quarters;
    let ends = annual.keys().copied().collect::<Vec<_>>();
    for (index, end) in ends.iter().copied().enumerate() {
        let Some(total) = annual.get(&end).copied() else {
            continue;
        };
        let previous = index
            .checked_sub(1)
            .and_then(|index| ends.get(index).copied());
        let inside = quarters
            .range((
                std::ops::Bound::Excluded(previous.unwrap_or(end - chrono::Duration::days(400))),
                std::ops::Bound::Included(end),
            ))
            .filter(|(quarter, _)| **quarter != end)
            .map(|(quarter, value)| (*quarter, *value))
            .collect::<Vec<_>>();
        if inside.len() != 3 {
            continue;
        }
        let reported = inside.iter().map(|(_, value)| value).sum::<f64>();
        if total > reported {
            quarters.insert(end, total - reported);
        }
    }
    quarters
}

/// Revenue over the last four reported quarters.
pub(crate) fn trailing_revenue(facts: &Value, as_of: NaiveDate) -> BTreeMap<NaiveDate, f64> {
    trailing_flow(
        quarterly_flow(
            facts,
            &[
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "RevenueFromContractWithCustomerIncludingAssessedTax",
                "Revenues",
                "SalesRevenueNet",
            ],
            as_of,
        ),
        annual_durations(
            facts,
            &[
                "RevenueFromContractWithCustomerExcludingAssessedTax",
                "RevenueFromContractWithCustomerIncludingAssessedTax",
                "Revenues",
                "SalesRevenueNet",
            ],
            &["Revenue", "RevenueFromContractsWithCustomers"],
            as_of,
        ),
    )
}

/// Net income over the last four reported quarters.
pub(crate) fn trailing_net_income(facts: &Value, as_of: NaiveDate) -> BTreeMap<NaiveDate, f64> {
    trailing_flow(
        quarterly_flow(facts, &["NetIncomeLoss", "ProfitLoss"], as_of),
        annual_durations(
            facts,
            &["NetIncomeLoss", "ProfitLoss"],
            &["ProfitLoss", "ProfitLossAttributableToOwnersOfParent"],
            as_of,
        ),
    )
}

/// Operating income over the last four reported quarters.
pub(crate) fn trailing_operating_income(
    facts: &Value,
    as_of: NaiveDate,
) -> BTreeMap<NaiveDate, f64> {
    trailing_flow(
        quarterly_flow(facts, &["OperatingIncomeLoss"], as_of),
        annual_durations(
            facts,
            &["OperatingIncomeLoss"],
            &["ProfitLossFromOperatingActivities"],
            as_of,
        ),
    )
}

/// Trailing diluted EPS: four reported quarters when they exist, otherwise
/// trailing net income over the newest diluted share count. Both are read
/// figures, and the period says which quarters they cover.
pub(crate) fn trailing_eps(facts: &Value, as_of: NaiveDate) -> Option<(NaiveDate, f64)> {
    let mut series = BTreeMap::new();
    for quarter in quarterly_eps(facts, as_of) {
        if let Some(value) = quarter.diluted.or(quarter.basic) {
            series.insert(quarter.period_end, value);
        }
    }
    if let Some(found) = last_four(&series) {
        return Some(found);
    }
    let (end, net) = last_four(&trailing_net_income(facts, as_of))?;
    let shares = latest_diluted_shares(facts, as_of)?;
    (shares > 0.0).then_some((end, net / shares))
}

/// The newest diluted share count, which is the denominator for an EPS built
/// from a trailing total.
pub(crate) fn latest_diluted_shares(facts: &Value, as_of: NaiveDate) -> Option<f64> {
    let mut best: Option<(NaiveDate, f64)> = None;
    for tag in [
        "WeightedAverageNumberOfDilutedSharesOutstanding",
        "WeightedAverageNumberOfSharesOutstandingBasic",
    ] {
        let Some(rows) = facts
            .get("us-gaap")
            .and_then(|value| value.get(tag))
            .and_then(|value| value.get("units"))
            .and_then(|value| value.get("shares"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for row in rows {
            let form = row.get("form").and_then(Value::as_str).unwrap_or_default();
            if !["10-K", "10-Q", "20-F", "40-F"]
                .iter()
                .any(|prefix| form.starts_with(prefix))
            {
                continue;
            }
            let (Some(end), Some(value)) = (
                row.get("end")
                    .and_then(Value::as_str)
                    .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()),
                row.get("val").and_then(Value::as_f64),
            ) else {
                continue;
            };
            if end > as_of || !value.is_finite() || value <= 0.0 {
                continue;
            }
            if best.map(|(current, _)| end > current).unwrap_or(true) {
                best = Some((end, value));
            }
        }
    }
    best.map(|(_, value)| value)
}

/// Four consecutive quarters, summed. Fewer than four is not a TTM figure, so
/// nothing is returned and the caller falls back to the fiscal year.
pub(crate) fn trailing_twelve_months(facts: &Value, as_of: NaiveDate) -> Option<Ttm> {
    let revenue = last_four(&trailing_revenue(facts, as_of));
    let net_income = last_four(&trailing_net_income(facts, as_of));
    let operating_income = last_four(&trailing_operating_income(facts, as_of));
    let eps = trailing_eps(facts, as_of);
    let period_end = revenue
        .as_ref()
        .map(|(end, _)| *end)
        .or_else(|| operating_income.as_ref().map(|(end, _)| *end))
        .or_else(|| net_income.as_ref().map(|(end, _)| *end))
        .or_else(|| eps.as_ref().map(|(end, _)| *end))?;
    if revenue.is_none() && eps.is_none() && net_income.is_none() && operating_income.is_none() {
        return None;
    }
    Some(Ttm {
        revenue: revenue.map(|(_, value)| value),
        eps: eps.map(|(_, value)| value),
        net_income: net_income.map(|(_, value)| value),
        operating_income: operating_income.map(|(_, value)| value),
        period_end,
    })
}

/// The sum of the last four quarterly values, when they are consecutive.
pub(crate) fn last_four(series: &BTreeMap<NaiveDate, f64>) -> Option<(NaiveDate, f64)> {
    let ends = series.keys().rev().take(4).copied().collect::<Vec<_>>();
    if ends.len() < 4 {
        return None;
    }
    // Newest first: each earlier end must be about a quarter before the next.
    for pair in ends.windows(2) {
        let gap = (pair[0] - pair[1]).num_days();
        if !(60..=110).contains(&gap) {
            return None;
        }
    }
    let total = ends.iter().filter_map(|end| series.get(end)).sum::<f64>();
    Some((ends[0], total))
}
