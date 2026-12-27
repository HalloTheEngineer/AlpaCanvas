//! Attach the data behind the numerical report to the evidence used for writing it.

use super::Execution;
use crate::{Evidence, EvidenceKind, FairValueModel, FairValueUnavailable};
use chrono::Utc;
use serde_json::json;

pub(super) fn prepare(execution: &mut Execution) {
    let evidence = &mut execution.market.evidence;
    if let Some(price) = execution
        .market
        .price
        .filter(|price| price.is_finite() && *price > 0.0)
    {
        let at = execution.market.price_at;
        let mut quote = Evidence::new(
            "market:quote",
            EvidenceKind::MarketData,
            "Market data provider",
            "Reference quote",
            format!(
                "Price {price:.2}. Observation time: {}.",
                at.map_or_else(|| "unknown".to_string(), |at| at.to_rfc3339())
            ),
        );
        quote.published_at = at;
        quote.metadata = json!({"price": price, "observed_at": at});
        evidence.push(quote);
    }
    if let Some(fundamentals) = &execution.fundamentals {
        if let Some(year) = fundamentals.latest() {
            let mut item = Evidence::new(
                "sec:annual", EvidenceKind::Filing, "SEC Company Facts",
                format!("{} annual financials", fundamentals.entity_name),
                format!(
                    "Fiscal year {}; period end {}; filed {}. Revenue {}, operating profit {}, net income {}, cash {}, debt {} (USD).",
                    year.fiscal_year, date(year.period_end), date(year.filed), amount(year.revenue),
                    amount(year.operating_income), amount(year.net_income), amount(year.cash), amount(year.debt),
                ),
            );
            item.url = Some(format!(
                "https://www.sec.gov/edgar/browse/?CIK={}",
                fundamentals.cik
            ));
            item.metadata = json!({"cik": fundamentals.cik, "latest": year, "annual_periods": fundamentals.years.len()});
            evidence.push(item);
        }
    }
    if let Some(macro_data) = &execution.macro_data {
        let mut item = Evidence::new(
            "fred:macro",
            EvidenceKind::MarketData,
            "FRED",
            "Macro and discount-rate inputs",
            format!(
                "10-year Treasury yield: {}; credit spread: {}. Date: {}.",
                rate(macro_data.risk_free),
                rate(macro_data.credit_spread),
                date(macro_data.as_of.map(|at| at.date_naive()))
            ),
        );
        item.url = Some("https://fred.stlouisfed.org/".to_string());
        item.published_at = macro_data.as_of;
        item.metadata = json!(macro_data);
        evidence.push(item);
    }
    let Some(fundamentals) = &execution.fundamentals else {
        return;
    };
    if !crate::decision::quote_is_current(execution.market.price_at, Utc::now()) {
        execution.fair_value = Some(FairValueModel::Unavailable(FairValueUnavailable {
            reasons: vec![
                "A current timestamped quote is required to compare against fair value".to_string(),
            ],
        }));
        return;
    }
    let missing_macro = alpa_fred::MacroData::default();
    let valuation = crate::compute_fair_value(
        &execution.market,
        fundamentals,
        execution.macro_data.as_ref().unwrap_or(&missing_macro),
    );
    if let Some(value) = valuation.available() {
        let mut item = Evidence::new(
            "valuation:local", EvidenceKind::MarketData, "AlpaCanvas local valuation", "Fair-value assumptions and range",
            format!(
                "Base value {:.2}, model range {:.2}–{:.2}, reference price {:.2}. The range is conditional on the supplied assumptions. {}",
                value.base, value.low, value.high, value.current_price, value.assumptions.join(" "),
            ),
        );
        item.metadata = json!(value);
        execution.market.evidence.push(item);
    }
    execution.fair_value = Some(valuation);
}

fn date(value: Option<chrono::NaiveDate>) -> String {
    value.map_or_else(|| "unknown".to_string(), |date| date.to_string())
}

fn amount(value: Option<f64>) -> String {
    value.map_or_else(|| "unknown".to_string(), |value| format!("{value:.0}"))
}

fn rate(value: Option<f64>) -> String {
    value.map_or_else(
        || "unknown".to_string(),
        |value| format!("{:.2}%", value * 100.0),
    )
}

pub(super) fn compare_previous(
    store: &crate::RunStore,
    context: &crate::RunContext,
    report: &crate::ResearchReport,
) -> Option<crate::DecisionComparison> {
    store
        .list_runs(&context.symbol)
        .ok()?
        .into_iter()
        .filter(|run| {
            run.status == crate::RunStatus::Completed && run.created_at < context.created_at
        })
        .take(20)
        .filter_map(|run| store.load_run(&context.symbol, &run.run_id).ok())
        .find_map(|run| {
            let previous = run.report?;
            (previous.horizon_trading_days() == report.horizon_trading_days()).then(|| {
                crate::DecisionComparison::build(
                    report,
                    &previous,
                    run.context.scoring_version == context.scoring_version
                        && previous.schema_version == report.schema_version,
                )
            })
        })
}
