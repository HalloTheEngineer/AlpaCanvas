//! Stock screener CLI probe.

use alpa_client::{AlpacaClient, Auth, BarsCache, Error, Paths, ResolveOptions};
use alpa_domain::{
    build_query, format_amount, format_number, format_percent, format_price, parse_amount, Feed,
    FilterOp, FundamentalsSource, ScreenField, ScreenFilter, ScreenInput, ScreenProvider,
    ScreenResult, ScreenSort, ScreenValue,
};
use serde::Deserialize;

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
    pub sort: Option<&'a str>,
    pub order: &'a str,
    pub limit: usize,
    pub offset: usize,
    pub provider: &'a str,
    pub symbols: &'a [String],
    pub feed: &'a str,
    /// "none", "tradingview", or "finnhub"; only used by local scans.
    pub fundamentals: &'a str,
}

#[derive(Debug, Deserialize)]
struct UiFile {
    #[serde(default)]
    watchlists: Vec<UiWatchlist>,
}

#[derive(Debug, Deserialize)]
struct UiWatchlist {
    #[serde(default)]
    symbols: Vec<String>,
}

pub async fn screen(
    options: &ResolveOptions,
    request: ScreenRequest<'_>,
    extra_filters: &[String],
    json: bool,
) -> Result<(), Error> {
    let provider = ScreenProvider::parse(request.provider)
        .ok_or_else(|| Error::Config(format!("unknown provider: {}", request.provider)))?;
    let sort = ScreenField::parse(
        request
            .sort
            .unwrap_or(if provider == ScreenProvider::Local {
                "volume"
            } else {
                "market_cap"
            }),
    )
    .ok_or_else(|| {
        Error::Config(format!(
            "unknown sort field: {}",
            request.sort.unwrap_or_default()
        ))
    })?;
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
    let fundamentals_source = FundamentalsSource::parse(request.fundamentals).ok_or_else(|| {
        Error::Config(format!(
            "unknown fundamentals source: {}",
            request.fundamentals
        ))
    })?;
    let fundamentals_enabled =
        provider == ScreenProvider::Local && fundamentals_source.is_enabled();
    let query = query.normalize();
    query
        .validate_for_with(provider, fundamentals_enabled)
        .map_err(Error::Config)?;

    let result = match provider {
        ScreenProvider::TradingView => {
            let response = alpa_tradingview::scan(&query)
                .await
                .map_err(|error| Error::Config(error.to_string()))?;
            response.result
        }
        ScreenProvider::Local => {
            let feed = request.feed.parse::<Feed>().map_err(Error::Config)?;
            let auth = Auth::resolve(options)?;
            let client = AlpacaClient::new(auth)?;
            let mut symbols = request.symbols.to_vec();
            symbols.extend(watchlist_symbols(options));
            let mut notices = Vec::new();
            let bars_cache = BarsCache::discover();
            let source = fundamentals_source;
            let scan = if source.is_enabled() && query.uses_fundamentals() {
                // A fundamental filter or sort needs every candidate filled
                // before the scan can decide which rows survive.
                let universe = alpa_screener::build_local_universe(&client, &symbols)
                    .await
                    .map_err(local_error)?;
                let map = match crate::fundamentals::fetch(source, &universe.symbols, options).await
                {
                    Ok(map) => {
                        if map.is_empty() {
                            notices.push("fundamentals source returned nothing".to_string());
                        }
                        map
                    }
                    Err(error) => {
                        notices.push(format!("fundamentals unavailable: {error}"));
                        alpa_domain::FundamentalsMap::new()
                    }
                };
                alpa_screener::scan_universe(
                    &client,
                    &query,
                    &universe,
                    feed,
                    &map,
                    true,
                    Some(&bars_cache),
                )
                .await
            } else {
                let mut scan = alpa_screener::scan(
                    &client,
                    &query,
                    &symbols,
                    feed,
                    &alpa_domain::FundamentalsMap::new(),
                    Some(&bars_cache),
                )
                .await
                .map_err(local_error)?;
                if source.is_enabled() && !scan.result.rows.is_empty() {
                    // Page-first: only the displayed rows need fundamentals.
                    let wanted = scan
                        .result
                        .rows
                        .iter()
                        .map(|row| row.symbol.clone())
                        .collect::<Vec<_>>();
                    match crate::fundamentals::fetch(source, &wanted, options).await {
                        Ok(map) => {
                            if map.is_empty() {
                                notices.push("fundamentals source returned nothing".to_string());
                            }
                            alpa_screener::merge_scan_fundamentals(&mut scan.result, &map);
                        }
                        Err(error) => notices.push(format!("fundamentals unavailable: {error}")),
                    }
                }
                Ok(scan)
            };
            match scan {
                Ok(scan) => {
                    notices.extend(scan.notice);
                    eprintln!(
                        "local scan · {} symbols · fundamentals {} · {}",
                        scan.universe,
                        source.label(),
                        provider.label()
                    );
                    if !notices.is_empty() {
                        eprintln!("warning: {}", notices.join("; "));
                    }
                    scan.result
                }
                Err(error) => return Err(local_error(error)),
            }
        }
    };
    print_result(&result, json)
}

/// Turn a screener failure into a CLI error, keeping client hints.
fn local_error(error: alpa_screener::LocalError) -> Error {
    match error {
        alpa_screener::LocalError::Client(error) => error,
        alpa_screener::LocalError::Config(message) => Error::Config(message),
    }
}

fn print_result(result: &ScreenResult, json: bool) -> Result<(), Error> {
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(result)
                .map_err(|error| Error::Config(error.to_string()))?
        );
        return Ok(());
    }
    println!(
        "{} matches · {} rows · {}",
        result.total,
        result.rows.len(),
        result.provider.label()
    );
    match result.provider {
        ScreenProvider::TradingView => {
            println!(
                "{:<14} {:<28} {:>9} {:>8} {:>10} {:>7} {:>6} {:>7} {:>8} SECTOR",
                "SYMBOL", "NAME", "PRICE", "CHG%", "MKT CAP", "P/E", "RSI", "RVOL", "OFF HI"
            );
            for row in &result.rows {
                println!(
                    "{:<14} {:<28} {:>9} {:>8} {:>10} {:>7} {:>6} {:>7} {:>8} {}",
                    row.symbol,
                    truncate(&row.name, 28),
                    format_price(row.price),
                    format_percent(row.change),
                    format_amount(row.market_cap),
                    format_number(row.pe),
                    format_number(row.rsi),
                    format_ratio(row.relative_volume),
                    format_percent(row.off_high()),
                    truncate(&row.sector, 28),
                );
            }
        }
        ScreenProvider::Local => {
            println!(
                "{:<12} {:<26} {:>9} {:>8} {:>10} {:>6} {:>9} {:>9} {:>8} {:>7} {:>8}",
                "SYMBOL",
                "NAME",
                "PRICE",
                "CHG%",
                "VOLUME",
                "RSI",
                "SMA50",
                "SMA200",
                "MACD",
                "RVOL",
                "OFF HI"
            );
            for row in &result.rows {
                println!(
                    "{:<12} {:<26} {:>9} {:>8} {:>10} {:>6} {:>9} {:>9} {:>8} {:>7} {:>8}",
                    row.symbol,
                    truncate(&row.name, 26),
                    format_price(row.price),
                    format_percent(row.change),
                    format_amount(row.volume),
                    format_number(row.rsi),
                    format_price(row.sma50),
                    format_price(row.sma200),
                    format_number(row.macd),
                    format_ratio(row.relative_volume),
                    format_percent(row.off_high()),
                );
            }
        }
    }
    Ok(())
}

fn format_ratio(value: Option<f64>) -> String {
    match value.filter(|value| value.is_finite()) {
        Some(value) => format!("{value:.2}x"),
        None => "—".to_string(),
    }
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

fn watchlist_symbols(options: &ResolveOptions) -> Vec<String> {
    let path = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
        .root()
        .join("ui.toml");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(file) = toml::from_str::<UiFile>(&raw) else {
        return Vec::new();
    };
    file.watchlists
        .into_iter()
        .flat_map(|watchlist| watchlist.symbols)
        .collect()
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
