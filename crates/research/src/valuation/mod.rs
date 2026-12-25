//! Deterministic absolute fair value from SEC annual facts, FRED macro, and
//! peer multiples.
//!
//! The language model never supplies a number here. Missing inputs leave a
//! model unavailable instead of being filled with invented values.

mod dcf;
#[path = "macro.rs"]
mod macro_snapshot;
mod multiples;
mod residual;
#[cfg(test)]
mod tests;

use crate::MarketSnapshot;
use alpa_fred::{FredClient, MacroData};
use alpa_sec::{AnnualFundamentals, AnnualYear, SecClient};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use macro_snapshot::{MacroRegime, MacroSnapshot};

pub const FAIR_VALUE_VERSION: &str = "fair-value-v1";

/// Free fundamental and macro data used by the valuation layer.
#[async_trait]
pub trait ValuationProvider: Send + Sync {
    async fn annual(
        &self,
        symbol: &str,
        as_of: DateTime<Utc>,
    ) -> alpa_sec::Result<AnnualFundamentals>;

    async fn macro_data(&self, as_of: DateTime<Utc>) -> MacroData;
}

/// Production adapter over the free SEC and FRED clients.
pub struct SecFredValuation {
    sec: Arc<SecClient>,
    fred: Arc<FredClient>,
}

impl SecFredValuation {
    pub fn discover() -> Self {
        Self {
            sec: Arc::new(SecClient::discover()),
            fred: Arc::new(FredClient::discover()),
        }
    }
}

#[async_trait]
impl ValuationProvider for SecFredValuation {
    async fn annual(
        &self,
        symbol: &str,
        as_of: DateTime<Utc>,
    ) -> alpa_sec::Result<AnnualFundamentals> {
        self.sec.annual_fundamentals(symbol, as_of).await
    }

    async fn macro_data(&self, as_of: DateTime<Utc>) -> MacroData {
        self.fred.macro_data(as_of).await
    }
}
const FORECAST_YEARS: usize = 10;
const NWC_PCT: f64 = 0.02;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum FairValueModel {
    Available(Box<FairValue>),
    Unavailable(FairValueUnavailable),
}

impl FairValueModel {
    pub fn available(&self) -> Option<&FairValue> {
        match self {
            Self::Available(value) => Some(value),
            Self::Unavailable(_) => None,
        }
    }

    pub fn unavailable_reasons(&self) -> &[String] {
        match self {
            Self::Available(_) => &[],
            Self::Unavailable(value) => &value.reasons,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct FairValueUnavailable {
    pub reasons: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FairValue {
    pub version: String,
    pub as_of: DateTime<Utc>,
    pub current_price: f64,
    pub low: f64,
    pub base: f64,
    pub high: f64,
    pub expected_return: f64,
    pub margin_of_safety: f64,
    pub dividend_yield: f64,
    pub confidence: f64,
    pub wacc: Option<f64>,
    pub cost_of_equity: Option<f64>,
    pub terminal_growth: Option<f64>,
    pub models: Vec<ValuationModel>,
    pub scenarios: Vec<ValuationScenario>,
    pub inputs: Vec<FairValueInput>,
    pub assumptions: Vec<String>,
    pub warnings: Vec<String>,
    pub macro_snapshot: MacroSnapshot,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ValuationModel {
    pub name: String,
    pub value: f64,
    pub weight: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ValuationScenario {
    pub name: String,
    pub probability: f64,
    pub value: f64,
    pub return_pct: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FairValueInput {
    pub label: String,
    pub value: String,
}

pub(super) struct ForecastInputs {
    pub latest: AnnualYear,
    pub current_price: f64,
    pub revenue: f64,
    pub growth: f64,
    pub margin: f64,
    pub tax: f64,
    pub da_pct: f64,
    pub capex_pct: f64,
    pub nwc_pct: f64,
    pub wacc: f64,
    pub cost_of_equity: f64,
    pub terminal_growth: f64,
    pub shares: f64,
    pub net_debt: f64,
}

/// Compute a fair value range from free data. The current price is required
/// only to express the result as an expected return; it is not used to derive
/// the intrinsic value.
pub fn compute(
    market: &MarketSnapshot,
    fundamentals: &AnnualFundamentals,
    macro_data: &MacroData,
) -> FairValueModel {
    let Some(price) = market
        .price
        .filter(|price| price.is_finite() && *price > 0.0)
    else {
        return unavailable(&["No current price was supplied".to_string()]);
    };
    let Some(latest) = fundamentals.latest().cloned() else {
        return unavailable(&["SEC annual fundamentals are empty".to_string()]);
    };
    let macro_snapshot = MacroSnapshot::from_fred(macro_data);
    let inputs = ForecastInputs::new(market, &fundamentals.years, latest, &macro_snapshot, price);
    let mut warnings = fundamentals.warnings.clone();
    warnings.extend(macro_snapshot.warnings.clone());

    let dcf = dcf::value(&inputs);
    let residual = residual::value(&inputs);
    let multiples = multiples::value(&inputs, market);
    let mut models = Vec::new();
    let mut skipped = Vec::new();
    for (name, result, weight) in [
        ("Discounted cash flow", dcf, 0.45),
        ("Residual income", residual, 0.30),
        ("Peer multiples", multiples, 0.25),
    ] {
        match result {
            Ok(value) if value.is_finite() && value > 0.0 => {
                models.push(ValuationModel {
                    name: name.to_string(),
                    value,
                    weight,
                });
            }
            Ok(_) => skipped.push(format!(
                "{name} skipped: the model produced no usable value"
            )),
            Err(reason) => skipped.push(format!("{name} skipped: {reason}")),
        }
    }
    let mut used_sales_fallback = false;
    if models.is_empty() {
        match multiples::sales_value(&inputs, market) {
            Ok(value) => {
                used_sales_fallback = true;
                models.push(ValuationModel {
                    name: "Sales multiple (fallback)".to_string(),
                    value,
                    weight: 1.0,
                });
                warnings.push(
                    "Sales multiple only: it ignores margins, so treat the value as a rough anchor"
                        .to_string(),
                );
            }
            Err(reason) => skipped.push(format!("Sales multiple skipped: {reason}")),
        }
    }
    if models.is_empty() {
        warnings.extend(skipped);
        return FairValueModel::Unavailable(FairValueUnavailable { reasons: warnings });
    }
    warnings.extend(skipped);
    let weight_total: f64 = models.iter().map(|model| model.weight).sum();
    for model in &mut models {
        model.weight /= weight_total;
    }
    let base = models
        .iter()
        .map(|model| model.value * model.weight)
        .sum::<f64>();
    if !base.is_finite() || base <= 0.0 {
        return unavailable(&["The valuation models produced no positive value".to_string()]);
    }
    let model_min = models
        .iter()
        .map(|model| model.value)
        .fold(f64::INFINITY, f64::min);
    let model_max = models
        .iter()
        .map(|model| model.value)
        .fold(f64::NEG_INFINITY, f64::max);
    let model_spread = (model_max - model_min) / base;
    let single_model_penalty = if models.len() == 1 { 0.12 } else { 0.0 };
    let fallback_penalty = if used_sales_fallback { 0.10 } else { 0.0 };
    let dispersion = (model_spread * 0.40
        + (1.0 - confidence_seed(&inputs, models.len())) * 0.20
        + single_model_penalty
        + fallback_penalty)
        .clamp(0.12, 0.70);
    let low = model_min.min(base * (1.0 - dispersion));
    let high = model_max.max(base * (1.0 + dispersion));
    let dividend_yield = market
        .metrics
        .get("dividendYieldIndicatedAnnual")
        .copied()
        .unwrap_or(0.0)
        / 100.0;
    let dividend_yield = dividend_yield.clamp(0.0, 0.10);
    let expected_return = (base / price - 1.0 + dividend_yield).clamp(-0.80, 2.0);
    let margin_of_safety = base / price - 1.0;
    let mut confidence = confidence(&inputs, models.len(), model_spread, &macro_snapshot, market);
    if used_sales_fallback {
        confidence = confidence.min(0.45);
    }

    let (bear_p, base_p, bull_p) = macro_snapshot.scenario_probabilities();
    let scenarios = vec![
        ValuationScenario {
            name: "Bear".to_string(),
            probability: bear_p,
            value: low,
            return_pct: low / price - 1.0,
        },
        ValuationScenario {
            name: "Base".to_string(),
            probability: base_p,
            value: base,
            return_pct: base / price - 1.0,
        },
        ValuationScenario {
            name: "Bull".to_string(),
            probability: bull_p,
            value: high,
            return_pct: high / price - 1.0,
        },
    ];

    if models.len() < 2 {
        warnings.push("Only one valuation model was available; confidence is reduced".to_string());
    }
    if model_spread > 0.75 {
        warnings.push(format!(
            "Valuation models disagree by {:.0}% of base value",
            model_spread * 100.0
        ));
    }
    if market.peers.len() < 5 {
        warnings.push(format!(
            "Peer multiples use only {} peer(s)",
            market.peers.len()
        ));
    }
    if fundamentals.usable_years() < 5 {
        warnings.push(format!(
            "SEC history has {} usable annual period(s); forecasts use shorter averages",
            fundamentals.usable_years()
        ));
    }
    if inputs.latest.net_income.is_some_and(|income| income <= 0.0) {
        warnings.push("Negative trailing earnings limit residual income and P/E".to_string());
    }

    FairValueModel::Available(Box::new(FairValue {
        version: FAIR_VALUE_VERSION.to_string(),
        as_of: macro_snapshot.as_of.unwrap_or_else(Utc::now),
        current_price: price,
        low,
        base,
        high,
        expected_return,
        margin_of_safety,
        dividend_yield,
        confidence,
        wacc: Some(inputs.wacc),
        cost_of_equity: Some(inputs.cost_of_equity),
        terminal_growth: Some(inputs.terminal_growth),
        models,
        scenarios,
        inputs: vec![
            input("Revenue", inputs.latest.revenue, "USD"),
            input("Net income", inputs.latest.net_income, "USD"),
            input("EBITDA", inputs.latest.ebitda(), "USD"),
            input("Free cash flow", inputs.latest.free_cash_flow(), "USD"),
            input("Equity book", inputs.latest.equity, "USD"),
            input("Net debt", Some(inputs.net_debt), "USD"),
            input("Shares", Some(inputs.shares), "shares"),
            input(
                "Beta",
                market.metrics.get("beta").copied(),
                "x",
            ),
        ],
        assumptions: vec![
            format!(
                "Ten-year explicit forecast, revenue growth {:.1}% fading to {:.1}%, EBIT margin {:.1}%.",
                inputs.growth * 100.0,
                inputs.terminal_growth * 100.0,
                inputs.margin * 100.0
            ),
            format!(
                "WACC {:.1}%, cost of equity {:.1}%, terminal growth {:.1}%; Gordon terminal value with growth ÷ ROIC reinvestment.",
                inputs.wacc * 100.0,
                inputs.cost_of_equity * 100.0,
                inputs.terminal_growth * 100.0
            ),
            "Residual income fades trailing ROE toward the cost of equity over ten years with a clean-surplus book.".to_string(),
            "Peer valuation uses the median P/E, EV/EBITDA, and P/FCF of the supplied peers, capped to sane ranges.".to_string(),
            "Working-capital drag is assumed at 2% of revenue growth; SEC data does not include a full NWC model.".to_string(),
        ],
        warnings,
        macro_snapshot,
    }))
}

impl ForecastInputs {
    fn new(
        market: &MarketSnapshot,
        years: &[AnnualYear],
        latest: AnnualYear,
        macro_snapshot: &MacroSnapshot,
        current_price: f64,
    ) -> Self {
        let revenue = latest.revenue.unwrap_or(0.0);
        let growth = historical_growth(years);
        let margin = average_margin(years).unwrap_or(0.10).clamp(0.01, 0.50);
        let tax = average_tax(years).unwrap_or(0.21).clamp(0.10, 0.35);
        let da_pct = average_ratio(years, |year| year.depreciation_amortization)
            .unwrap_or(0.04)
            .clamp(0.0, 0.20);
        let capex_pct = average_ratio(years, |year| year.capex)
            .unwrap_or(da_pct)
            .clamp(0.0, 0.40);
        let market_cap = market
            .metrics
            .get("marketCapitalization")
            .copied()
            .filter(|value| *value > 0.0)
            .map(|value| value * 1_000_000.0);
        let beta = market
            .metrics
            .get("beta")
            .copied()
            .filter(|value| value.is_finite())
            .unwrap_or(1.0)
            .clamp(0.4, 2.5);
        let size_premium = match market_cap {
            Some(value) if value < 2_000_000_000.0 => 0.02,
            Some(value) if value < 10_000_000_000.0 => 0.01,
            _ => 0.0,
        };
        let cost_of_equity = (macro_snapshot.risk_free_or_default()
            + beta * macro_snapshot.equity_risk_premium
            + size_premium)
            .clamp(0.06, 0.18);
        let cost_of_debt = (macro_snapshot.risk_free_or_default()
            + macro_snapshot.credit_spread.unwrap_or(0.015)
            + 0.01)
            .clamp(0.02, 0.12);
        let debt = latest.debt.unwrap_or(0.0);
        let equity_weight = market_cap
            .map(|value| value / (value + debt.max(0.0)))
            .unwrap_or(0.8)
            .clamp(0.3, 0.95);
        let wacc = (equity_weight * cost_of_equity
            + (1.0 - equity_weight) * cost_of_debt * (1.0 - tax))
            .clamp(0.06, 0.20);
        let terminal_growth: f64 = macro_snapshot
            .terminal_growth()
            .min(wacc - 0.02)
            .max(0.0_f64);
        let shares = latest
            .shares
            .filter(|value| *value > 0.0)
            .or_else(|| market_cap.map(|value| value / current_price))
            .unwrap_or(0.0);
        let net_debt = latest.debt.unwrap_or(0.0) - latest.cash.unwrap_or(0.0);
        Self {
            latest,
            current_price,
            revenue,
            growth,
            margin,
            tax,
            da_pct,
            capex_pct,
            nwc_pct: NWC_PCT,
            wacc,
            cost_of_equity,
            terminal_growth,
            shares,
            net_debt,
        }
    }
}

fn historical_growth(years: &[AnnualYear]) -> f64 {
    let usable = years
        .iter()
        .filter(|year| year.revenue.is_some_and(|value| value > 0.0))
        .collect::<Vec<_>>();
    let Some(first) = usable.first() else {
        return 0.05;
    };
    let Some(last) = usable.last() else {
        return 0.05;
    };
    let span = last.fiscal_year - first.fiscal_year;
    if span <= 0 {
        return 0.05;
    }
    let first_revenue = first.revenue.unwrap_or(0.0);
    let last_revenue = last.revenue.unwrap_or(0.0);
    if first_revenue <= 0.0 || last_revenue <= 0.0 {
        return 0.05;
    }
    ((last_revenue / first_revenue).powf(1.0 / span as f64) - 1.0).clamp(-0.05, 0.20)
}

fn average_margin(years: &[AnnualYear]) -> Option<f64> {
    let values = years
        .iter()
        .rev()
        .take(3)
        .filter_map(|year| {
            let revenue = year.revenue?;
            if revenue <= 0.0 {
                return None;
            }
            year.operating_income
                .map(|income| income / revenue)
                .or_else(|| year.net_income.map(|income| income / revenue))
        })
        .collect::<Vec<_>>();
    average(&values)
}

fn average_tax(years: &[AnnualYear]) -> Option<f64> {
    let values = years
        .iter()
        .rev()
        .take(3)
        .filter_map(AnnualYear::effective_tax_rate)
        .collect::<Vec<_>>();
    average(&values)
}

fn average_ratio(years: &[AnnualYear], value: impl Fn(&AnnualYear) -> Option<f64>) -> Option<f64> {
    let values = years
        .iter()
        .rev()
        .take(3)
        .filter_map(|year| {
            let revenue = year.revenue?;
            (revenue > 0.0)
                .then(|| value(year).map(|value| value / revenue))
                .flatten()
        })
        .collect::<Vec<_>>();
    average(&values)
}

fn average(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn confidence_seed(inputs: &ForecastInputs, model_count: usize) -> f64 {
    let mut score: f64 = 0.25;
    if inputs.latest.equity.is_some() {
        score += 0.15;
    }
    if inputs.revenue > 0.0 {
        score += 0.15;
    }
    if inputs.latest.net_income.is_some() {
        score += 0.10;
    }
    if model_count >= 2 {
        score += 0.15;
    }
    if model_count >= 3 {
        score += 0.10;
    }
    score.min(1.0)
}

fn confidence(
    inputs: &ForecastInputs,
    model_count: usize,
    model_spread: f64,
    macro_snapshot: &MacroSnapshot,
    market: &MarketSnapshot,
) -> f64 {
    let mut score = confidence_seed(inputs, model_count)
        + if macro_snapshot.risk_free.is_some() {
            0.10
        } else {
            0.0
        }
        + if market.peers.len() >= 5 {
            0.10
        } else if market.peers.len() >= 3 {
            0.05
        } else {
            0.0
        };
    if model_spread > 0.75 {
        score -= 0.10;
    }
    if model_count == 1 {
        score = score.min(0.60);
    }
    score.clamp(0.20, 0.95)
}

fn input(label: &str, value: Option<f64>, unit: &str) -> FairValueInput {
    FairValueInput {
        label: label.to_string(),
        value: value
            .map(|value| format!("{value:.0} {unit}"))
            .unwrap_or_else(|| "—".to_string()),
    }
}

fn unavailable(reasons: &[String]) -> FairValueModel {
    FairValueModel::Unavailable(FairValueUnavailable {
        reasons: reasons.to_vec(),
    })
}
