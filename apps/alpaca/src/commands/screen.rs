//! Stock screener CLI probe.

use alpa_client::Error;
use alpa_domain::{
    build_query, format_amount, format_number, format_percent, format_price, parse_amount,
    FilterOp, ScreenField, ScreenFilter, ScreenInput, ScreenSort, ScreenValue,
};

pub struct ScreenRequest<'a> {
    pub min_cap: Option<&'a str>,
    pub max_cap: Option<&'a str>,
    pub min_price: Option<f64>,
    pub max_price: Option<f64>,
    pub min_volume: Option<&'a str>,
    pub min_change: Option<f64>,
    pub max_change: Option<f64>,
    pub max_pe: Option<f64>,
    pub min_yield: Option<f64>,
    pub min_rsi: Option<f64>,
    pub max_rsi: Option<f64>,
    pub sector: Option<&'a str>,
    pub sort: &'a str,
    pub order: &'a str,
    pub limit: usize,
    pub offset: usize,
}

pub async fn screen(
    request: ScreenRequest<'_>,
    extra_filters: &[String],
    json: bool,
) -> Result<(), Error> {
    let sort = ScreenField::parse(request.sort)
        .ok_or_else(|| Error::Config(format!("unknown sort field: {}", request.sort)))?;
    let descending = match request.order.trim().to_ascii_lowercase().as_str() {
        "asc" | "ascending" => false,
        "desc" | "descending" => true,
        other => {
            return Err(Error::Config(format!(
                "unknown order {other:?}; use asc or desc"
            )))
        }
    };
    let input = ScreenInput {
        min_cap: parse_amount_field(request.min_cap, "min-cap")?,
        max_cap: parse_amount_field(request.max_cap, "max-cap")?,
        min_price: request.min_price,
        max_price: request.max_price,
        min_volume: parse_amount_field(request.min_volume, "min-volume")?,
        min_change: request.min_change,
        max_change: request.max_change,
        max_pe: request.max_pe,
        min_yield: request.min_yield,
        min_rsi: request.min_rsi,
        max_rsi: request.max_rsi,
        sector: request.sector.map(str::to_string),
        sort: ScreenSort {
            field: sort,
            descending,
        },
        limit: request.limit,
        offset: request.offset,
    };
    let mut query = build_query(&input);
    for raw in extra_filters {
        query.filters.push(parse_filter(raw)?);
    }
    let query = query.normalize();
    query.validate().map_err(Error::Config)?;

    let response = alpa_tradingview::scan(&query)
        .await
        .map_err(|error| Error::Config(error.to_string()))?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&response.result)
                .map_err(|error| Error::Config(error.to_string()))?
        );
        return Ok(());
    }
    println!(
        "{} matches · {} rows · unofficial TradingView scanner",
        response.result.total,
        response.result.rows.len()
    );
    println!(
        "{:<14} {:<28} {:>9} {:>8} {:>10} {:>7} {:>6} SECTOR",
        "SYMBOL", "NAME", "PRICE", "CHG%", "MKT CAP", "P/E", "RSI"
    );
    for row in &response.result.rows {
        println!(
            "{:<14} {:<28} {:>9} {:>8} {:>10} {:>7} {:>6} {}",
            row.symbol,
            truncate(&row.name, 28),
            format_price(row.price),
            format_percent(row.change),
            format_amount(row.market_cap),
            format_number(row.pe),
            format_number(row.rsi),
            truncate(&row.sector, 28),
        );
    }
    Ok(())
}

fn parse_amount_field(value: Option<&str>, name: &str) -> Result<Option<f64>, Error> {
    match value {
        Some(value) => {
            parse_amount(value).map_err(|error| Error::Config(format!("{name}: {error}")))
        }
        None => Ok(None),
    }
}

fn parse_filter(raw: &str) -> Result<ScreenFilter, Error> {
    let mut parts = raw.splitn(3, ':');
    let field = parts
        .next()
        .and_then(ScreenField::parse)
        .ok_or_else(|| Error::Config(format!("unknown filter field in {raw:?}")))?;
    let op = parts
        .next()
        .and_then(FilterOp::parse)
        .ok_or_else(|| Error::Config(format!("unknown filter operation in {raw:?}")))?;
    let value = parts
        .next()
        .ok_or_else(|| Error::Config(format!("missing filter value in {raw:?}")))?;
    let parsed = match op {
        FilterOp::Between => {
            let (low, high) = value
                .split_once("..")
                .or_else(|| value.split_once(','))
                .ok_or_else(|| Error::Config(format!("between needs low..high in {raw:?}")))?;
            let low = parse_number(low, raw)?;
            let high = parse_number(high, raw)?;
            ScreenValue::range(low, high)
        }
        FilterOp::Equals if !field.is_numeric() => ScreenValue::text(value),
        _ => ScreenValue::Number(parse_number(value, raw)?),
    };
    Ok(ScreenFilter {
        field,
        op,
        value: parsed,
    })
}

fn parse_number(value: &str, raw: &str) -> Result<f64, Error> {
    value
        .trim()
        .parse::<f64>()
        .map_err(|_| Error::Config(format!("invalid number in {raw:?}")))
}

fn truncate(value: &str, width: usize) -> String {
    if value.chars().count() <= width {
        value.to_string()
    } else {
        value
            .chars()
            .take(width.saturating_sub(1))
            .collect::<String>()
            + "…"
    }
}
