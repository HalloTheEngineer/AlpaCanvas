//! What the filings state, applied to one row.
//!
//! The newest balance sheet wins over a provider metric, and the trailing
//! multiples are computed over four reported quarters whenever they exist. A
//! fiscal year is used only with its own label, so it is never read as a
//! trailing figure.

use super::{Coverage, SymbolSummary};
use crate::summary::Basis;
use chrono::{DateTime, Utc};

/// What the filings state, read once per symbol.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Filings {
    cash: Option<(f64, chrono::NaiveDate)>,
    debt: Option<(f64, chrono::NaiveDate)>,
    /// Revenue over four consecutive quarters, when four were reported.
    revenue_ttm: Option<(f64, chrono::NaiveDate)>,
    /// The last fiscal year's revenue, with its period.
    revenue_fy: Option<(f64, chrono::NaiveDate)>,
    /// Diluted EPS over four consecutive quarters.
    eps_ttm: Option<(f64, chrono::NaiveDate)>,
}

/// The newest balance sheet and trailing totals, from one company-facts read.
pub(super) async fn read_filings(
    sec: &alpa_sec::SecClient,
    symbol: &str,
    now: DateTime<Utc>,
) -> Option<Filings> {
    let fundamentals = sec.annual_fundamentals(symbol, now).await.ok()?;
    let balance = fundamentals.balance;
    let ttm = fundamentals.ttm;
    let latest = fundamentals.latest();
    Some(Filings {
        cash: balance.and_then(|balance| balance.cash.map(|value| (value, balance.period_end))),
        debt: balance.and_then(|balance| balance.debt.map(|value| (value, balance.period_end))),
        revenue_ttm: ttm.and_then(|ttm| ttm.revenue.map(|value| (value, ttm.period_end))),
        revenue_fy: latest.and_then(|year| {
            let period = year.period_end.or(year.filed)?;
            year.revenue.map(|value| (value, period))
        }),
        eps_ttm: ttm.and_then(|ttm| ttm.eps.map(|value| (value, ttm.period_end))),
    })
}

/// Fill the balance-sheet fields and both trailing multiples from one read.
pub(super) fn apply_filings(
    row: &mut SymbolSummary,
    filings: Option<Filings>,
    coverage: &mut Coverage,
) {
    let Some(filings) = filings else {
        // Only a symbol that needed a filing and did not get one is an error; an
        // ETF has none to read and its provider metrics stand.
        if row.cash.is_none() || row.debt.is_none() {
            coverage.sec_errors += 1;
        }
        return;
    };
    // A filing is authoritative for a balance-sheet figure; the provider metric
    // is only a fallback. One provider value for a heavy issuer came back three
    // orders of magnitude below the 10-Q, which is why the filing wins.
    if let Some((value, period)) = filings.cash {
        row.cash = Some(value);
        row.cash_date = Some(period);
    }
    if let Some((value, period)) = filings.debt {
        row.debt = Some(value);
        row.debt_date = Some(period);
    }
    if let Some(enterprise_value) = row.enterprise_value {
        // Trailing when four quarters exist; the fiscal year is used only with
        // its own label and period, never called a TTM figure.
        if let Some((revenue, period)) = filings.revenue_ttm.filter(|(value, _)| *value > 0.0) {
            row.ev_sales_ttm = Some(enterprise_value / revenue);
            row.ev_sales_basis = Some(Basis::Ttm);
            row.ev_sales_period = Some(period);
        } else if let Some((revenue, period)) = filings.revenue_fy.filter(|(value, _)| *value > 0.0)
        {
            row.ev_sales_ttm = Some(enterprise_value / revenue);
            row.ev_sales_basis = Some(Basis::Fy);
            row.ev_sales_period = Some(period);
        }
    }
    // Price over trailing EPS, when the filings give four quarters; the
    // provider's undated multiple stays as the fallback.
    if let (Some(price), Some((eps, period))) = (row.price, filings.eps_ttm) {
        if eps > 0.0 {
            row.pe_ttm = Some(price / eps);
            row.pe_ttm_basis = Some(Basis::Ttm);
            row.pe_ttm_period = Some(period);
        }
    }
}
