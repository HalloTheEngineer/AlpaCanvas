use super::*;
use alpa_fred::MacroData;
use alpa_sec::AnnualYear;
use chrono::Utc;

fn year(fiscal_year: i32, revenue: f64, net_income: f64, equity: f64) -> AnnualYear {
    AnnualYear {
        fiscal_year,
        revenue: Some(revenue),
        net_income: Some(net_income),
        operating_income: Some(revenue * 0.15),
        pretax_income: Some(net_income / 0.79),
        tax_expense: Some(net_income / 0.79 * 0.21),
        depreciation_amortization: Some(revenue * 0.03),
        capex: Some(revenue * 0.04),
        operating_cash_flow: Some(net_income + revenue * 0.03),
        equity: Some(equity),
        assets: Some(equity * 2.0),
        cash: Some(100.0),
        debt: Some(200.0),
        shares: Some(100.0),
        dividends: Some(net_income * 0.20),
        ..AnnualYear::default()
    }
}

fn fundamentals() -> AnnualFundamentals {
    AnnualFundamentals {
        quarters: Vec::new(),
        symbol: "FIX".to_string(),
        cik: 1,
        entity_name: "Fixture Inc.".to_string(),
        years: (0..5)
            .map(|index| {
                let revenue = 800.0 * 1.10_f64.powi(index);
                year(
                    2021 + index,
                    revenue,
                    revenue * 0.10,
                    400.0 + index as f64 * 50.0,
                )
            })
            .collect(),
        balance: None,
        ttm: None,
        warnings: Vec::new(),
    }
}

fn market() -> MarketSnapshot {
    let mut market = MarketSnapshot::empty("FIX");
    market.price = Some(100.0);
    market.metrics.insert("beta".to_string(), 1.1);
    market
        .metrics
        .insert("marketCapitalization".to_string(), 10_000.0);
    market
        .metrics
        .insert("dividendYieldIndicatedAnnual".to_string(), 1.0);
    market.peers = (0..5)
        .map(|index| crate::PeerSnapshot {
            symbol: format!("P{index}"),
            metrics: std::collections::BTreeMap::from([
                ("peTTM".to_string(), 15.0 + index as f64),
                ("evEbitdaTTM".to_string(), 10.0 + index as f64),
                ("pfcfShareTTM".to_string(), 18.0 + index as f64),
                ("psTTM".to_string(), 12.0 + index as f64),
            ]),
        })
        .collect();
    market
}

fn macro_data() -> MacroData {
    MacroData {
        as_of: Some(Utc::now()),
        risk_free: Some(0.04),
        breakeven_inflation: Some(0.025),
        credit_spread: Some(0.015),
        cpi_yoy: Some(0.03),
        gdp_growth: Some(0.02),
        unemployment: Some(0.04),
        vix: Some(18.0),
        ..MacroData::default()
    }
}

#[test]
fn fair_value_combines_models_and_expresses_an_expected_return() {
    let model = compute(&market(), &fundamentals(), &macro_data());
    let value = model.available().expect("available fair value");
    assert!(value.base > 0.0);
    assert!(value.low < value.base && value.base < value.high);
    assert!(value.models.len() >= 2);
    assert!(value.expected_return.is_finite());
    assert!(value.wacc.is_some_and(|wacc| (0.05..0.20).contains(&wacc)));
    assert!((value.models.iter().map(|model| model.weight).sum::<f64>() - 1.0).abs() < 1e-9);
}

#[test]
fn buyback_heavy_book_skips_residual_income_and_widens_the_band() {
    let mut market = market();
    market
        .metrics
        .insert("marketCapitalization".to_string(), 60_000.0);
    let model = compute(&market, &fundamentals(), &macro_data());
    let value = model.available().expect("available fair value");
    assert!(!value
        .models
        .iter()
        .any(|model| model.name == "Residual income"));
    assert!(value
        .warnings
        .iter()
        .any(|warning| warning.contains("Residual income skipped")));
    assert!(value.high / value.low > 1.2);
}

#[test]
fn a_single_model_widens_the_band_and_caps_confidence() {
    let mut market = market();
    market.peers.clear();
    let model = compute(&market, &fundamentals(), &macro_data());
    let value = model.available().expect("available fair value");
    assert_eq!(value.models.len(), 1);
    assert!(value.confidence <= 0.60);
    assert!(value.high / value.low >= 1.4);
}

fn loss_making() -> AnnualFundamentals {
    let mut fundamentals = fundamentals();
    for year in &mut fundamentals.years {
        year.net_income = Some(-10.0);
        year.operating_income = Some(-5.0);
        year.operating_cash_flow = Some(-8.0);
        year.capex = Some(30.0);
        year.depreciation_amortization = Some(5.0);
    }
    fundamentals
}

#[test]
fn a_loss_maker_gets_a_labelled_sales_multiple_fallback() {
    let model = compute(&market(), &loss_making(), &macro_data());
    let value = model
        .available()
        .unwrap_or_else(|| panic!("{:?}", model.unavailable_reasons()));
    assert_eq!(value.models.len(), 1);
    assert_eq!(value.models[0].name, "Sales multiple (fallback)");
    assert!(value.confidence <= 0.45);
    assert!(value
        .warnings
        .iter()
        .any(|warning| warning.contains("Sales multiple only")));
    assert!(value.high / value.low > 1.4);
}

#[test]
fn sales_fallback_prefers_trailing_revenue() {
    let mut market = market();
    market.metrics.insert("revenuePerShareTTM".to_string(), 5.0);
    let model = compute(&market, &loss_making(), &macro_data());
    let value = model
        .available()
        .unwrap_or_else(|| panic!("{:?}", model.unavailable_reasons()));
    // Peer P/S median is 14, trailing revenue is 5 × 100 shares.
    assert!((value.models[0].value - 70.0).abs() < 1e-6);
}

#[test]
fn skipped_models_report_their_specific_reasons() {
    let mut market = market();
    for peer in &mut market.peers {
        peer.metrics.remove("psTTM");
    }
    let model = compute(&market, &loss_making(), &macro_data());
    assert!(model.available().is_none());
    let reasons = model.unavailable_reasons();
    assert!(reasons
        .iter()
        .any(|reason| reason.contains("Discounted cash flow skipped")));
    assert!(reasons
        .iter()
        .any(|reason| reason.contains("Residual income skipped")));
    assert!(reasons
        .iter()
        .any(|reason| reason.contains("Peer multiples skipped")));
    assert!(reasons
        .iter()
        .any(|reason| reason.contains("Sales multiple skipped")));
}

#[test]
fn sales_fallback_needs_five_peers() {
    let mut market = market();
    market.peers.truncate(4);
    let model = compute(&market, &loss_making(), &macro_data());
    assert!(model.available().is_none());
    assert!(model
        .unavailable_reasons()
        .iter()
        .any(|reason| reason.contains("fewer than five peers")));
}

#[test]
fn empty_fundamentals_are_unavailable() {
    let mut fundamentals = fundamentals();
    fundamentals.years.clear();
    let model = compute(&market(), &fundamentals, &macro_data());
    assert!(model.available().is_none());
    assert!(!model.unavailable_reasons().is_empty());
}

#[test]
fn negative_earnings_still_allow_a_dcf_or_multiple() {
    let mut fundamentals = fundamentals();
    for year in &mut fundamentals.years {
        year.net_income = Some(-10.0);
    }
    let model = compute(&market(), &fundamentals, &macro_data());
    let value = model.available().expect("available fair value");
    assert!(value
        .models
        .iter()
        .any(|model| model.name == "Discounted cash flow"));
}

#[test]
fn cash_flow_requires_observed_cash_and_debt() {
    let mut fundamentals = fundamentals();
    fundamentals.years.last_mut().unwrap().debt = None;
    let result = compute(&market(), &fundamentals, &macro_data());
    let value = result.available().unwrap();
    assert!(value
        .models
        .iter()
        .all(|model| model.name != "Discounted cash flow"));
    assert!(value.scenarios.is_empty());
    assert!(value
        .warnings
        .iter()
        .any(|warning| warning.contains("cash or debt was not reported")));
}

#[test]
fn cash_flow_scenarios_apply_assumption_changes_instead_of_probabilities() {
    let result = compute(&market(), &fundamentals(), &macro_data());
    let scenarios = &result.available().unwrap().scenarios;
    assert_eq!(scenarios.len(), 3);
    assert!(scenarios
        .windows(2)
        .all(|pair| pair[0].value < pair[1].value));
    assert!(scenarios
        .iter()
        .all(|scenario| scenario.probability.is_none() && scenario.assumptions.is_some()));
}
