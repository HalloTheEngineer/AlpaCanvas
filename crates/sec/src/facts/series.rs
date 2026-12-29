//! Quarterly, trailing and balance-sheet readers over company facts.
//!
//! Every figure here is a value the filing states, or arithmetic over such
//! values (a fiscal fourth quarter is the annual total minus the three
//! reported quarters). Nothing is estimated, and a period that cannot be
//! completed is left unstated.

use super::{Balance, QuarterlyEps};
use chrono::{Datelike, NaiveDate};
use serde_json::Value;
use std::collections::BTreeMap;

mod trailing;
pub(super) use trailing::*;

#[derive(Clone, Copy)]
pub(super) struct FactPoint {
    end: NaiveDate,
    filed: NaiveDate,
    value: f64,
}

pub(super) fn quarterly_eps(facts: &Value, as_of: NaiveDate) -> Vec<QuarterlyEps> {
    let basic = quarterly_eps_series(facts, "EarningsPerShareBasic", as_of);
    let diluted = quarterly_eps_series(facts, "EarningsPerShareDiluted", as_of);
    let mut rows: BTreeMap<NaiveDate, QuarterlyEps> = BTreeMap::new();
    for (end, row) in basic.iter().chain(diluted.iter()) {
        let entry = rows.entry(*end).or_insert_with(|| QuarterlyEps {
            fiscal_year: row.fiscal_year,
            fiscal_quarter: row.fiscal_quarter,
            period_end: *end,
            filed: row.filed,
            form: row.form.clone(),
            accession: row.accession.clone(),
            basic: None,
            diluted: None,
            revenue: None,
        });
        // A later filing for the same period supersedes the earlier figure.
        if row.filed > entry.filed {
            entry.filed = row.filed;
            entry.form = row.form.clone();
            entry.accession = row.accession.clone();
            entry.fiscal_year = row.fiscal_year;
            entry.fiscal_quarter = row.fiscal_quarter;
        }
    }
    for (end, row) in &basic {
        if let Some(entry) = rows.get_mut(end) {
            entry.basic = Some(row.value);
        }
    }
    for (end, row) in &diluted {
        if let Some(entry) = rows.get_mut(end) {
            entry.diluted = Some(row.value);
        }
    }
    // Revenue is matched on the same period end, so a check can compare the
    // reported top line next to the EPS figure.
    for (end, value) in quarterly_flow(
        facts,
        &[
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "RevenueFromContractWithCustomerIncludingAssessedTax",
            "Revenues",
            "SalesRevenueNet",
        ],
        as_of,
    ) {
        if let Some(entry) = rows.get_mut(&end) {
            entry.revenue = Some(value);
        }
    }
    let rows = rows.into_values().collect::<Vec<_>>();
    // Keep ten years of quarters at most; the newest matter for a check.
    let skip = rows.len().saturating_sub(40);
    rows.into_iter().skip(skip).collect()
}

/// Quarterly revenue from the first revenue tag that reports a period.
/// Quarterly values of a flow fact: rows whose duration is about a quarter.
pub(super) fn quarterly_flow(
    facts: &Value,
    tags: &[&str],
    as_of: NaiveDate,
) -> BTreeMap<NaiveDate, f64> {
    let mut output = BTreeMap::new();
    for tag in tags {
        let Some(rows) = facts
            .get("us-gaap")
            .and_then(|value| value.get(*tag))
            .and_then(|value| value.get("units"))
            .and_then(|value| value.get("USD"))
            .and_then(Value::as_array)
        else {
            continue;
        };
        let mut series: BTreeMap<NaiveDate, (NaiveDate, f64)> = BTreeMap::new();
        for row in rows {
            let Some(form) = row.get("form").and_then(Value::as_str) else {
                continue;
            };
            if !(form.starts_with("10-Q") || form.starts_with("10-K")) {
                continue;
            }
            let Some(value) = row.get("val").and_then(Value::as_f64) else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            let date = |key: &str| {
                row.get(key)
                    .and_then(Value::as_str)
                    .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
            };
            let (Some(start), Some(end), Some(filed)) = (date("start"), date("end"), date("filed"))
            else {
                continue;
            };
            if !(80..=100).contains(&(end - start).num_days()) || filed > as_of {
                continue;
            }
            let replace = series
                .get(&end)
                .map(|(current, _)| filed > *current)
                .unwrap_or(true);
            if replace {
                series.insert(end, (filed, value));
            }
        }
        for (end, (_, value)) in series {
            output.entry(end).or_insert(value);
        }
    }
    output
}

pub(super) struct EpsRow {
    fiscal_year: Option<i32>,
    fiscal_quarter: Option<i32>,
    filed: NaiveDate,
    form: String,
    accession: Option<String>,
    value: f64,
}

pub(super) fn quarterly_eps_series(
    facts: &Value,
    tag: &str,
    as_of: NaiveDate,
) -> BTreeMap<NaiveDate, EpsRow> {
    let mut output = BTreeMap::new();
    let Some(rows) = facts
        .get("us-gaap")
        .and_then(|value| value.get(tag))
        .and_then(|value| value.get("units"))
        .and_then(|value| value.get("USD/shares"))
        .and_then(Value::as_array)
    else {
        return output;
    };
    for row in rows {
        let Some(form) = row.get("form").and_then(Value::as_str) else {
            continue;
        };
        if !(form.starts_with("10-Q") || form.starts_with("10-K")) {
            continue;
        }
        let Some(value) = row.get("val").and_then(Value::as_f64) else {
            continue;
        };
        if !value.is_finite() {
            continue;
        }
        let date = |key: &str| {
            row.get(key)
                .and_then(Value::as_str)
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
        };
        let (Some(start), Some(end), Some(filed)) = (date("start"), date("end"), date("filed"))
        else {
            continue;
        };
        let days = (end - start).num_days();
        if !(80..=100).contains(&days) || filed > as_of {
            continue;
        }
        let candidate = EpsRow {
            fiscal_year: row
                .get("fy")
                .and_then(Value::as_i64)
                .and_then(|value| i32::try_from(value).ok()),
            fiscal_quarter: row
                .get("fp")
                .and_then(Value::as_str)
                .and_then(quarter_number),
            filed,
            form: form.to_string(),
            accession: row.get("accn").and_then(Value::as_str).map(str::to_string),
            value,
        };
        let replace = output
            .get(&end)
            .map(|current: &EpsRow| candidate.filed > current.filed)
            .unwrap_or(true);
        if replace {
            output.insert(end, candidate);
        }
    }
    output
}

pub(super) fn quarter_number(period: &str) -> Option<i32> {
    match period {
        "Q1" => Some(1),
        "Q2" => Some(2),
        "Q3" => Some(3),
        "Q4" => Some(4),
        _ => None,
    }
}

pub(super) fn merge_debt(
    long_term: &BTreeMap<i32, FactPoint>,
    long_total: &BTreeMap<i32, FactPoint>,
    current: &BTreeMap<i32, FactPoint>,
) -> BTreeMap<i32, FactPoint> {
    let mut output = BTreeMap::new();
    for year in long_term
        .keys()
        .chain(long_total.keys())
        .chain(current.keys())
        .copied()
        .collect::<std::collections::BTreeSet<_>>()
    {
        if let (Some(long), Some(short)) = (long_term.get(&year), current.get(&year)) {
            output.insert(
                year,
                FactPoint {
                    end: long.end.max(short.end),
                    filed: long.filed.max(short.filed),
                    value: long.value + short.value,
                },
            );
        } else if let Some(total) = long_total.get(&year) {
            output.insert(year, clone_point(total));
        } else if let Some(long) = long_term.get(&year) {
            output.insert(year, clone_point(long));
        } else if let Some(short) = current.get(&year) {
            output.insert(year, clone_point(short));
        }
    }
    output
}

pub(super) fn clone_point(point: &FactPoint) -> FactPoint {
    FactPoint {
        end: point.end,
        filed: point.filed,
        value: point.value,
    }
}

pub(super) fn value_at(series: &BTreeMap<i32, FactPoint>, year: i32) -> Option<f64> {
    series.get(&year).map(|point| point.value)
}

pub(super) fn latest_date(
    left: &BTreeMap<i32, FactPoint>,
    second: &BTreeMap<i32, FactPoint>,
    third: &BTreeMap<i32, FactPoint>,
    fourth: &BTreeMap<i32, FactPoint>,
    year: i32,
) -> Option<NaiveDate> {
    [left, second, third, fourth]
        .iter()
        .filter_map(|series| series.get(&year).map(|point| point.end))
        .max()
}

pub(super) fn latest_filed(
    left: &BTreeMap<i32, FactPoint>,
    second: &BTreeMap<i32, FactPoint>,
    third: &BTreeMap<i32, FactPoint>,
    fourth: &BTreeMap<i32, FactPoint>,
    year: i32,
) -> Option<NaiveDate> {
    [left, second, third, fourth]
        .iter()
        .filter_map(|series| series.get(&year).map(|point| point.filed))
        .max()
}

/// One instant fact: the newest period end on or before `as_of`, newest filing
/// winning when a period is restated.
pub(super) fn instant_point(
    facts: &Value,
    taxonomies: &[(&str, &[&str])],
    unit: &str,
    as_of: NaiveDate,
) -> Option<FactPoint> {
    let mut best: Option<FactPoint> = None;
    for (taxonomy, tags) in taxonomies {
        for tag in *tags {
            let Some(rows) = facts
                .get(*taxonomy)
                .and_then(|value| value.get(*tag))
                .and_then(|value| value.get("units"))
                .and_then(|value| value.get(unit))
                .and_then(Value::as_array)
            else {
                continue;
            };
            for row in rows {
                let Some(form) = row.get("form").and_then(Value::as_str) else {
                    continue;
                };
                // A balance sheet is stated by an annual or a quarterly report;
                // a 6-K does not carry one in a comparable shape.
                if !(form.starts_with("10-K")
                    || form.starts_with("10-Q")
                    || form.starts_with("20-F")
                    || form.starts_with("40-F"))
                {
                    continue;
                }
                let Some(value) = row.get("val").and_then(Value::as_f64) else {
                    continue;
                };
                if !value.is_finite() {
                    continue;
                }
                let date = |key: &str| {
                    row.get(key)
                        .and_then(Value::as_str)
                        .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
                };
                let (Some(end), Some(filed)) = (date("end"), date("filed")) else {
                    continue;
                };
                if end > as_of {
                    continue;
                }
                let replace = best
                    .map(|current| (end, filed) > (current.end, current.filed))
                    .unwrap_or(true);
                if replace {
                    best = Some(FactPoint { end, filed, value });
                }
            }
        }
    }
    best
}

/// Cash and debt from the newest filing, quarterly included.
pub(super) fn balance_sheet(facts: &Value, as_of: NaiveDate) -> Option<Balance> {
    let cash = instant_point(
        facts,
        &[
            (
                "us-gaap",
                &[
                    "CashAndCashEquivalentsAtCarryingValue",
                    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                ],
            ),
            (
                "ifrs-full",
                &[
                    "CashAndCashEquivalents",
                    "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
                ],
            ),
        ],
        "USD",
        as_of,
    );
    let long = instant_point(
        facts,
        &[
            (
                "us-gaap",
                &[
                    "LongTermDebtNoncurrent",
                    "LongTermDebt",
                    "LongTermNotesPayable",
                    "ConvertibleNotesPayable",
                ],
            ),
            (
                "ifrs-full",
                &[
                    "LongTermBorrowings",
                    "NoncurrentPortionOfLongtermBorrowings",
                ],
            ),
        ],
        "USD",
        as_of,
    );
    let current = instant_point(
        facts,
        &[
            (
                "us-gaap",
                &[
                    "DebtCurrent",
                    "LongTermDebtCurrent",
                    "ShortTermBorrowings",
                    "NotesPayableCurrent",
                ],
            ),
            (
                "ifrs-full",
                &["ShorttermBorrowings", "CurrentPortionOfLongtermBorrowings"],
            ),
        ],
        "USD",
        as_of,
    );
    // US GAAP splits debt into non-current and current, which must be summed
    // rather than double counted; IFRS filers state one total. Both shapes can
    // be present in one file when an issuer changed regimes, so the newest
    // period wins, and the US GAAP sum breaks a tie.
    let stated = long
        .map(|long| match current {
            Some(current) => (long.value + current.value, long.end.max(current.end)),
            None => (long.value, long.end),
        })
        .or_else(|| current.map(|only| (only.value, only.end)));
    let total = instant_point(facts, &[("ifrs-full", &["Borrowings"])], "USD", as_of)
        .map(|total| (total.value, total.end));
    let debt = match (stated, total) {
        (Some(us), Some(ifrs)) => Some(if us.1 >= ifrs.1 { us } else { ifrs }),
        (Some(only), None) | (None, Some(only)) => Some(only),
        (None, None) => None,
    };
    // A debt figure several quarters older than the cash beside it would read as
    // current when it is not; the field is left unstated instead.
    let debt = match (cash, debt) {
        (Some(cash), Some((_, end))) if (cash.end - end).num_days() > 120 => None,
        (_, debt) => debt.map(|(value, _)| value),
    };
    let period_end = [
        cash.map(|point| point.end),
        long.map(|point| point.end),
        current.map(|point| point.end),
    ]
    .into_iter()
    .flatten()
    .max()?;
    if cash.is_none() && debt.is_none() {
        return None;
    }
    Some(Balance {
        cash: cash.map(|point| point.value),
        debt,
        period_end,
    })
}

/// Year-long durations for a flow fact, from any annual or foreign annual form.
pub(super) fn annual_durations(
    facts: &Value,
    us_tags: &[&str],
    ifrs_tags: &[&str],
    as_of: NaiveDate,
) -> BTreeMap<NaiveDate, f64> {
    let mut output = BTreeMap::new();
    for (taxonomy, tags) in [("us-gaap", us_tags), ("ifrs-full", ifrs_tags)] {
        for tag in tags {
            let Some(rows) = facts
                .get(taxonomy)
                .and_then(|value| value.get(*tag))
                .and_then(|value| value.get("units"))
                .and_then(|value| value.get("USD"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            for row in rows {
                let form = row.get("form").and_then(Value::as_str).unwrap_or_default();
                if !["10-K", "20-F", "40-F"]
                    .iter()
                    .any(|prefix| form.starts_with(prefix))
                {
                    continue;
                }
                let (Some(start), Some(end), Some(value)) = (
                    row.get("start").and_then(Value::as_str),
                    row.get("end").and_then(Value::as_str),
                    row.get("val").and_then(Value::as_f64),
                ) else {
                    continue;
                };
                let (Ok(start), Ok(end)) = (
                    NaiveDate::parse_from_str(start, "%Y-%m-%d"),
                    NaiveDate::parse_from_str(end, "%Y-%m-%d"),
                ) else {
                    continue;
                };
                if !(300..=400).contains(&(end - start).num_days())
                    || end > as_of
                    || !value.is_finite()
                {
                    continue;
                }
                output.insert(end, value);
            }
        }
    }
    output
}

pub(super) fn annual_series(
    facts: &Value,
    taxonomy: &str,
    tags: &[&str],
    unit: &str,
    as_of: NaiveDate,
    flow: bool,
) -> BTreeMap<i32, FactPoint> {
    annual_series_forms(
        facts,
        taxonomy,
        tags,
        unit,
        as_of,
        flow,
        &["10-K", "20-F", "40-F"],
    )
}

/// The same reader for a selected set of forms, so a 20-F filer's annual
/// figures are read instead of leaving the whole statement empty.
pub(super) fn annual_series_forms(
    facts: &Value,
    taxonomy: &str,
    tags: &[&str],
    unit: &str,
    as_of: NaiveDate,
    flow: bool,
    forms: &[&str],
) -> BTreeMap<i32, FactPoint> {
    let mut output = BTreeMap::new();
    for tag in tags {
        let Some(rows) = facts
            .get(taxonomy)
            .and_then(|value| value.get(*tag))
            .and_then(|value| value.get("units"))
            .and_then(|value| value.get(unit))
            .and_then(Value::as_array)
        else {
            continue;
        };
        for row in rows {
            let Some(form) = row.get("form").and_then(Value::as_str) else {
                continue;
            };
            if !forms.iter().any(|prefix| form.starts_with(prefix)) {
                continue;
            }
            let Some(value) = row.get("val").and_then(Value::as_f64) else {
                continue;
            };
            if !value.is_finite() {
                continue;
            }
            let Some(filed) = row
                .get("filed")
                .and_then(Value::as_str)
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
            else {
                continue;
            };
            if filed > as_of {
                continue;
            }
            let Some(end) = row
                .get("end")
                .and_then(Value::as_str)
                .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
            else {
                continue;
            };
            if flow {
                let Some(start) = row
                    .get("start")
                    .and_then(Value::as_str)
                    .and_then(|value| NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
                else {
                    continue;
                };
                let days = (end - start).num_days();
                if !(300..=400).contains(&days) {
                    continue;
                }
            }
            let year = end.year();
            let candidate = FactPoint { end, filed, value };
            let replace = output
                .get(&year)
                .map(|current: &FactPoint| {
                    candidate.end > current.end
                        || (candidate.end == current.end && candidate.filed > current.filed)
                })
                .unwrap_or(true);
            if replace {
                output.insert(year, candidate);
            }
        }
    }
    output
}
