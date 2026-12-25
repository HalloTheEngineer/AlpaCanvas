//! Peer-multiple valuation as a cross-check on the cash-flow models.

use super::ForecastInputs;
use crate::MarketSnapshot;

pub(super) fn value(inputs: &ForecastInputs, market: &MarketSnapshot) -> Option<f64> {
    let shares = inputs.shares;
    if shares <= 0.0 {
        return None;
    }
    let latest = &inputs.latest;
    let pe = peer_median(market, "peTTM", 0.1, 200.0);
    let ev_ebitda = peer_median(market, "evEbitdaTTM", 0.5, 100.0);
    let pfcf = peer_median(market, "pfcfShareTTM", 0.5, 200.0);
    let mut values = Vec::new();
    if let (Some(multiple), Some(income)) = (pe, latest.net_income) {
        if income > 0.0 {
            values.push(multiple * income / shares);
        }
    }
    if let (Some(multiple), Some(ebitda)) = (ev_ebitda, latest.ebitda()) {
        if ebitda > 0.0 {
            values.push((multiple * ebitda - inputs.net_debt) / shares);
        }
    }
    if let (Some(multiple), Some(flow)) = (pfcf, latest.free_cash_flow()) {
        if flow > 0.0 {
            values.push(multiple * flow / shares);
        }
    }
    values.retain(|value| {
        value.is_finite()
            && *value > inputs.current_price * 0.05
            && *value < inputs.current_price * 10.0
    });
    median(&values)
}

fn peer_median(market: &MarketSnapshot, key: &str, min: f64, max: f64) -> Option<f64> {
    let values = market
        .peers
        .iter()
        .filter_map(|peer| peer.metrics.get(key).copied())
        .filter(|value| value.is_finite() && *value >= min && *value <= max)
        .collect::<Vec<_>>();
    (values.len() >= 3).then(|| median(&values)).flatten()
}

fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut values = values.to_vec();
    values.sort_by(f64::total_cmp);
    let middle = values.len() / 2;
    Some(if values.len().is_multiple_of(2) {
        (values[middle - 1] + values[middle]) / 2.0
    } else {
        values[middle]
    })
}
