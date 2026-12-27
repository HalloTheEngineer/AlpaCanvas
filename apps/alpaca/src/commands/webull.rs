//! Commands for Webull's anonymous guest listings.

use crate::commands::WebullCommand;
use alpa_client::Error;
use alpa_webull::{
    HistoryInterval, Instrument, MoverRow, MoversSide, ScreenerBucket, ScreenerFilter,
    ScreenerRange,
};
use chrono::{DateTime, Utc};
use serde_json::json;

fn map(error: alpa_webull::Error) -> Error {
    Error::Config(format!("Webull: {error}"))
}

/// Build the filter list from command-line bounds. Only verified filters are
/// included, and a range with neither bound is left out.
pub fn screen_request(
    min_price: Option<f64>,
    max_price: Option<f64>,
    min_market_cap: Option<f64>,
    max_market_cap: Option<f64>,
    min_volume: Option<f64>,
) -> Vec<ScreenerRange> {
    let bounds = [
        (ScreenerFilter::Price, min_price, max_price),
        (ScreenerFilter::MarketValue, min_market_cap, max_market_cap),
        (ScreenerFilter::Volume, min_volume, None),
    ];
    bounds
        .into_iter()
        .filter_map(|(filter, min, max)| {
            (min.is_some() || max.is_some()).then_some(ScreenerRange { filter, min, max })
        })
        .collect()
}

/// Filter the anonymous U.S. screener, report its match count, and optionally
/// show how the matches are spread across one filter.
pub async fn screen(
    ranges: &[ScreenerRange],
    limit: usize,
    distribution: Option<&str>,
    json: bool,
) -> Result<(), Error> {
    let distribution_filter = match distribution {
        Some(name) => Some(ScreenerFilter::parse(name).ok_or_else(|| {
            Error::Config(format!(
                "Webull screener has no distribution for {name}; use price, market-cap, or volume"
            ))
        })?),
        None => None,
    };
    let client = alpa_webull::shared();
    let page = client.screen(ranges, limit).await.map_err(map)?;
    let buckets = match distribution_filter {
        Some(filter) => Some(
            client
                .screen_distribution(filter, ranges)
                .await
                .map_err(map)?,
        ),
        None => None,
    };
    if json {
        print_json(&json!({
            "source": "Webull guest screener",
            "fetched_at": page.fetched_at,
            "filters": ranges,
            "total": page.total,
            "returned": page.rows.len(),
            "rows": page.rows,
            "distribution": distribution_filter.map(|filter| json!({
                "filter": filter,
                "scope": "all listings matching the other filters; the filter being distributed is excluded",
                "buckets_total": buckets.as_ref().map(|buckets| buckets.iter().map(|bucket| bucket.count).sum::<u64>()),
                "buckets": buckets,
            })),
            "scope": "rows are the highest market caps matching the filters; total covers every match",
        }))?;
        return Ok(());
    }
    for row in &page.rows {
        println!(
            "{} {} {} {}{} cap {} vol {}",
            row.symbol,
            row.exchange,
            row.price
                .map_or_else(|| "n/a".to_string(), |value| format!("{value:.2}")),
            row.change_ratio
                .map_or_else(String::new, |value| format!("{:+.1}% ", value * 100.0)),
            row.name,
            row.market_value.map_or_else(|| "n/a".to_string(), compact),
            row.volume.map_or_else(|| "n/a".to_string(), compact),
        );
    }
    println!(
        "{} rows of {} matching listings · Webull guest screener · fetched {}",
        page.rows.len(),
        page.total,
        page.fetched_at.format("%Y-%m-%d %H:%M UTC")
    );
    if let (Some(filter), Some(buckets)) = (distribution_filter, buckets.as_ref()) {
        print_distribution(filter, buckets);
    }
    Ok(())
}

/// One side of the anonymous daily ranking. The provider's order is kept, and
/// the timestamps say which session the values belong to.
pub async fn movers(side: &str, limit: usize, json: bool) -> Result<(), Error> {
    let side = MoversSide::parse(side).ok_or_else(|| {
        Error::Config(format!(
            "Webull movers has no side {side}; use gainers or losers"
        ))
    })?;
    let client = alpa_webull::shared();
    let page = client.movers(side, limit).await.map_err(map)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&page)
                .map_err(|error| Error::Config(error.to_string()))?
        );
        return Ok(());
    }
    println!(
        "{} {} · Webull guest ranking · values as of {} · fetched {}",
        page.rows.len(),
        side.label(),
        page.updated_at.map_or_else(
            || "n/a".to_string(),
            |at| at.format("%Y-%m-%d %H:%M UTC").to_string()
        ),
        page.fetched_at.format("%Y-%m-%d %H:%M UTC"),
    );
    println!(
        "{:<10} {:<28} {:>10} {:>9} {:>12}",
        "SYMBOL", "NAME", "PRICE", "CHG%", "VOLUME"
    );
    for row in &page.rows {
        print_mover(row);
    }
    Ok(())
}

/// The U.S.-wide earnings window. How far paging got is printed, so a capped
/// read is never mistaken for a complete one.
pub async fn calendar(days: u32, json: bool) -> Result<(), Error> {
    let days = days.clamp(1, 90);
    let client = alpa_webull::shared();
    let start = alpa_domain::calendar::exchange_date(Utc::now());
    let end = start
        .checked_add_days(chrono::Days::new(u64::from(days)))
        .unwrap_or(start);
    let window = client.earnings_calendar(start, end).await.map_err(map)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&window)
                .map_err(|error| Error::Config(error.to_string()))?
        );
        return Ok(());
    }
    println!(
        "{} U.S. reports · next {} days · {} {} · fetched {}",
        window.events.len(),
        days,
        window.pages,
        if window.pages == 1 { "page" } else { "pages" },
        window.fetched_at.format("%Y-%m-%d %H:%M UTC"),
    );
    if !window.complete() {
        // Say which end produced a short window: cap, repeated page, or failure.
        println!("coverage incomplete: {}", window.stopped.label());
    }
    println!(
        "{:<18} {:<8} {:<10} {:<24} {:>8}",
        "DATE", "SYMBOL", "EXCHANGE", "NAME", "EST EPS"
    );
    for row in &window.events {
        // A provider window reads as a range, never as one confirmed day.
        println!(
            "{:<18} {:<8} {:<10} {:<24} {:>8}",
            row.date_label(),
            row.symbol,
            row.exchange,
            row.name.chars().take(24).collect::<String>(),
            row.event
                .estimated_eps
                .map_or_else(|| "n/a".to_string(), |value| format!("{value:.2}")),
        );
    }
    if window.skipped > 0 {
        println!(
            "{} rows could not be attributed to a listing",
            window.skipped
        );
    }
    Ok(())
}

/// One U.S. ex-date. It is a large stream, so the page budget is its own and
/// the read says when that budget ended it.
pub async fn dividends(day: u32, json: bool) -> Result<(), Error> {
    let day = day.min(6);
    let client = alpa_webull::shared();
    let today = alpa_domain::calendar::exchange_date(Utc::now());
    let date = today
        .checked_add_days(chrono::Days::new(u64::from(day)))
        .unwrap_or(today);
    let window = client.dividend_calendar(date).await.map_err(map)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&window)
                .map_err(|error| Error::Config(error.to_string()))?
        );
        return Ok(());
    }
    println!(
        "{} U.S. ex-dividend · {} · {} {} · fetched {}",
        window.dividends.len(),
        window.date.format("%a %d %b %Y"),
        window.pages,
        if window.pages == 1 { "page" } else { "pages" },
        window.fetched_at.format("%Y-%m-%d %H:%M UTC"),
    );
    if !window.complete() {
        println!("coverage incomplete: {}", window.stopped.label());
    }
    println!(
        "{:<8} {:<10} {:<24} {:>14} {:<12}",
        "SYMBOL", "EXCHANGE", "NAME", "AMOUNT", "PAYS"
    );
    for row in &window.dividends {
        println!(
            "{:<8} {:<10} {:<24} {:>14} {:<12}",
            row.symbol,
            row.exchange,
            row.name.chars().take(24).collect::<String>(),
            row.amount_label(),
            row.pay_label(),
        );
    }
    if window.skipped > 0 {
        println!(
            "{} rows could not be attributed to a listing",
            window.skipped
        );
    }
    Ok(())
}

/// The U.S.-wide split window. Splits are sparse, so the text form is short.
pub async fn splits(days: u32, json: bool) -> Result<(), Error> {
    let days = days.clamp(1, 90);
    let client = alpa_webull::shared();
    let start = alpa_domain::calendar::exchange_date(Utc::now());
    let end = start
        .checked_add_days(chrono::Days::new(u64::from(days)))
        .unwrap_or(start);
    let window = client.split_calendar(start, end).await.map_err(map)?;
    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&window)
                .map_err(|error| Error::Config(error.to_string()))?
        );
        return Ok(());
    }
    println!(
        "{} U.S. splits · next {} days · {} {} · fetched {}",
        window.splits.len(),
        days,
        window.pages,
        if window.pages == 1 { "page" } else { "pages" },
        window.fetched_at.format("%Y-%m-%d %H:%M UTC"),
    );
    if !window.complete() {
        println!("coverage incomplete: {}", window.stopped.label());
    }
    println!(
        "{:<18} {:<8} {:<10} {:<24} {:>10}",
        "EFFECTIVE", "SYMBOL", "EXCHANGE", "NAME", "RATIO"
    );
    for row in &window.splits {
        println!(
            "{:<18} {:<8} {:<10} {:<24} {:>10}",
            row.effective_date,
            row.symbol,
            row.exchange,
            row.name.chars().take(24).collect::<String>(),
            row.ratio_label(),
        );
    }
    Ok(())
}

fn print_mover(row: &MoverRow) {
    println!(
        "{:<10} {:<28} {:>10} {:>9} {:>12}",
        row.symbol,
        row.name.chars().take(28).collect::<String>(),
        row.price
            .map_or_else(|| "n/a".to_string(), |price| format!("{price:.2}")),
        row.change_ratio.map_or_else(
            || "n/a".to_string(),
            |ratio| format!("{:+.2}", ratio * 100.0)
        ),
        row.volume.map_or_else(|| "n/a".to_string(), compact),
    );
}

/// Dollar and share amounts in a readable unit, with the exact filter values
/// printed alongside the buckets.
fn compact(value: f64) -> String {
    if value.abs() >= 1e12 {
        format!("{:.2}T", value / 1e12)
    } else if value.abs() >= 1e9 {
        format!("{:.2}B", value / 1e9)
    } else if value.abs() >= 1e6 {
        format!("{:.1}M", value / 1e6)
    } else if value.abs() >= 1e3 {
        format!("{:.1}K", value / 1e3)
    } else {
        format!("{value:.0}")
    }
}

fn print_distribution(filter: ScreenerFilter, buckets: &[ScreenerBucket]) {
    // The buckets describe the listings that pass the other filters, so their
    // sum is the denominator and is stated rather than implied.
    let total = buckets.iter().map(|bucket| bucket.count).sum::<u64>();
    println!(
        "{} distribution · {} listings matching the other filters (the distributed filter is excluded)",
        filter.label(),
        total
    );
    for (index, bucket) in buckets.iter().enumerate() {
        if bucket.count == 0 {
            continue;
        }
        match buckets.get(index + 1) {
            Some(next) => println!(
                "  {} – {}: {}",
                compact(bucket.from),
                compact(next.from),
                bucket.count
            ),
            // The top bucket is open-ended.
            None => println!("  {}+: {}", compact(bucket.from), bucket.count),
        }
    }
}

/// Show every exact-symbol match, the chosen listing, and any ambiguity.
pub async fn lookup(symbol: &str, json: bool) -> Result<(), Error> {
    let client = alpa_webull::shared();
    let resolution = client.resolution(symbol).await.map_err(map)?;
    if json {
        print_json(&resolution)?;
        return Ok(());
    }
    match (&resolution.instrument, resolution.is_ambiguous()) {
        (Some(instrument), _) => println!("{} -> {}", resolution.symbol, listing(instrument)),
        (None, true) => println!("{} is ambiguous:", resolution.symbol),
        (None, false) => println!("{}: no Webull listing", resolution.symbol),
    }
    if resolution.is_ambiguous() {
        for candidate in &resolution.candidates {
            println!("  {}", listing(candidate));
        }
        println!("Choose a listing by exchange; nothing was assumed.");
    }
    Ok(())
}

pub async fn search(query: &str, limit: usize, json: bool) -> Result<(), Error> {
    let client = alpa_webull::shared();
    let rows = client.search(query).await.map_err(map)?;
    let rows = rows.into_iter().take(limit).collect::<Vec<_>>();
    if json {
        print_json(&json!({ "query": query, "results": rows }))?;
        return Ok(());
    }
    if rows.is_empty() {
        println!("{query}: no Webull listings");
        return Ok(());
    }
    for row in &rows {
        println!("{}", listing(row));
    }
    Ok(())
}

/// One snapshot per resolved listing. Ambiguous or unknown symbols are named
/// in the output instead of being guessed.
pub async fn quote(symbols: &[String], json: bool) -> Result<(), Error> {
    let client = alpa_webull::shared();
    let mut instruments = Vec::new();
    let mut skipped = Vec::new();
    for symbol in symbols {
        let resolution = client.resolution(symbol).await.map_err(map)?;
        match resolution.instrument {
            Some(instrument) => instruments.push(instrument),
            None if resolution.is_ambiguous() => skipped.push(format!(
                "{}: ambiguous across {} listings; choose one with webull lookup",
                resolution.symbol,
                resolution.candidates.len()
            )),
            None => skipped.push(format!("{}: no Webull listing", resolution.symbol)),
        }
    }
    if instruments.is_empty() {
        // Keep one JSON shape even when every symbol was skipped, so a script
        // does not have to special-case an empty request.
        if json {
            print_json(&json!({
                "source": "",
                "fetched_at": serde_json::Value::Null,
                "quotes": [],
                "missing": [],
                "skipped": skipped,
            }))?;
            return Ok(());
        }
        for line in &skipped {
            println!("{line}");
        }
        return Ok(());
    }
    let batch = client.quotes(&instruments).await.map_err(map)?;
    if json {
        print_json(&json!({
            "source": batch.source,
            "fetched_at": batch.fetched_at,
            "quotes": batch.quotes,
            "missing": batch.missing,
            "skipped": skipped,
        }))?;
        return Ok(());
    }
    let now = Utc::now();
    println!(
        "{} · fetched {}",
        batch.source,
        batch.fetched_at.format("%Y-%m-%d %H:%M UTC")
    );
    for quote in &batch.quotes {
        let price = quote
            .price
            .map(|value| format!("${value:.2}"))
            .unwrap_or_else(|| "price unavailable".to_string());
        let change = quote
            .change_ratio
            .map(|value| format!("{:+.2}%", value * 100.0))
            .unwrap_or_default();
        let when = match quote.quote_at {
            Some(at) => format!(
                "last trade {} ({})",
                at.format("%Y-%m-%d %H:%M UTC"),
                age(at, now)
            ),
            None => "trade time not supplied".to_string(),
        };
        println!(
            "{:<6} {:>10} {:>8}  {}  {}",
            quote.symbol, price, change, quote.exchange, when
        );
    }
    if !batch.missing.is_empty() {
        println!("No snapshot for ticker ids {:?}", batch.missing);
    }
    for line in &skipped {
        println!("{line}");
    }
    Ok(())
}

/// Coarse age for a provider timestamp, so a closed-session snapshot is not
/// mistaken for a live one.
fn age(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let seconds = now.signed_duration_since(at).num_seconds().max(0);
    match seconds {
        s if s < 60 => "just now".to_string(),
        s if s < 3600 => format!("{}m ago", s / 60),
        s if s < 86_400 => format!("{}h ago", s / 3600),
        s => format!("{}d ago", s / 86_400),
    }
}

/// Verified daily or weekly guest history. Ambiguous symbols are refused rather
/// than resolved to one of several listings.
pub async fn bars(symbol: &str, interval: &str, limit: usize, json: bool) -> Result<(), Error> {
    let interval = match interval.trim().to_ascii_lowercase().as_str() {
        "day" | "daily" | "d" | "1day" => HistoryInterval::Daily,
        "week" | "weekly" | "w" | "1week" => HistoryInterval::Weekly,
        other => {
            return Err(Error::Config(format!(
                "unknown interval {other:?}; use day or week (the guest route returns one bar for intraday types)"
            )))
        }
    };
    let client = alpa_webull::shared();
    let resolution = client.resolution(symbol).await.map_err(map)?;
    let instrument = match resolution.instrument {
        Some(instrument) => instrument,
        None if resolution.is_ambiguous() => {
            return Err(Error::Config(format!(
                "{} is listed on {} equally preferred venues; choose one with webull lookup",
                resolution.symbol,
                resolution.candidates.len()
            )))
        }
        None => {
            return Err(Error::Config(format!(
                "Webull has no listing for {}",
                resolution.symbol
            )))
        }
    };
    let batch = client.history(&instrument, interval).await.map_err(map)?;
    if json {
        print_json(&json!({
            "source": batch.source,
            "fetched_at": batch.fetched_at,
            "symbol": instrument.symbol,
            "exchange": instrument.exchange,
            "interval": batch.interval,
            "timezone": batch.timezone,
            "has_more": batch.has_more,
            "count": batch.bars.len(),
            "bars": batch.bars,
        }))?;
        return Ok(());
    }
    println!(
        "{} · {} · {} bars · timezone {} · fetched {}",
        instrument.symbol,
        batch.source,
        batch.bars.len(),
        if batch.timezone.is_empty() {
            "unknown"
        } else {
            batch.timezone.as_str()
        },
        batch.fetched_at.format("%Y-%m-%d %H:%M UTC")
    );
    let start = batch.bars.len().saturating_sub(limit.max(1));
    for bar in &batch.bars[start..] {
        println!(
            "{}  {:>9} {:>9} {:>9} {:>9}  {}",
            bar.time.format("%Y-%m-%d"),
            bar.open,
            bar.high,
            bar.low,
            bar.close,
            bar.volume
        );
    }
    if batch.has_more {
        println!("The guest route reports more history than one page.");
    }
    Ok(())
}

fn listing(instrument: &Instrument) -> String {
    format!(
        "{}  {}  {}  {}  ({})",
        instrument.symbol,
        instrument.name,
        instrument.exchange,
        instrument.currency,
        instrument
            .security_type
            .as_deref()
            .unwrap_or("type unknown"),
    )
}

fn print_json(value: &impl serde::Serialize) -> Result<(), Error> {
    println!(
        "{}",
        serde_json::to_string_pretty(value).map_err(|error| Error::Config(error.to_string()))?
    );
    Ok(())
}

/// Run one `alpa webull` read behind the same opt-in switch the app uses.
///
/// A guest route is undocumented and unlicensed, so the CLI must not be a way
/// around `ALPA_WEBULL`. Each subcommand names the capability it needs.
pub async fn dispatch(command: WebullCommand, json: bool) -> Result<(), Error> {
    let capability = command.capability();
    if !crate::research::webull_capability(capability) {
        return Err(Error::Config(format!(
            "Webull is off for {capability}; set ALPA_WEBULL to include {capability}"
        )));
    }
    match command {
        WebullCommand::Lookup { symbol } => lookup(&symbol, json).await,
        WebullCommand::Search { query, limit } => search(&query, limit, json).await,
        WebullCommand::Quote { symbols } => quote(&symbols, json).await,
        WebullCommand::Bars {
            symbol,
            interval,
            limit,
        } => bars(&symbol, &interval, limit, json).await,
        WebullCommand::Screen {
            min_price,
            max_price,
            min_market_cap,
            max_market_cap,
            min_volume,
            limit,
            distribution,
        } => {
            let ranges = screen_request(
                min_price,
                max_price,
                min_market_cap,
                max_market_cap,
                min_volume,
            );
            screen(&ranges, limit, distribution.as_deref(), json).await
        }
        WebullCommand::Calendar { days } => calendar(days, json).await,
        WebullCommand::Splits { days } => splits(days, json).await,
        WebullCommand::Dividends { day } => dividends(day, json).await,
        WebullCommand::Movers { side, limit } => movers(&side, limit, json).await,
    }
}

#[cfg(test)]
mod screen_tests {
    use super::*;

    #[test]
    fn only_verified_filters_with_a_bound_are_sent() {
        let ranges = screen_request(
            Some(5.0),
            None,
            Some(1_000_000_000.0),
            Some(50_000_000_000.0),
            None,
        );
        assert_eq!(ranges.len(), 2);
        assert_eq!(ranges[0].filter, ScreenerFilter::Price);
        assert_eq!(ranges[0].min, Some(5.0));
        assert_eq!(ranges[0].max, None);
        assert_eq!(ranges[1].filter, ScreenerFilter::MarketValue);
        assert_eq!(ranges[1].max, Some(50_000_000_000.0));

        // No bounds at all means no filter rules; the region alone is not a
        // filter and is added by the client.
        assert!(screen_request(None, None, None, None, None).is_empty());
    }
}
