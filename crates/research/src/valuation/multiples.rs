//! Peer-multiple valuation as a cross-check on the cash-flow models.

use super::ForecastInputs;
use crate::MarketSnapshot;

pub(super) fn value(inputs: &ForecastInputs, market: &MarketSnapshot) -> Result<f64, &'static str> {
    let shares = inputs.shares;
    if shares <= 0.0 {
        return Err("no usable share count");
    }
    let latest = &inputs.latest;
    let pe = peer_median(market, "peTTM", 0.1, 200.0, 3);
    let ev_ebitda = peer_median(market, "evEbitdaTTM", 0.5, 100.0, 3);
    let pfcf = peer_median(market, "pfcfShareTTM", 0.5, 200.0, 3);
    if pe.is_none() && ev_ebitda.is_none() && pfcf.is_none() {
        return Err("fewer than three peers supplied a usable multiple");
    }
    let mut values = Vec::new();
    if let (Some(multiple), Some(income)) = (pe, latest.net_income) {
        if income > 0.0 {
            values.push(multiple * income / shares);
        }
    }
    if let (Some(multiple), Some(ebitda), Some(net_debt)) =
        (ev_ebitda, latest.ebitda(), inputs.net_debt)
    {
        if ebitda > 0.0 {
            values.push((multiple * ebitda - net_debt) / shares);
        }
    }
    if let (Some(multiple), Some(flow)) = (pfcf, latest.free_cash_flow()) {
        if flow > 0.0 {
            values.push(multiple * flow / shares);
        }
    }
    values.retain(|value| sane(inputs, *value));
    if values.is_empty() {
        return Err("no positive trailing earnings, EBITDA, or free cash flow");
    }
    median(&values).ok_or("the peer multiples produced no usable value")
}

/// Last-resort cross-check for loss-making growers: peer median P/S. It
/// ignores margins, so it only runs when every other model is unavailable and
/// at least five peers report a multiple.
pub(super) fn sales_value(
    inputs: &ForecastInputs,
    market: &MarketSnapshot,
) -> Result<f64, &'static str> {
    let shares = inputs.shares;
    if shares <= 0.0 {
        return Err("no usable share count");
    }
    let revenue = trailing_revenue(inputs, market);
    if revenue <= 0.0 {
        return Err("trailing revenue is not positive");
    }
    let ps = peer_median(market, "psTTM", 0.1, 50.0, 5)
        .ok_or("fewer than five peers supplied a usable price-to-sales multiple")?;
    let value = ps * revenue / shares;
    if !sane(inputs, value) {
        return Err("the sales multiple produced an implausible value");
    }
    Ok(value)
}

/// Sales multiples should use the trailing twelve months when the snapshot
/// supplies revenue per share; the latest 10-K can be up to a year stale for a
/// fast grower.
fn trailing_revenue(inputs: &ForecastInputs, market: &MarketSnapshot) -> f64 {
    market
        .metrics
        .get("revenuePerShareTTM")
        .copied()
        .filter(|value| value.is_finite() && *value > 0.0)
        .map(|value| value * inputs.shares)
        .filter(|value| *value > 0.0)
        .unwrap_or(inputs.revenue)
}

fn sane(inputs: &ForecastInputs, value: f64) -> bool {
    value.is_finite() && value > inputs.current_price * 0.05 && value < inputs.current_price * 10.0
}

fn peer_median(
    market: &MarketSnapshot,
    key: &str,
    min: f64,
    max: f64,
    min_peers: usize,
) -> Option<f64> {
    let values = market
        .peers
        .iter()
        .filter_map(|peer| peer.metrics.get(key).copied())
        .filter(|value| value.is_finite() && *value >= min && *value <= max)
        .collect::<Vec<_>>();
    (values.len() >= min_peers)
        .then(|| median(&values))
        .flatten()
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
