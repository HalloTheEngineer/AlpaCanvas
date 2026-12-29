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

pub(super) fn value(inputs: &ForecastInputs) -> Result<f64, &'static str> {
    let Some(book) = inputs.latest.equity.filter(|value| *value > 0.0) else {
        return Err("trailing equity book is unavailable");
    };
    let shares = inputs.shares;
    if shares <= 0.0 {
        return Err("no usable share count");
    }
    if skipped_for_thin_book(inputs) {
        return Err(
            "equity book is under 20% of market value, which usually means buybacks or an asset-light model",
        );
    }
    let cost = inputs.cost_of_equity;
    if cost <= inputs.terminal_growth + 0.01 {
        return Err("the cost of equity leaves no room for terminal growth");
    }
    let Some(net_income) = inputs.latest.net_income else {
        return Err("trailing net income is unavailable");
    };
    let roe = net_income / book;
    if !roe.is_finite() || roe <= 0.0 {
        return Err("trailing net income is negative");
    }
    let initial_book = book;
    let payout = inputs
        .latest
        .dividends
        .and_then(|dividends| (net_income > 0.0).then_some(dividends / net_income))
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
            return Err("the residual-income forecast produced no usable value");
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
    if !value.is_finite() || value <= 0.0 {
        return Err("the residual-income value is not positive");
    }
    Ok(value)
}
