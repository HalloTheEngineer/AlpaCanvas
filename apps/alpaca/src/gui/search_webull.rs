//! Asynchronous Webull guest listing search, independent of GTK widgets.
//!
//! The search augments the local asset list with exact listings and their
//! exchange, currency, and security type. Only U.S. listings are offered,
//! because selecting a result opens a chart that other providers must know.

use super::search::{SearchCategory, SearchHit, SEARCH_RESULT_LIMIT};
use alpa_webull::{Instrument, WebullClient};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Listings the user chose, keyed by uppercase symbol. The result row itself
/// carries its listing, so this map only answers later requests that have no
/// row left, such as a snapshot refresh or a chart reload.
static SELECTED: OnceLock<Mutex<HashMap<String, Instrument>>> = OnceLock::new();

fn selected_listings() -> &'static Mutex<HashMap<String, Instrument>> {
    SELECTED.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Remember the exact listing behind the row the user activated. Nothing is
/// recorded before a selection, so a result that merely appeared in a list can
/// never become authoritative for quotes or charts.
pub(crate) fn remember(instrument: &Instrument) -> bool {
    let symbol = instrument.symbol.trim().to_ascii_uppercase();
    if symbol.is_empty() {
        return false;
    }
    selected_listings()
        .lock()
        .map(|mut selected| {
            selected.insert(symbol, instrument.clone());
        })
        .is_ok()
}

/// The listing a user selected, if any. Searches do not populate this.
pub(crate) fn listing_for(symbol: &str) -> Option<Instrument> {
    selected_listings()
        .lock()
        .ok()?
        .get(&symbol.trim().to_ascii_uppercase())
        .cloned()
}

/// One provider search on a worker thread; the modal owns debounce and
/// generation checks, so a stale response is discarded before rendering.
pub(crate) fn schedule(
    query: String,
    category: SearchCategory,
) -> async_channel::Receiver<Vec<SearchHit>> {
    let (tx, rx) = async_channel::bounded::<Vec<SearchHit>>(1);
    std::thread::spawn(move || {
        let rows = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| error.to_string())
            .and_then(|runtime| {
                runtime
                    .block_on(WebullClient::discover().search(&query))
                    .map_err(|error| error.to_string())
            });
        let hits = rows
            .map(|rows| {
                tracing::debug!(rows = rows.len(), "webull rows fetched");
                to_hits(rows, category)
            })
            .unwrap_or_else(|error| {
                tracing::debug!(%error, "Webull search failed");
                Vec::new()
            });
        let _ = tx.send_blocking(hits);
    });
    rx
}

fn to_hits(rows: Vec<Instrument>, category: SearchCategory) -> Vec<SearchHit> {
    let mut output = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for row in rows {
        if row.region != "US" || row.symbol.is_empty() {
            continue;
        }
        let Some(hit_category) = category_of(&row) else {
            continue;
        };
        if category != SearchCategory::All && category != hit_category {
            continue;
        }
        if !seen.insert(row.symbol.to_ascii_uppercase()) {
            continue;
        }
        output.push(SearchHit {
            symbol: row.symbol.clone(),
            ticker: row.symbol.clone(),
            name: row.name.clone(),
            category: hit_category,
            exchange: row.exchange.clone(),
            provider: "Webull".to_string(),
            webull: Some(row),
        });
        if output.len() >= SEARCH_RESULT_LIMIT {
            break;
        }
    }
    output
}

/// Webull labels rows as stock, etf, or similar; anything unrecognized is
/// skipped rather than guessed into the wrong filter.
fn category_of(row: &Instrument) -> Option<SearchCategory> {
    match row.security_type.as_deref()?.to_ascii_lowercase().as_str() {
        "stock" | "adr" | "adrc" => Some(SearchCategory::Stocks),
        "etf" => Some(SearchCategory::Funds),
        "crypto" => Some(SearchCategory::Crypto),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instrument(symbol: &str, exchange: &str, region: &str, kind: &str) -> Instrument {
        Instrument {
            ticker_id: 1,
            symbol: symbol.to_string(),
            name: "Example".to_string(),
            exchange: exchange.to_string(),
            region: region.to_string(),
            currency: "USD".to_string(),
            security_type: Some(kind.to_string()),
        }
    }

    #[test]
    fn us_listings_become_hits_with_exchange_and_type() {
        let hits = to_hits(
            vec![
                instrument("AAOI", "NASDAQ", "US", "stock"),
                instrument("SPY", "NYSE ARCA", "US", "etf"),
            ],
            SearchCategory::All,
        );
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].provider, "Webull");
        assert_eq!(hits[0].exchange, "NASDAQ");
        assert_eq!(hits[0].category, SearchCategory::Stocks);
        assert_eq!(hits[1].category, SearchCategory::Funds);
    }

    #[test]
    fn only_a_selection_makes_a_listing_authoritative() {
        let hits = to_hits(
            vec![instrument("SELT", "NASDAQ", "US", "stock")],
            SearchCategory::All,
        );
        assert_eq!(hits.len(), 1);
        // A search result alone does not claim the symbol.
        assert!(listing_for("SELT").is_none());
        let exact = hits[0].webull.as_ref().expect("row listing");
        assert!(remember(exact));
        let listing = listing_for("SELT").expect("selected listing");
        assert_eq!(listing.symbol, "SELT");
        assert_eq!(listing.exchange, "NASDAQ");
        assert_eq!(listing.ticker_id, exact.ticker_id);
    }

    #[test]
    fn a_local_row_cannot_promote_a_listing_it_does_not_carry() {
        // A later search cannot lend a listing to a row that came from the
        // local asset list.
        let _ = to_hits(
            vec![instrument("MSFT", "NASDAQ", "US", "stock")],
            SearchCategory::All,
        );
        let local = SearchHit {
            symbol: "MSFT".to_string(),
            ticker: "MSFT".to_string(),
            name: "Microsoft".to_string(),
            category: SearchCategory::Stocks,
            exchange: "NASDAQ".to_string(),
            provider: "Alpaca".to_string(),
            webull: None,
        };
        assert!(local.webull.is_none());
        assert!(listing_for("MSFT").is_none());
    }

    #[test]
    fn foreign_and_unknown_listings_are_not_offered() {
        let hits = to_hits(
            vec![
                instrument("06082", "HKEX", "HK", "stock"),
                instrument("WEIRD", "NASDAQ", "US", "warrant"),
            ],
            SearchCategory::All,
        );
        assert!(hits.is_empty());
    }

    #[test]
    fn the_category_filter_applies_before_rendering() {
        let rows = vec![
            instrument("AAOI", "NASDAQ", "US", "stock"),
            instrument("SPY", "NYSE ARCA", "US", "etf"),
        ];
        let funds = to_hits(rows, SearchCategory::Funds);
        assert_eq!(funds.len(), 1);
        assert_eq!(funds[0].symbol, "SPY");
    }
}
