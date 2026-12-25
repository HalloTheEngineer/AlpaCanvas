//! Residual income with ROE fading toward the cost of equity.

use super::{ForecastInputs, FORECAST_YEARS};

/// True when book equity is too small to anchor a residual income value.
pub(super) fn skipped_for_thin_book(inputs: &ForecastInputs) -> bool {
    let Some(book) = inputs.latest.equity.filter(|value| *value > 0.0) else {
        return false;
    };
    let market_cap = inputs.current_price * inputs.shares;
    market_cap > 0.0 && book / market_cap < 0.20
}

pub(super) fn value(inputs: &ForecastInputs) -> Option<f64> {
    let book = inputs.latest.equity.filter(|value| *value > 0.0)?;
    let net_income = inputs.latest.net_income?;
    let shares = inputs.shares;
    let cost = inputs.cost_of_equity;
    if shares <= 0.0 || cost <= inputs.terminal_growth + 0.01 {
        return None;
    }
    if skipped_for_thin_book(inputs) {
        // Buybacks shrink book equity until a clean-surplus residual income
        // model stops being an anchor for value.
        return None;
    }
    let roe = net_income / book;
    if !roe.is_finite() || roe <= 0.0 {
        return None;
    }
    let initial_book = book;
    let payout = inputs
        .latest
        .dividends
        .and_then(|dividends| (net_income > 0.0).then(|| dividends / net_income))
        .unwrap_or(0.0)
        .clamp(0.0, 0.80);
    let mut book = book;
    let mut present_value = 0.0;
    let mut final_residual = 0.0;
    for year in 1..=FORECAST_YEARS {
        let remaining = 1.0 - year as f64 / FORECAST_YEARS as f64;
        let roe_t = cost + (roe - cost) * remaining;
        let earnings = roe_t * book;
        let dividends = earnings * payout;
        let residual = earnings - cost * book;
        if !residual.is_finite() {
            return None;
        }
        present_value += residual / (1.0 + cost).powi(year as i32);
        book += earnings - dividends;
        final_residual = residual;
    }
    let terminal = if final_residual > 0.0 {
        final_residual * (1.0 + inputs.terminal_growth) / (cost - inputs.terminal_growth)
    } else {
        0.0
    };
    let terminal_present = terminal / (1.0 + cost).powi(FORECAST_YEARS as i32);
    let equity = initial_book + present_value + terminal_present;
    let value = equity / shares;
    (value.is_finite() && value > 0.0).then_some(value)
}
