//! Parse SEC companyfacts into annual fundamentals.
//!
//! The parser is deliberately conservative: it only accepts annual 10-K
//! facts filed on or before the requested date, prefers the listed tag order,
//! and leaves missing values as `None` rather than filling them from another
//! period.

use crate::error::{Error, Result};
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// The newest balance sheet the filings state, whichever form carried it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Balance {
    #[serde(default)]
    pub cash: Option<f64>,
    #[serde(default)]
    pub debt: Option<f64>,
    /// The period the figures describe, not the day they were filed.
    pub period_end: NaiveDate,
}

/// The last four reported quarters, summed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ttm {
    #[serde(default)]
    pub revenue: Option<f64>,
    #[serde(default)]
    pub eps: Option<f64>,
    #[serde(default)]
    pub net_income: Option<f64>,
    #[serde(default)]
    pub operating_income: Option<f64>,
    /// The end of the newest quarter in the sum.
    pub period_end: NaiveDate,
}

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
    /// The newest balance sheet, including quarters, when the facts state one.
    #[serde(default)]
    pub balance: Option<Balance>,
    /// Four-quarter totals, when four consecutive quarters were reported.
    #[serde(default)]
    pub ttm: Option<Ttm>,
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

    let mut revenue = annual_series(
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
    // A 20-F filer states nothing in us-gaap; these fill the years and let the
    // balance sheet stand on its own instead of failing the whole read.
    for (year, point) in annual_series_forms(
        facts,
        "ifrs-full",
        &["Revenue", "RevenueFromContractsWithCustomers"],
        "USD",
        as_of_date,
        true,
        &["20-F", "40-F"],
    ) {
        revenue.entry(year).or_insert(point);
    }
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
    let mut net_income = annual_series(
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
    let mut equity = annual_series(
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
    for (year, point) in annual_series_forms(
        facts,
        "ifrs-full",
        &["ProfitLoss", "ProfitLossAttributableToOwnersOfParent"],
        "USD",
        as_of_date,
        true,
        &["20-F", "40-F"],
    ) {
        net_income.entry(year).or_insert(point);
    }
    for (year, point) in annual_series_forms(
        facts,
        "ifrs-full",
        &["Equity", "EquityAttributableToOwnersOfParent"],
        "USD",
        as_of_date,
        false,
        &["20-F", "40-F"],
    ) {
        equity.entry(year).or_insert(point);
    }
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
    let balance = balance_sheet(facts, as_of_date);
    let ttm = trailing_twelve_months(facts, as_of_date);
    if years.is_empty() && balance.is_none() && ttm.is_none() {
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
        balance,
        ttm,
        warnings,
    })
}

/// Quarterly EPS rows from 10-Q and 10-K filings. Only durations close to a
/// quarter are accepted, and only filings available as of the run date.
mod series;
use series::*;

#[cfg(test)]
mod tests;
