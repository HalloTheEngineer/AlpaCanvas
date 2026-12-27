//! Movers: the day's biggest gainers and losers, display only.
//!
//! The ranking comes from Alpaca's documented top-movers endpoint unless the
//! Webull guest capability is enabled, in which case it comes from Webull's
//! ranking. Either way the rows never feed quotes, alerts, scores, or
//! valuation, and activating one opens the symbol the provider ranked.

use super::AppState;
use alpa_webull::Instrument;
pub(crate) use alpa_webull::MoversSide;
use chrono::{DateTime, Utc};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The ranking moves with the session, so it is refetched on open, on a side
/// change, and when this long has passed.
pub(crate) const REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
pub(crate) const ROWS: usize = 50;

thread_local! {
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

/// Where a ranking came from. A surface that shows provider data names it, so
/// the panel reads its credit line from here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Alpaca,
    Webull,
}

impl Source {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::Alpaca => "Alpaca",
            Self::Webull => "Webull guest",
        }
    }

    pub(crate) const fn note(self) -> &'static str {
        match self {
            Self::Alpaca => "Alpaca top market movers. Alpaca resets the ranking at the market open, so before then it lists the previous session. Display only: these rows never change quotes, alerts, scores, or valuation.",
            Self::Webull => "Anonymous Webull daily ranking. Display only: these rows never change quotes, alerts, scores, or valuation.",
        }
    }
}

/// The source a request would use right now. The panel shows this while a
/// fetch is in flight, before any row has named its own provider.
pub(crate) fn source_now() -> Source {
    if crate::research::webull_capability("movers") {
        Source::Webull
    } else {
        Source::Alpaca
    }
}

/// One ranked row, normalised across providers.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MoverRow {
    pub symbol: String,
    pub name: String,
    pub exchange: String,
    /// The provider's listing id, when it names one. Alpaca ranks symbols, so
    /// nothing here is inferred from a lookup.
    pub listing: Option<u64>,
    pub price: Option<f64>,
    pub change_ratio: Option<f64>,
    pub volume: Option<f64>,
    pub trade_time: Option<DateTime<Utc>>,
}

/// A complete ranking answer, tagged with the provider that produced it.
pub(crate) struct RankingPage {
    pub source: Source,
    pub side: MoversSide,
    pub rows: Vec<MoverRow>,
    /// The provider's own "as of" stamp, when it has one.
    pub updated_at: Option<DateTime<Utc>>,
    pub fetched_at: DateTime<Utc>,
}

#[derive(Default)]
pub struct MoversState {
    /// The side the picker is asking for.
    pub side: MoversSide,
    /// The side the rows below actually came from. A failed switch leaves this
    /// naming the side still on screen, so old rows never read as the new one.
    pub rows_side: Option<MoversSide>,
    /// The provider the rows came from, so a switch of provider is visible.
    pub source: Option<Source>,
    pub rows: Vec<MoverRow>,
    /// The provider's own "as of" stamp for the ranking.
    pub updated_at: Option<DateTime<Utc>>,
    pub fetched_at: Option<DateTime<Utc>>,
    pub loading: bool,
    pub error: Option<String>,
    pub generation: u64,
}

impl MoversState {
    fn begin_request(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.loading = true;
        self.error = None;
        self.generation
    }

    /// Point the view at a side. Rows from the other side are dropped at once:
    /// they cannot stand in for the ranking that was asked for.
    fn select(&mut self, side: MoversSide) {
        self.side = side;
        if self.rows_side != Some(side) {
            self.rows.clear();
            self.rows_side = None;
            self.source = None;
            self.updated_at = None;
            self.fetched_at = None;
        }
    }
}

/// Re-render the open Movers tab after a background fetch.
pub(crate) fn refresh_open() {
    let refresh = REFRESH.with(|slot| slot.borrow().clone());
    if let Some(refresh) = refresh {
        refresh();
    }
}

pub(crate) fn set_refresh(refresh: Option<Rc<dyn Fn()>>) {
    REFRESH.with(|slot| *slot.borrow_mut() = refresh);
}

/// The listing a ranked row names, when the provider identified one.
pub(crate) fn instrument(row: &MoverRow) -> Option<Instrument> {
    let listing = row.listing?;
    Some(Instrument {
        ticker_id: listing,
        symbol: row.symbol.replace(' ', "."),
        name: row.name.clone(),
        exchange: row.exchange.clone(),
        region: "US".to_string(),
        currency: "USD".to_string(),
        security_type: None,
    })
}

/// Apply a ranking answer. A late answer for another side, or from a request
/// that has been superseded, is dropped.
fn apply(state: &mut MoversState, generation: u64, page: RankingPage) -> bool {
    if generation != state.generation {
        return false;
    }
    state.side = page.side;
    state.rows_side = Some(page.side);
    state.source = Some(page.source);
    state.rows = page.rows;
    state.updated_at = page.updated_at;
    state.fetched_at = Some(page.fetched_at);
    state.loading = false;
    state.error = None;
    true
}

fn apply_error(state: &mut MoversState, generation: u64, error: String) -> bool {
    if generation != state.generation {
        return false;
    }
    state.loading = false;
    state.error = Some(error);
    true
}

/// Fetch one side of the ranking in the background, from the first provider
/// that is enabled.
pub(crate) fn run(
    state: &Rc<RefCell<AppState>>,
    options: &alpa_client::ResolveOptions,
    side: MoversSide,
) {
    let source = source_now();
    let options = options.clone();
    let (monitor, names) = {
        let st = state.borrow();
        let names = st
            .assets
            .iter()
            .map(|asset| {
                (
                    asset.symbol.to_ascii_uppercase(),
                    (asset.name.clone(), asset.exchange.clone()),
                )
            })
            .collect::<HashMap<_, _>>();
        (st.network.clone(), names)
    };
    let generation = {
        let mut st = state.borrow_mut();
        st.movers.select(side);
        st.movers.begin_request()
    };
    refresh_open();
    let (tx, rx) = async_channel::bounded::<Result<RankingPage, String>>(1);
    std::thread::spawn(move || {
        let outcome =
            alpa_webull::runtime().block_on(fetch(source, side, &options, monitor, names));
        tx.send_blocking(outcome).ok();
    });
    let state = state.clone();
    gtk4::glib::spawn_future_local(async move {
        let outcome = rx
            .recv()
            .await
            .unwrap_or_else(|_| Err("movers worker stopped before returning data".to_string()));
        let applied = {
            let mut st = state.borrow_mut();
            let movers = &mut st.movers;
            match outcome {
                Ok(page) => apply(movers, generation, page),
                Err(error) => apply_error(movers, generation, error),
            }
        };
        if applied {
            refresh_open();
        }
    });
}

async fn fetch(
    source: Source,
    side: MoversSide,
    options: &alpa_client::ResolveOptions,
    monitor: std::sync::Arc<alpa_client::NetworkMonitor>,
    names: HashMap<String, (String, String)>,
) -> Result<RankingPage, String> {
    match source {
        Source::Webull => webull(side).await,
        Source::Alpaca => alpaca(side, options, monitor, &names).await,
    }
}

async fn webull(side: MoversSide) -> Result<RankingPage, String> {
    let page = alpa_webull::shared()
        .movers(side, ROWS)
        .await
        .map_err(|error| format!("Webull movers failed: {error}"))?;
    Ok(RankingPage {
        source: Source::Webull,
        side: page.side,
        rows: page
            .rows
            .into_iter()
            .map(|row| MoverRow {
                symbol: row.symbol,
                name: row.name,
                exchange: row.exchange,
                listing: Some(row.ticker_id),
                price: row.price,
                change_ratio: row.change_ratio,
                volume: row.volume,
                trade_time: row.trade_time,
            })
            .collect(),
        updated_at: page.updated_at,
        fetched_at: page.fetched_at,
    })
}

async fn alpaca(
    side: MoversSide,
    options: &alpa_client::ResolveOptions,
    monitor: std::sync::Arc<alpa_client::NetworkMonitor>,
    names: &HashMap<String, (String, String)>,
) -> Result<RankingPage, String> {
    let auth = alpa_client::Auth::resolve(options).map_err(|error| {
        let mut message = format!("Alpaca movers unavailable: {error}");
        if let Some(hint) = error.hint() {
            message.push_str(" — ");
            message.push_str(hint);
        }
        message
    })?;
    let client =
        alpa_client::AlpacaClient::with_network(auth, alpa_client::NetworkTap::new(&monitor))
            .map_err(|error| format!("Alpaca movers unavailable: {error}"))?;
    let movers = client
        .movers(ROWS as u32)
        .await
        .map_err(|error| format!("Alpaca movers failed: {error}"))?;
    let ranked = match side {
        MoversSide::Rise => movers.gainers,
        MoversSide::Fall => movers.losers,
    };
    let rows = ranked
        .into_iter()
        .map(|mover| {
            let symbol = mover.symbol.to_ascii_uppercase();
            // Alpaca ranks symbols; a name and venue come from the asset list
            // the app already holds, never from a second lookup.
            let (name, exchange) = names.get(&symbol).cloned().unwrap_or_default();
            MoverRow {
                symbol,
                name,
                exchange,
                listing: None,
                price: Some(mover.price),
                change_ratio: Some(mover.percent_change / 100.0),
                volume: None,
                trade_time: None,
            }
        })
        .collect();
    Ok(RankingPage {
        source: Source::Alpaca,
        side,
        rows,
        updated_at: None,
        fetched_at: Utc::now(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(symbol: &str, change_ratio: f64) -> MoverRow {
        MoverRow {
            symbol: symbol.to_string(),
            name: "Fixture".to_string(),
            exchange: "NASDAQ".to_string(),
            listing: Some(913_256_135),
            price: Some(10.0),
            change_ratio: Some(change_ratio),
            volume: None,
            trade_time: None,
        }
    }

    fn page(side: MoversSide, rows: Vec<MoverRow>) -> RankingPage {
        RankingPage {
            source: Source::Webull,
            side,
            rows,
            updated_at: None,
            fetched_at: Utc::now(),
        }
    }

    #[test]
    fn a_ranking_replaces_the_previous_one() {
        let mut state = MoversState::default();
        let first = state.begin_request();
        assert!(apply(
            &mut state,
            first,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.rows_side, Some(MoversSide::Rise));
        assert_eq!(state.source, Some(Source::Webull));
        assert!(!state.loading);

        state.select(MoversSide::Fall);
        // Rows of the other side never stand in for the new selection.
        assert!(state.rows.is_empty());
        assert_eq!(state.rows_side, None);
        assert_eq!(state.source, None);

        let second = state.begin_request();
        assert!(apply(
            &mut state,
            second,
            page(MoversSide::Fall, vec![row("BBB", -1.0)])
        ));
        assert_eq!(state.side, MoversSide::Fall);
        assert_eq!(state.rows[0].symbol, "BBB");
        assert_eq!(state.rows_side, Some(MoversSide::Fall));
    }

    #[test]
    fn a_failed_switch_shows_no_rows_of_the_previous_side() {
        let mut state = MoversState::default();
        let generation = state.begin_request();
        assert!(apply(
            &mut state,
            generation,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));

        state.select(MoversSide::Fall);
        let generation = state.begin_request();
        assert!(apply_error(&mut state, generation, "HTTP 500".to_string()));
        assert!(state.rows.is_empty());
        assert_eq!(state.rows_side, None);
        assert_eq!(state.source, None);
        assert_eq!(state.side, MoversSide::Fall);
        assert_eq!(state.error.as_deref(), Some("HTTP 500"));
    }

    #[test]
    fn a_failed_refresh_keeps_the_rows_of_the_same_side() {
        let mut state = MoversState::default();
        let generation = state.begin_request();
        assert!(apply(
            &mut state,
            generation,
            page(MoversSide::Fall, vec![row("BBB", -1.0)])
        ));

        state.select(MoversSide::Fall);
        let generation = state.begin_request();
        assert!(apply_error(&mut state, generation, "HTTP 500".to_string()));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.rows_side, Some(MoversSide::Fall));
        assert_eq!(state.source, Some(Source::Webull));
    }

    #[test]
    fn a_late_answer_cannot_replace_a_newer_request() {
        let mut state = MoversState::default();
        let old = state.begin_request();
        let new = state.begin_request();
        assert!(!apply(
            &mut state,
            old,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));
        assert!(state.rows.is_empty());
        assert!(state.loading);
        assert!(apply(&mut state, new, page(MoversSide::Rise, Vec::new())));
        assert!(!state.loading);
    }

    #[test]
    fn a_failed_answer_keeps_the_rows_and_reports_the_failure() {
        let mut state = MoversState::default();
        let generation = state.begin_request();
        assert!(apply(
            &mut state,
            generation,
            page(MoversSide::Rise, vec![row("AAA", 1.0)])
        ));
        let generation = state.begin_request();
        assert!(apply_error(&mut state, generation, "HTTP 500".to_string()));
        assert_eq!(state.rows.len(), 1);
        assert_eq!(state.error.as_deref(), Some("HTTP 500"));
        assert!(!state.loading);
    }

    #[test]
    fn a_share_class_is_chartable() {
        let listing = instrument(&row("BRK B", 1.0)).expect("listing");
        assert_eq!(listing.symbol, "BRK.B");
        assert_eq!(listing.ticker_id, 913_256_135);
        assert_eq!(listing.exchange, "NASDAQ");
    }

    #[test]
    fn a_row_without_a_listing_has_no_instrument() {
        // Alpaca ranks a symbol, not a venue, so no listing is invented.
        let mut alpaca = row("AAPL", 1.0);
        alpaca.listing = None;
        assert!(instrument(&alpaca).is_none());
    }

    #[test]
    fn every_source_credits_itself() {
        assert!(Source::Alpaca.note().contains("Alpaca"));
        assert!(Source::Webull.note().contains("Webull"));
    }
}
