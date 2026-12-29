//! What the filings state, applied to one row.
//!
//! The newest balance sheet wins over a provider metric, and the trailing
//! multiples are computed over four reported quarters whenever they exist. A
//! fiscal year is used only with its own label, so it is never read as a
//! trailing figure.

use super::{Coverage, SymbolSummary};
use crate::summary::Basis;
use chrono::{DateTime, NaiveDate, Utc};

/// A fiscal year older than this is no longer a fair base for a multiple on a
/// growing company; the field is left unstated instead.
const FY_MAX_AGE_DAYS: i64 = 270;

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
    /// Trailing net income, for a multiple that needs no share count.
    net_income_ttm: Option<f64>,
    /// Trailing operating income, the figure profitability follows.
    operating_income_ttm: Option<f64>,
    /// The end of the trailing period.
    ttm_period: Option<chrono::NaiveDate>,
}

/// The newest balance sheet and trailing totals, from one company-facts read.
/// A source of annual and interim filings for one symbol.
///
/// The collector talks to this rather than to `SecClient`, so a test can
/// supply a source that answers without a network and the SEC client stays a
/// detail of the composition root.
#[async_trait::async_trait]
pub(crate) trait FilingsSource: Send + Sync {
    async fn annual(
        &self,
        symbol: &str,
        as_of: DateTime<Utc>,
    ) -> Option<alpa_sec::AnnualFundamentals>;
}

#[async_trait::async_trait]
impl FilingsSource for alpa_sec::SecClient {
    async fn annual(
        &self,
        symbol: &str,
        as_of: DateTime<Utc>,
    ) -> Option<alpa_sec::AnnualFundamentals> {
        self.annual_fundamentals(symbol, as_of).await.ok()
    }
}

pub(super) async fn read_filings(
    sec: &dyn FilingsSource,
    symbol: &str,
    now: DateTime<Utc>,
) -> Option<Filings> {
    let fundamentals = sec.annual(symbol, now).await?;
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
        net_income_ttm: ttm.and_then(|ttm| ttm.net_income),
        operating_income_ttm: ttm.and_then(|ttm| ttm.operating_income),
        ttm_period: ttm.map(|ttm| ttm.period_end),
    })
}

/// Fill the balance-sheet fields and both trailing multiples from one read.
pub(super) fn apply_filings(
    row: &mut SymbolSummary,
    filings: Option<Filings>,
    coverage: &mut Coverage,
    today: NaiveDate,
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
    // Enterprise value from the dated parts, when both came from the filing:
    // market cap plus debt minus cash. A figure at or below zero means the
    // parts disagree, so the provider's value is left in place.
    if filings.cash.is_some() && filings.debt.is_some() {
        if let (Some(market_cap), Some(cash), Some(debt)) = (row.market_cap, row.cash, row.debt) {
            let computed = market_cap + debt - cash;
            if computed > 0.0 {
                row.enterprise_value = Some(computed);
            }
        }
    }
    if let Some(enterprise_value) = row.enterprise_value {
        // Trailing when four quarters exist; the fiscal year is used only with
        // its own label and period, never called a TTM figure, and only while
        // it still describes the company.
        if let Some((revenue, period)) = filings.revenue_ttm.filter(|(value, _)| *value > 0.0) {
            row.ev_sales_ttm = Some(enterprise_value / revenue);
            row.ev_sales_basis = Some(Basis::Ttm);
            row.ev_sales_period = Some(period);
        } else if let Some((revenue, period)) = filings
            .revenue_fy
            .filter(|(value, _)| *value > 0.0)
            .filter(|(_, period)| (today - *period).num_days() <= FY_MAX_AGE_DAYS)
        {
            row.ev_sales_ttm = Some(enterprise_value / revenue);
            row.ev_sales_basis = Some(Basis::Fy);
            row.ev_sales_period = Some(period);
        }
    }
    // Price over trailing EPS, when the filings give four quarters; a market
    // cap over trailing net income needs no share count and covers a filer
    // whose quarters arrive only as a 6-K. The provider's undated multiple
    // stays as the last fallback.
    if let (Some(price), Some((eps, period))) = (row.price, filings.eps_ttm) {
        if eps > 0.0 {
            row.pe_ttm = Some(price / eps);
            row.pe_ttm_basis = Some(Basis::Ttm);
            row.pe_ttm_period = Some(period);
        }
    }
    if row.pe_ttm_basis != Some(Basis::Ttm) {
        if let (Some(market_cap), Some(net), Some(period)) =
            (row.market_cap, filings.net_income_ttm, filings.ttm_period)
        {
            if net > 0.0 && market_cap > 0.0 {
                row.pe_ttm = Some(market_cap / net);
                row.pe_ttm_basis = Some(Basis::Ttm);
                row.pe_ttm_period = Some(period);
            }
        }
    }
    // Profitability follows operating income: net income can be swung by a
    // one-off gain that says nothing about the business.
    if let Some(operating) = filings.operating_income_ttm {
        row.profitable = Some(operating > 0.0);
    } else if let Some(net) = filings.net_income_ttm {
        row.profitable = Some(net > 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> SymbolSummary {
        SymbolSummary {
            symbol: "TEST".to_string(),
            price: Some(100.0),
            market_cap: Some(1_000.0),
            enterprise_value: Some(999.0),
            ..SymbolSummary::default()
        }
    }

    fn filings(cash: f64, debt: f64, revenue: f64, period: NaiveDate) -> Filings {
        Filings {
            cash: Some((cash, period)),
            debt: Some((debt, period)),
            revenue_ttm: Some((revenue, period)),
            revenue_fy: None,
            eps_ttm: None,
            net_income_ttm: None,
            operating_income_ttm: None,
            ttm_period: None,
        }
    }

    #[test]
    fn enterprise_value_comes_from_the_dated_parts() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let period = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut symbol = row();
        let mut coverage = Coverage::default();
        apply_filings(
            &mut symbol,
            Some(filings(100.0, 400.0, 50.0, period)),
            &mut coverage,
            today,
        );
        // 1,000 + 400 - 100, not the provider's 999.
        assert_eq!(symbol.enterprise_value, Some(1_300.0));
        assert_eq!(symbol.ev_sales_ttm, Some(26.0));
        assert_eq!(symbol.ev_sales_basis, Some(Basis::Ttm));
    }

    #[test]
    fn a_negative_enterprise_value_leaves_the_provider_figure() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let period = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut symbol = row();
        symbol.market_cap = Some(10.0);
        let mut coverage = Coverage::default();
        apply_filings(
            &mut symbol,
            Some(filings(5_000.0, 0.0, 50.0, period)),
            &mut coverage,
            today,
        );
        assert_eq!(symbol.enterprise_value, Some(999.0));
    }

    #[test]
    fn a_fiscal_year_past_its_window_is_not_used_for_a_multiple() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let stale = NaiveDate::from_ymd_opt(2025, 12, 31).unwrap();
        let mut symbol = row();
        let mut coverage = Coverage::default();
        let mut source = filings(100.0, 400.0, 50.0, stale);
        source.revenue_ttm = None;
        source.revenue_fy = Some((529.8, stale));
        apply_filings(&mut symbol, Some(source), &mut coverage, today);
        assert_eq!(symbol.ev_sales_ttm, None);
        assert_eq!(symbol.ev_sales_period, None);
    }

    #[test]
    fn a_fiscal_year_still_describing_the_company_is_labelled_fy() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
        let period = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut symbol = row();
        let mut coverage = Coverage::default();
        let mut source = filings(100.0, 400.0, 50.0, period);
        source.revenue_ttm = None;
        source.revenue_fy = Some((500.0, period));
        apply_filings(&mut symbol, Some(source), &mut coverage, today);
        assert_eq!(symbol.ev_sales_basis, Some(Basis::Fy));
        assert_eq!(symbol.ev_sales_period, Some(period));
        assert_eq!(symbol.ev_sales_ttm, Some(1_300.0 / 500.0));
    }
}
