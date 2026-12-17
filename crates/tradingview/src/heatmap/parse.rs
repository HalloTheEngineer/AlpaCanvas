//! Scanner row parsing and index share-class deduplication.

use super::{number_value, tail, text_value};
use alpa_domain::{HeatmapData, HeatmapTile};
use serde_json::Value;
use std::collections::HashMap;

/// Parse scanner rows into heatmap tiles.
pub fn parse_heatmap(value: &Value) -> HeatmapData {
    let (rows, reported) = parse_rows(value);
    let tiles = rows.into_iter().map(|row| row.tile).collect::<Vec<_>>();
    let total = if reported == 0 {
        tiles.len()
    } else {
        reported.max(tiles.len())
    };
    HeatmapData {
        tiles,
        total,
        missing: Vec::new(),
    }
}

/// Index maps can list several share classes of the same company. Keep the
/// listing TradingView flags as primary, or the largest one when the feed has
/// no primary flag. Custom maps go through `parse_heatmap` and keep every
/// ticker the user asked for.
pub(super) fn parse_index_heatmap(value: &Value) -> HeatmapData {
    let (rows, reported) = parse_rows(value);
    let mut keep = vec![true; rows.len()];
    let mut best: HashMap<String, usize> = HashMap::new();
    for (index, row) in rows.iter().enumerate() {
        if row.key.is_empty() {
            continue;
        }
        match best.get(&row.key).copied() {
            None => {
                best.insert(row.key.clone(), index);
            }
            Some(other) if row_wins(row, &rows[other]) => {
                keep[other] = false;
                best.insert(row.key.clone(), index);
            }
            Some(_) => keep[index] = false,
        }
    }
    let removed = keep.iter().filter(|keep| !**keep).count();
    let mut tiles = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        if keep[index] {
            tiles.push(row.tile);
        }
    }
    let total = if reported == 0 {
        tiles.len()
    } else {
        reported.saturating_sub(removed).max(tiles.len())
    };
    HeatmapData {
        tiles,
        total,
        missing: Vec::new(),
    }
}

struct ParsedRow {
    tile: HeatmapTile,
    primary: Option<bool>,
    key: String,
}

fn parse_rows(value: &Value) -> (Vec<ParsedRow>, usize) {
    let reported = value.get("totalCount").and_then(Value::as_u64).unwrap_or(0) as usize;
    let mut rows = Vec::new();
    if let Some(data_rows) = value.get("data").and_then(Value::as_array) {
        for row in data_rows {
            let Some(symbol) = row
                .get("s")
                .and_then(Value::as_str)
                .filter(|symbol| !symbol.is_empty())
            else {
                continue;
            };
            let data = row.get("d").and_then(Value::as_array);
            let cell = |index: usize| data.and_then(|data| data.get(index));
            let market_cap = cell(4).and_then(number_value);
            let ticker = cell(0)
                .and_then(text_value)
                .unwrap_or_else(|| tail(symbol).to_string());
            let exchange = cell(6).and_then(text_value).unwrap_or_else(|| {
                symbol
                    .split_once(':')
                    .map(|(exchange, _)| exchange.to_string())
                    .unwrap_or_default()
            });
            let name = cell(1).and_then(text_value).unwrap_or_default();
            rows.push(ParsedRow {
                tile: HeatmapTile {
                    symbol: symbol.to_string(),
                    ticker,
                    name: name.clone(),
                    exchange,
                    price: cell(2).and_then(number_value),
                    change: cell(3).and_then(number_value),
                    change_hour: cell(11).and_then(number_value),
                    change_4h: cell(12).and_then(number_value),
                    change_week: cell(7).and_then(number_value),
                    change_month: cell(8).and_then(number_value),
                    change_3m: cell(13).and_then(number_value),
                    change_6m: cell(14).and_then(number_value),
                    change_ytd: cell(9).and_then(number_value),
                    change_year: cell(15).and_then(number_value),
                    premarket_change: cell(16).and_then(number_value),
                    postmarket_change: cell(17).and_then(number_value),
                    relative_volume: cell(18).and_then(number_value),
                    volatility_day: cell(19).and_then(number_value),
                    gap: cell(20).and_then(number_value),
                    market_cap,
                    sector: cell(5).and_then(text_value).unwrap_or_default(),
                    size: market_cap.unwrap_or(0.0),
                    pnl_pct: None,
                },
                primary: cell(10).and_then(bool_value),
                key: name.trim().to_lowercase(),
            });
        }
    }
    (rows, reported)
}

fn row_wins(candidate: &ParsedRow, current: &ParsedRow) -> bool {
    match (candidate.primary, current.primary) {
        (Some(true), Some(false)) => true,
        (Some(false), Some(true)) => false,
        _ => candidate.tile.size > current.tile.size,
    }
}

fn bool_value(value: &Value) -> Option<bool> {
    value
        .as_bool()
        .or_else(|| value.as_i64().map(|number| number != 0))
}
