//! Parse SEC companyfacts into annual fundamentals.
//!
//! The parser is deliberately conservative: it only accepts annual 10-K
//! facts filed on or before the requested date, prefers the listed tag order,
//! and leaves missing values as `None` rather than filling them from another
//! period.

use crate::error::{Error, Result};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnnualFundamentals {
    pub symbol: String,
    pub cik: u64,
    pub entity_name: String,
    pub years: Vec<AnnualYear>,
    /// Reported quarterly EPS from 10-Q filings, used only as a reference for
    /// a cross-source earnings check. Never a valuation input.
    #[serde(default)]
    pub quarters: Vec<QuarterlyEps>,
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// One reported quarter's EPS as filed with the SEC. The filing states the
/// basis, which is what makes it usable as a reference.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct QuarterlyEps {
    #[serde(default)]
    pub fiscal_year: Option<i32>,
    #[serde(default)]
    pub fiscal_quarter: Option<i32>,
    pub period_end: NaiveDate,
    pub filed: NaiveDate,
    pub form: String,
    /// SEC accession number of the filing this row came from, used to link the
    /// filing index. Dashes are kept exactly as filed.
    #[serde(default)]
    pub accession: Option<String>,
    #[serde(default)]
    pub basic: Option<f64>,
    #[serde(default)]
    pub diluted: Option<f64>,
    /// Reported quarterly revenue in dollars, for a display-only cross-check.
    #[serde(default)]
    pub revenue: Option<f64>,
}

impl QuarterlyEps {
    /// Diluted EPS is what issuers quote at the top of a release, so it is the
    /// preferred reference; basic is used when diluted was not filed.
    pub fn reported(&self) -> Option<(f64, &'static str)> {
        self.diluted
            .map(|value| (value, "GAAP diluted"))
            .or_else(|| self.basic.map(|value| (value, "GAAP basic")))
    }
}

impl AnnualFundamentals {
    pub fn latest(&self) -> Option<&AnnualYear> {
        self.years.last()
    }

    pub fn usable_years(&self) -> usize {
        self.years
            .iter()
            .filter(|year| year.revenue.is_some() && year.equity.is_some())
            .count()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnnualYear {
    pub fiscal_year: i32,
    #[serde(default)]
    pub period_end: Option<NaiveDate>,
    #[serde(default)]
    pub filed: Option<NaiveDate>,
    pub revenue: Option<f64>,
    pub gross_profit: Option<f64>,
    pub operating_income: Option<f64>,
    pub pretax_income: Option<f64>,
    pub tax_expense: Option<f64>,
    pub net_income: Option<f64>,
    pub depreciation_amortization: Option<f64>,
    pub capex: Option<f64>,
    pub operating_cash_flow: Option<f64>,
    pub equity: Option<f64>,
    pub assets: Option<f64>,
    pub cash: Option<f64>,
    pub debt: Option<f64>,
    pub shares: Option<f64>,
    pub dividends: Option<f64>,
}

impl AnnualYear {
    pub fn ebitda(&self) -> Option<f64> {
        match (self.operating_income, self.depreciation_amortization) {
            (Some(income), Some(da)) => Some(income + da),
            _ => None,
        }
    }

    pub fn free_cash_flow(&self) -> Option<f64> {
        match (self.operating_cash_flow, self.capex) {
            (Some(flow), Some(capex)) => Some(flow - capex),
            _ => None,
        }
    }

    pub fn net_debt(&self) -> Option<f64> {
        Some(self.debt.unwrap_or(0.0) - self.cash.unwrap_or(0.0))
    }

    pub fn effective_tax_rate(&self) -> Option<f64> {
        let pretax = self.pretax_income?;
        let tax = self.tax_expense?;
        (pretax > 0.0).then(|| (tax / pretax).clamp(0.0, 0.45))
    }
}

struct FactPoint {
    end: NaiveDate,
    filed: NaiveDate,
    value: f64,
}

pub(crate) fn parse(
    symbol: &str,
    value: &Value,
    as_of: DateTime<Utc>,
) -> Result<AnnualFundamentals> {
    let cik = value
        .get("cik")
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.trim().parse().ok()))
        })
        .ok_or_else(|| Error::Data("companyfacts has no CIK".to_string()))?;
    let entity_name = value
        .get("entityName")
        .and_then(Value::as_str)
        .unwrap_or(symbol)
        .to_string();
    let facts = value
        .get("facts")
        .ok_or_else(|| Error::Data("companyfacts has no facts".to_string()))?;
    let as_of_date = as_of.date_naive();

    let revenue = annual_series(
        facts,
        "us-gaap",
        &[
            "RevenueFromContractWithCustomerExcludingAssessedTax",
            "RevenueFromContractWithCustomerIncludingAssessedTax",
            "Revenues",
            "SalesRevenueNet",
        ],
        "USD",
        as_of_date,
        true,
    );
    let gross_profit = annual_series(facts, "us-gaap", &["GrossProfit"], "USD", as_of_date, true);
    let operating_income = annual_series(
        facts,
        "us-gaap",
        &["OperatingIncomeLoss"],
        "USD",
        as_of_date,
        true,
    );
    let pretax_income = annual_series(
        facts,
        "us-gaap",
        &[
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesExtraordinaryItemsNoncontrollingInterest",
            "IncomeLossFromContinuingOperationsBeforeIncomeTaxesMinorityInterestAndIncomeLossFromEquityMethodInvestments",
        ],
        "USD",
        as_of_date,
        true,
    );
    let tax_expense = annual_series(
        facts,
        "us-gaap",
        &["IncomeTaxExpenseBenefit"],
        "USD",
        as_of_date,
        true,
    );
    let net_income = annual_series(
        facts,
        "us-gaap",
        &["NetIncomeLoss", "ProfitLoss"],
        "USD",
        as_of_date,
        true,
    );
    let depreciation_amortization = annual_series(
        facts,
        "us-gaap",
        &[
            "DepreciationDepletionAndAmortization",
            "DepreciationAmortizationAndAccretionNet",
            "DepreciationAndAmortization",
        ],
        "USD",
        as_of_date,
        true,
    );
    let capex = annual_series(
        facts,
        "us-gaap",
        &[
            "PaymentsToAcquirePropertyPlantAndEquipment",
            "PaymentsToAcquireProductiveAssets",
            "PaymentsForCapitalImprovements",
        ],
        "USD",
        as_of_date,
        true,
    );
    let operating_cash_flow = annual_series(
        facts,
        "us-gaap",
        &[
            "NetCashProvidedByUsedInOperatingActivities",
            "NetCashProvidedByUsedInOperatingActivitiesContinuingOperations",
        ],
        "USD",
        as_of_date,
        true,
    );
    let equity = annual_series(
        facts,
        "us-gaap",
        &[
            "StockholdersEquity",
            "StockholdersEquityIncludingPortionAttributableToNoncontrollingInterest",
        ],
        "USD",
        as_of_date,
        false,
    );
    let assets = annual_series(facts, "us-gaap", &["Assets"], "USD", as_of_date, false);
    let cash = annual_series(
        facts,
        "us-gaap",
        &[
            "CashAndCashEquivalentsAtCarryingValue",
            "CashCashEquivalentsRestrictedCashAndRestrictedCashEquivalents",
        ],
        "USD",
        as_of_date,
        false,
    );
    let long_term = annual_series(
        facts,
        "us-gaap",
        &["LongTermDebtNoncurrent"],
        "USD",
        as_of_date,
        false,
    );
    let long_total = annual_series(
        facts,
        "us-gaap",
        &["LongTermDebt"],
        "USD",
        as_of_date,
        false,
    );
    let current_debt = annual_series(
        facts,
        "us-gaap",
        &["DebtCurrent", "LongTermDebtCurrent", "ShortTermBorrowings"],
        "USD",
        as_of_date,
        false,
    );
    let debt = merge_debt(&long_term, &long_total, &current_debt);
    let mut shares = annual_series(
        facts,
        "dei",
        &["EntityCommonStockSharesOutstanding"],
        "shares",
        as_of_date,
        false,
    );
    for (year, point) in annual_series(
        facts,
        "us-gaap",
        &[
            "CommonStockSharesOutstanding",
            "WeightedAverageNumberOfDilutedSharesOutstanding",
        ],
        "shares",
        as_of_date,
        false,
    ) {
        shares.entry(year).or_insert(point);
    }
    let dividends = annual_series(
        facts,
        "us-gaap",
        &["PaymentsOfDividendsCommonStock", "PaymentsOfDividends"],
        "USD",
        as_of_date,
        true,
    );

    let mut years = BTreeMap::new();
    for year in revenue
        .keys()
        .chain(net_income.keys())
        .chain(equity.keys())
        .chain(operating_income.keys())
    {
        years.insert(*year, ());
    }
    let mut years = years
        .into_keys()
        .map(|year| AnnualYear {
            fiscal_year: year,
            period_end: latest_date(&revenue, &net_income, &equity, &operating_income, year),
            filed: latest_filed(&revenue, &net_income, &equity, &operating_income, year),
            revenue: value_at(&revenue, year),
            gross_profit: value_at(&gross_profit, year),
            operating_income: value_at(&operating_income, year),
            pretax_income: value_at(&pretax_income, year),
            tax_expense: value_at(&tax_expense, year),
            net_income: value_at(&net_income, year),
            depreciation_amortization: value_at(&depreciation_amortization, year),
            capex: value_at(&capex, year),
            operating_cash_flow: value_at(&operating_cash_flow, year),
            equity: value_at(&equity, year),
            assets: value_at(&assets, year),
            cash: value_at(&cash, year),
            debt: value_at(&debt, year),
            shares: value_at(&shares, year),
            dividends: value_at(&dividends, year).map(f64::abs),
        })
        .collect::<Vec<_>>();
    years.sort_by_key(|year| year.fiscal_year);
    let years = years.into_iter().rev().take(10).rev().collect::<Vec<_>>();
    if years.is_empty() {
        return Err(Error::Data(format!(
            "no annual 10-K fundamentals were found for {symbol}"
        )));
    }
    let mut warnings = Vec::new();
    if years.len() < 3 {
        warnings.push(format!(
            "SEC returned only {} annual period(s); valuation confidence is limited",
            years.len()
        ));
    }
    Ok(AnnualFundamentals {
        symbol: symbol.to_ascii_uppercase(),
        cik,
        entity_name,
        years,
        quarters: quarterly_eps(facts, as_of_date),
        warnings,
    })
}

/// Quarterly EPS rows from 10-Q and 10-K filings. Only durations close to a
/// quarter are accepted, and only filings available as of the run date.
fn quarterly_eps(facts: &Value, as_of: NaiveDate) -> Vec<QuarterlyEps> {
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
    for (end, value) in quarterly_revenue(facts, as_of) {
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
fn quarterly_revenue(facts: &Value, as_of: NaiveDate) -> BTreeMap<NaiveDate, f64> {
    let mut output = BTreeMap::new();
    for tag in [
        "RevenueFromContractWithCustomerExcludingAssessedTax",
        "RevenueFromContractWithCustomerIncludingAssessedTax",
        "Revenues",
        "SalesRevenueNet",
    ] {
        let Some(rows) = facts
            .get("us-gaap")
            .and_then(|value| value.get(tag))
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

struct EpsRow {
    fiscal_year: Option<i32>,
    fiscal_quarter: Option<i32>,
    filed: NaiveDate,
    form: String,
    accession: Option<String>,
    value: f64,
}

fn quarterly_eps_series(facts: &Value, tag: &str, as_of: NaiveDate) -> BTreeMap<NaiveDate, EpsRow> {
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

fn quarter_number(period: &str) -> Option<i32> {
    match period {
        "Q1" => Some(1),
        "Q2" => Some(2),
        "Q3" => Some(3),
        "Q4" => Some(4),
        _ => None,
    }
}

fn merge_debt(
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

fn clone_point(point: &FactPoint) -> FactPoint {
    FactPoint {
        end: point.end,
        filed: point.filed,
        value: point.value,
    }
}

fn value_at(series: &BTreeMap<i32, FactPoint>, year: i32) -> Option<f64> {
    series.get(&year).map(|point| point.value)
}

fn latest_date(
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

fn latest_filed(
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

fn annual_series(
    facts: &Value,
    taxonomy: &str,
    tags: &[&str],
    unit: &str,
    as_of: NaiveDate,
    flow: bool,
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
            if !form.starts_with("10-K") {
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

#[cfg(test)]
mod tests;
