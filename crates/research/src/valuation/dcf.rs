//! Ten-year FCFF DCF with a Gordon terminal value and a reinvestment-aware
//! terminal cash flow.

use super::{ForecastInputs, FORECAST_YEARS};

pub(super) fn value(inputs: &ForecastInputs) -> Result<f64, &'static str> {
    if inputs.revenue <= 0.0 {
        return Err("trailing revenue is not positive");
    }
    if inputs.shares <= 0.0 {
        return Err("no usable share count");
    }
    if inputs.wacc <= inputs.terminal_growth + 0.01 {
        return Err("the discount rate leaves no room for terminal growth");
    }
    let mut revenue = inputs.revenue;
    let mut present_value = 0.0;
    let mut final_revenue = 0.0;
    for year in 1..=FORECAST_YEARS {
        let progress = year as f64 / FORECAST_YEARS as f64;
        let growth = inputs.growth + (inputs.terminal_growth - inputs.growth) * progress;
        let previous = revenue;
        revenue *= 1.0 + growth;
        if !revenue.is_finite() || revenue <= 0.0 {
            return Err("the revenue forecast produced no usable value");
        }
        let ebit = revenue * inputs.margin;
        let nopat = ebit * (1.0 - inputs.tax);
        let da = revenue * inputs.da_pct;
        let capex = revenue * inputs.capex_pct;
        let working_capital = (revenue - previous) * inputs.nwc_pct;
        let fcff = nopat + da - capex - working_capital;
        if !fcff.is_finite() {
            return Err("the cash-flow forecast produced no usable value");
        }
        present_value += fcff / (1.0 + inputs.wacc).powi(year as i32);
        final_revenue = revenue;
    }
    if final_revenue <= 0.0 {
        return Err("the revenue forecast produced no usable value");
    }
    let terminal_nopat = final_revenue * inputs.margin * (1.0 - inputs.tax);
    if terminal_nopat <= 0.0 {
        return Err("trailing operating margin leaves no positive terminal earnings");
    }
    let reinvestment = terminal_reinvestment(inputs, terminal_nopat);
    let terminal_fcff = terminal_nopat * (1.0 - reinvestment);
    if terminal_fcff <= 0.0 {
        return Err("terminal reinvestment leaves no positive free cash flow");
    }
    let terminal =
        terminal_fcff * (1.0 + inputs.terminal_growth) / (inputs.wacc - inputs.terminal_growth);
    let terminal_present = terminal / (1.0 + inputs.wacc).powi(FORECAST_YEARS as i32);
    let enterprise = present_value + terminal_present;
    let equity = enterprise - inputs.net_debt;
    let value = equity / inputs.shares;
    if !value.is_finite() || value <= 0.0 {
        return Err("net debt exceeds the enterprise value");
    }
    Ok(value)
}

/// Terminal reinvestment follows growth ÷ ROIC instead of holding the latest
/// capex ratio forever. Heavy-capex growers therefore do not stay penalized
/// after growth fades, and asset-light names cannot reinvest nothing.
fn terminal_reinvestment(inputs: &ForecastInputs, terminal_nopat: f64) -> f64 {
    let invested = inputs.latest.equity.unwrap_or(0.0) + inputs.latest.debt.unwrap_or(0.0)
        - inputs.latest.cash.unwrap_or(0.0);
    let roic = if invested > 0.0 {
        (terminal_nopat / invested).clamp(0.08, 0.40)
    } else {
        0.15
    };
    (inputs.terminal_growth / roic).clamp(0.0, 0.60)
}
