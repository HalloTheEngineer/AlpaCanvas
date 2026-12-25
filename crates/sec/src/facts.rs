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
    #[serde(default)]
    pub warnings: Vec<String>,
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
        warnings,
    })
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
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn facts() -> Value {
        serde_json::json!({
            "cik": 1,
            "entityName": "Fixture Inc.",
            "facts": {
                "us-gaap": {
                    "Revenues": {"units": {"USD": [
                        {"start":"2022-01-01","end":"2022-12-31","val":100.0,"form":"10-K","filed":"2023-02-01"},
                        {"start":"2023-01-01","end":"2023-12-31","val":120.0,"form":"10-K","filed":"2024-02-01"},
                        {"start":"2024-01-01","end":"2024-12-31","val":150.0,"form":"10-K","filed":"2025-02-01"}
                    ]}},
                    "NetIncomeLoss": {"units": {"USD": [
                        {"start":"2022-01-01","end":"2022-12-31","val":10.0,"form":"10-K","filed":"2023-02-01"},
                        {"start":"2023-01-01","end":"2023-12-31","val":12.0,"form":"10-K","filed":"2024-02-01"},
                        {"start":"2024-01-01","end":"2024-12-31","val":15.0,"form":"10-K","filed":"2025-02-01"}
                    ]}},
                    "StockholdersEquity": {"units": {"USD": [
                        {"end":"2022-12-31","val":50.0,"form":"10-K","filed":"2023-02-01"},
                        {"end":"2023-12-31","val":60.0,"form":"10-K","filed":"2024-02-01"},
                        {"end":"2024-12-31","val":70.0,"form":"10-K","filed":"2025-02-01"}
                    ]}},
                    "OperatingIncomeLoss": {"units": {"USD": [
                        {"start":"2024-01-01","end":"2024-12-31","val":25.0,"form":"10-K","filed":"2025-02-01"}
                    ]}},
                    "CashAndCashEquivalentsAtCarryingValue": {"units": {"USD": [
                        {"end":"2024-12-31","val":40.0,"form":"10-K","filed":"2025-02-01"}
                    ]}},
                    "LongTermDebtNoncurrent": {"units": {"USD": [
                        {"end":"2024-12-31","val":20.0,"form":"10-K","filed":"2025-02-01"}
                    ]}},
                    "DebtCurrent": {"units": {"USD": [
                        {"end":"2024-12-31","val":5.0,"form":"10-K","filed":"2025-02-01"}
                    ]}}
                },
                "dei": {
                    "EntityCommonStockSharesOutstanding": {"units": {"shares": [
                        {"end":"2024-12-31","val":10.0,"form":"10-K","filed":"2025-02-01"}
                    ]}}
                }
            }
        })
    }

    #[test]
    fn parses_annual_10k_values_and_point_in_time() {
        let as_of = Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap();
        let parsed = parse("FIX", &facts(), as_of).unwrap();
        assert_eq!(parsed.years.len(), 2);
        assert_eq!(parsed.latest().unwrap().revenue, Some(120.0));
        assert_eq!(parsed.latest().unwrap().net_income, Some(12.0));
        assert!(parsed
            .warnings
            .iter()
            .any(|warning| warning.contains("only 2")));
    }

    #[test]
    fn combines_debt_and_prefers_dei_shares() {
        let as_of = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let parsed = parse("FIX", &facts(), as_of).unwrap();
        let latest = parsed.latest().unwrap();
        assert_eq!(latest.revenue, Some(150.0));
        assert_eq!(latest.net_income, Some(15.0));
        assert_eq!(latest.equity, Some(70.0));
        assert_eq!(latest.debt, Some(25.0));
        assert_eq!(latest.shares, Some(10.0));
        assert_eq!(latest.net_debt(), Some(-15.0));
    }

    #[test]
    fn accepts_a_string_cik_and_falls_back_to_the_symbol() {
        let mut value = facts();
        value["cik"] = serde_json::json!("2115436");
        value.as_object_mut().unwrap().remove("entityName");
        let parsed = parse(
            "XOM",
            &value,
            Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
        )
        .unwrap();
        assert_eq!(parsed.cik, 2_115_436);
        assert_eq!(parsed.entity_name, "XOM");
    }
}
