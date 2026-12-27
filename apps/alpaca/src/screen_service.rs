//! Local screener workflow shared by the terminal and GTK shell.

use alpa_client::{AlpacaClient, BarsCache, NetworkTap, ResolveOptions};
use alpa_domain::{
    Feed, FilterOp, FundamentalsMap, FundamentalsSource, ScreenField, ScreenProvider, ScreenQuery,
    ScreenResult, ScreenRow, ScreenValue,
};
use alpa_screener::LocalError;
use alpa_webull::{
    Instrument, ScreenerBucket, ScreenerFilter, ScreenerRange, ScreenerRow, WebullClient,
};
use std::time::Instant;

pub(crate) struct LocalOutcome {
    pub result: ScreenResult,
    pub universe: usize,
    pub notices: Vec<String>,
}

pub(crate) struct WebullRows {
    pub result: ScreenResult,
    /// Loaded rows versus the provider's match count, plus the fetch time.
    pub notice: String,
}

/// How the matches are spread across one filter, with the scope stated. A
/// failure here never removes the rows: the view keeps the error instead.
#[derive(Clone, Debug)]
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) struct DistributionView {
    pub filter: ScreenerFilter,
    pub total: u64,
    pub buckets: Vec<ScreenerBucket>,
    pub error: Option<String>,
}

/// Map the screener's filters onto the verified Webull rules. Only price,
/// market capitalization, and volume are accepted; the query is validated
/// before a run, so an unsupported field is skipped rather than sent as a rule
/// the guest route would ignore without saying so.
pub(crate) fn webull_ranges(filters: &[alpa_domain::ScreenFilter]) -> Vec<ScreenerRange> {
    filters
        .iter()
        .filter_map(|filter| {
            let kind = match filter.field {
                ScreenField::Price => ScreenerFilter::Price,
                ScreenField::MarketCap => ScreenerFilter::MarketValue,
                ScreenField::Volume => ScreenerFilter::Volume,
                _ => return None,
            };
            let (min, max) = match (filter.op, &filter.value) {
                (FilterOp::Greater, ScreenValue::Number(value)) => (Some(*value), None),
                (FilterOp::Less, ScreenValue::Number(value)) => (None, Some(*value)),
                (FilterOp::Between, ScreenValue::Range([low, high])) => (Some(*low), Some(*high)),
                _ => return None,
            };
            Some(ScreenerRange {
                filter: kind,
                min,
                max,
            })
        })
        .collect()
}

/// The listing a mapped row names, rebuilt from the row itself. A row from
/// another provider carries no listing id and yields nothing.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) fn instrument_for(row: &ScreenRow) -> Option<Instrument> {
    Some(Instrument {
        ticker_id: row.provider_id?,
        symbol: row.symbol.clone(),
        name: row.name.clone(),
        exchange: row.provider_exchange.clone().unwrap_or_default(),
        region: "US".to_string(),
        currency: "USD".to_string(),
        security_type: None,
    })
}

/// One Webull row as a screener row. Webull reports the change as a fraction;
/// the screener column is in percent. The listing id and exchange travel with
/// the row, so the listing cannot be lost by a later scan.
pub(crate) fn webull_row(row: ScreenerRow) -> ScreenRow {
    ScreenRow {
        // Webull writes share classes with a space ("BRK B"); the rest of the
        // app charts them dotted, and a spaced symbol is not chartable at all.
        symbol: row.symbol.replace(' ', "."),
        name: row.name,
        price: row.price,
        change: row.change_ratio.map(|value| value * 100.0),
        volume: row.volume,
        market_cap: row.market_value,
        provider_id: Some(row.ticker_id),
        provider_exchange: Some(row.exchange),
        ..ScreenRow::default()
    }
}

/// The anonymous Webull screener: filtered rows plus its match count. The
/// guest route answers from the top of the sorted result, so only the first
/// `limit` rows exist and no page cursor is offered. The histogram is a
/// separate request, so a slow distribution never holds back the rows.
pub(crate) async fn run_webull(query: &ScreenQuery) -> Result<WebullRows, String> {
    let client = WebullClient::discover();
    let page = client
        .screen(&webull_ranges(&query.filters), query.limit)
        .await
        .map_err(|error| format!("Webull screener failed: {error}"))?;
    let rows = page.rows.into_iter().map(webull_row).collect::<Vec<_>>();
    let shown = rows.len();
    let total = page.total as usize;
    Ok(WebullRows {
        result: ScreenResult {
            total,
            rows,
            provider: ScreenProvider::Webull,
        },
        notice: format!(
            "loaded {shown} of {total} matches · sorted by market capitalization · fetched {} UTC",
            page.fetched_at.format("%H:%M")
        ),
    })
}

/// The histogram for one filter. A failure is reported in the view instead of
/// as a scan error, so rows already on screen stay usable.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
pub(crate) async fn webull_distribution(
    query: &ScreenQuery,
    filter: ScreenerFilter,
) -> DistributionView {
    let client = WebullClient::discover();
    match client
        .screen_distribution(filter, &webull_ranges(&query.filters))
        .await
    {
        Ok(buckets) => DistributionView {
            filter,
            total: buckets.iter().map(|bucket| bucket.count).sum(),
            buckets,
            error: None,
        },
        Err(error) => DistributionView {
            filter,
            total: 0,
            buckets: Vec::new(),
            error: Some(error.to_string()),
        },
    }
}

pub(crate) async fn run_local(
    client: &AlpacaClient,
    query: &ScreenQuery,
    base_symbols: &[String],
    feed: Feed,
    source: FundamentalsSource,
    options: &ResolveOptions,
    tap: &NetworkTap,
) -> Result<LocalOutcome, LocalError> {
    let cache = BarsCache::discover();
    let (scan, notice) = if source.is_enabled() && query.uses_fundamentals() {
        // Fundamental filters and sorts need values before choosing the page.
        let universe = alpa_screener::build_local_universe(client, base_symbols).await?;
        let (map, notice) = fetch_fundamentals(tap, source, &universe.symbols, options).await;
        let scan =
            alpa_screener::scan_universe(client, query, &universe, feed, &map, true, Some(&cache))
                .await?;
        (scan, notice)
    } else {
        let mut scan = alpa_screener::scan(
            client,
            query,
            base_symbols,
            feed,
            &FundamentalsMap::new(),
            Some(&cache),
        )
        .await?;
        let mut notice = None;
        if source.is_enabled() && !scan.result.rows.is_empty() {
            // Bar-only criteria can pick the page before enriching its rows.
            let symbols = scan
                .result
                .rows
                .iter()
                .map(|row| row.symbol.clone())
                .collect::<Vec<_>>();
            let (map, warning) = fetch_fundamentals(tap, source, &symbols, options).await;
            notice = warning;
            alpa_screener::merge_scan_fundamentals(&mut scan.result, &map);
        }
        (scan, notice)
    };
    Ok(LocalOutcome {
        result: scan.result,
        universe: scan.universe,
        notices: scan.notice.into_iter().chain(notice).collect(),
    })
}

const FINNHUB_URL: &str = "https://finnhub.io/api/v1";

/// Fetch optional fundamentals for a local scan. A failure is reported as a
/// notice so the scan still returns bar-derived rows without fundamentals.
async fn fetch_fundamentals(
    tap: &NetworkTap,
    source: FundamentalsSource,
    symbols: &[String],
    options: &ResolveOptions,
) -> (FundamentalsMap, Option<String>) {
    if !source.is_enabled() || symbols.is_empty() {
        return (FundamentalsMap::new(), None);
    }
    let (network, method, url) = if source == FundamentalsSource::Finnhub {
        (alpa_client::NetworkSource::FinnhubHttp, "GET", FINNHUB_URL)
    } else {
        (
            alpa_client::NetworkSource::TradingViewHttp,
            "POST",
            alpa_tradingview::SCANNER_URL,
        )
    };
    let started = Instant::now();
    tap.http_request(network, method, url, 1);
    match crate::fundamentals::fetch(source, symbols, options).await {
        Ok(map) => {
            tap.http_response_meta(
                network,
                method,
                url,
                200,
                started.elapsed().as_millis() as u64,
                0,
                1,
                Some(format!("fundamentals for {} symbols", map.len())),
                false,
            );
            if map.is_empty() {
                (
                    map,
                    Some("fundamentals source returned nothing".to_string()),
                )
            } else {
                (map, None)
            }
        }
        Err(error) => {
            tap.http_error(
                network,
                method,
                url,
                1,
                started.elapsed().as_millis() as u64,
                &error,
            );
            (
                FundamentalsMap::new(),
                Some(format!("fundamentals unavailable: {error}")),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_domain::ScreenFilter;

    #[test]
    fn webull_filters_map_to_the_verified_rules_only() {
        let filters = vec![
            ScreenFilter {
                field: ScreenField::Price,
                op: FilterOp::Between,
                value: ScreenValue::Range([10.0, 50.0]),
            },
            ScreenFilter {
                field: ScreenField::MarketCap,
                op: FilterOp::Greater,
                value: ScreenValue::Number(1_000_000_000.0),
            },
            ScreenFilter {
                field: ScreenField::Volume,
                op: FilterOp::Less,
                value: ScreenValue::Number(5_000_000.0),
            },
            // P/E is not a Webull rule; validation rejects it before a run and
            // the mapper must never send it as an ignored rule id.
            ScreenFilter {
                field: ScreenField::Pe,
                op: FilterOp::Less,
                value: ScreenValue::Number(30.0),
            },
        ];
        let ranges = webull_ranges(&filters);
        assert_eq!(ranges.len(), 3);
        assert_eq!(ranges[0].filter, ScreenerFilter::Price);
        assert_eq!(ranges[0].min, Some(10.0));
        assert_eq!(ranges[0].max, Some(50.0));
        assert_eq!(ranges[1].filter, ScreenerFilter::MarketValue);
        assert_eq!(ranges[1].min, Some(1_000_000_000.0));
        assert_eq!(ranges[1].max, None);
        assert_eq!(ranges[2].filter, ScreenerFilter::Volume);
        assert_eq!(ranges[2].min, None);
        assert_eq!(ranges[2].max, Some(5_000_000.0));
        // A filter with no range value is not a rule.
        let text = ScreenFilter {
            field: ScreenField::Volume,
            op: FilterOp::Equals,
            value: ScreenValue::Text("high".to_string()),
        };
        assert!(webull_ranges(&[text]).is_empty());
    }

    #[test]
    fn a_webull_row_becomes_a_screener_row_in_percent() {
        let row = webull_row(ScreenerRow {
            symbol: "AAPL".to_string(),
            name: "Apple Inc".to_string(),
            exchange: "NASDAQ".to_string(),
            ticker_id: 913_256_135,
            price: Some(273.10),
            change_ratio: Some(0.0082),
            market_value: Some(5_023_339_351_940.0),
            volume: Some(52_710_000.0),
        });
        assert_eq!(row.symbol, "AAPL");
        assert_eq!(row.name, "Apple Inc");
        assert_eq!(row.price, Some(273.10));
        // The screener column is percent, Webull reports a fraction.
        assert!((row.change.unwrap() - 0.82).abs() < 1e-9);
        assert_eq!(row.market_cap, Some(5_023_339_351_940.0));
        assert_eq!(row.volume, Some(52_710_000.0));
        assert!(row.pe.is_none());
        assert_eq!(row.provider_id, Some(913_256_135));
        assert_eq!(row.provider_exchange.as_deref(), Some("NASDAQ"));
    }

    #[test]
    fn a_share_class_row_is_chartable() {
        let row = webull_row(ScreenerRow {
            symbol: "BRK B".to_string(),
            name: "Berkshire Hathaway Inc".to_string(),
            exchange: "NYSE".to_string(),
            ticker_id: 916_040_668,
            price: Some(500.0),
            change_ratio: None,
            market_value: None,
            volume: None,
        });
        assert_eq!(row.symbol, "BRK.B");
        assert!(row.chartable());
        // The listing id still names Webull's own ticker.
        assert_eq!(row.provider_id, Some(916_040_668));
    }

    #[test]
    fn a_webull_row_names_its_exact_listing() {
        let row = webull_row(ScreenerRow {
            symbol: "BRK B".to_string(),
            name: "Berkshire Hathaway Inc".to_string(),
            exchange: "NYSE".to_string(),
            ticker_id: 916_040_668,
            price: Some(500.0),
            change_ratio: None,
            market_value: None,
            volume: None,
        });
        // The listing is rebuilt from the row, so it survives later scans and
        // does not depend on a session cache.
        let instrument = instrument_for(&row).expect("listing");
        assert_eq!(instrument.ticker_id, 916_040_668);
        assert_eq!(instrument.symbol, "BRK.B");
        assert_eq!(instrument.exchange, "NYSE");
        assert_eq!(instrument.currency, "USD");
        assert_eq!(instrument.region, "US");
        // A row from another provider has no listing to select.
        assert!(instrument_for(&ScreenRow::default()).is_none());
    }
}
