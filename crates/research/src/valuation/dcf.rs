//! Ten-year FCFF DCF with a Gordon terminal value and a reinvestment-aware
//! terminal cash flow.

use super::{ForecastInputs, ValuationScenario, ValuationSensitivity, FORECAST_YEARS};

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
    let net_debt = inputs.net_debt.ok_or("cash or debt was not reported")?;
    if !inputs
        .latest
        .operating_income
        .is_some_and(|income| income > 0.0)
    {
        return Err(
            "latest operating profit is absent or negative; a recovery forecast is required",
        );
    }
    let margin = inputs
        .margin
        .filter(|value| *value > 0.0)
        .ok_or("historical operating margin is absent or negative")?;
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
        let ebit = revenue * margin;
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
    let terminal_nopat = final_revenue * margin * (1.0 - inputs.tax);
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
    let equity = enterprise - net_debt;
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

/// Re-run the same cash-flow model with explicit operating and discount-rate shocks.
pub(super) fn scenarios(inputs: &ForecastInputs) -> Vec<ValuationScenario> {
    if value(inputs).is_err() {
        return Vec::new();
    }
    [
        ("Bear", -0.02, 0.80, 0.01),
        ("Base", 0.0, 1.0, 0.0),
        ("Bull", 0.02, 1.20, -0.01),
    ]
    .into_iter()
    .filter_map(|(name, growth_change, margin_factor, wacc_change)| {
        let mut scenario = inputs.clone();
        scenario.growth += growth_change;
        let margin = scenario.margin? * margin_factor;
        scenario.margin = Some(margin);
        scenario.wacc = (scenario.wacc + wacc_change).max(scenario.terminal_growth + 0.02);
        let value = value(&scenario).ok()?;
        Some(ValuationScenario {
            name: name.to_string(),
            value,
            return_pct: value / inputs.current_price - 1.0,
            probability: None,
            assumptions: Some(format!(
                "revenue growth {:.1}%, operating margin {:.1}%, WACC {:.1}%",
                scenario.growth * 100.0,
                margin * 100.0,
                scenario.wacc * 100.0
            )),
        })
    })
    .collect()
}

/// Compare one adverse change at a time using the same DCF base as the scenarios.
pub(super) fn largest_sensitivity(inputs: &ForecastInputs) -> Option<ValuationSensitivity> {
    let base = value(inputs).ok()?;
    let mut lower_growth = inputs.clone();
    lower_growth.growth -= 0.02;
    let mut lower_margin = inputs.clone();
    lower_margin.margin = lower_margin.margin.map(|margin| margin * 0.80);
    let mut higher_wacc = inputs.clone();
    higher_wacc.wacc += 0.01;
    [
        ("revenue growth 2 percentage points lower", lower_growth),
        ("operating margin 20% lower", lower_margin),
        ("WACC 1 percentage point higher", higher_wacc),
    ]
    .into_iter()
    .filter_map(|(assumption, inputs)| {
        Some(ValuationSensitivity {
            assumption: assumption.to_string(),
            value_change: value(&inputs).ok()? / base - 1.0,
        })
    })
    .max_by(|left, right| left.value_change.abs().total_cmp(&right.value_change.abs()))
}
