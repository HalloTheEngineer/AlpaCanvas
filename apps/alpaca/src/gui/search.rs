//! Asset search models, local ranking, and shared symbol activation.

use crate::gui::app::WatchRows;
use crate::gui::state as ui_state;
use crate::gui::{AppState, WatchListUi};
use alpa_client::ResolveOptions;
use alpa_domain::Asset;
use gtk4::{DrawingArea, Label};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::watchlist::{activate_symbol, watchlist_union};

pub(crate) const SEARCH_RESULT_LIMIT: usize = 50;
pub(crate) const SYMBOL_CATALOG: &[&str] = &[
    "AAPL", "MSFT", "NVDA", "AMZN", "GOOGL", "GOOG", "META", "TSLA", "AMD", "NFLX", "AVGO", "ORCL",
    "CRM", "ADBE", "COST", "JPM", "BAC", "GS", "V", "MA", "XOM", "CVX", "UNH", "LLY", "JNJ", "PFE",
    "KO", "PEP", "WMT", "DIS", "BA", "CAT", "GE", "F", "GM", "PLTR", "COIN", "MSTR", "SOFI",
    "HOOD", "RIVN", "LCID", "UBER", "LYFT", "SHOP", "PYPL", "INTC", "MU", "QCOM", "TSM", "ASML",
    "ARM", "SMCI", "SPY", "QQQ", "DIA", "IWM", "VTI", "VOO", "ARKK", "GLD", "SLV", "TLT", "USO",
    "XLE", "XLF", "XLK", "BTC/USD", "ETH/USD",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SearchCategory {
    All,
    Stocks,
    Funds,
    Crypto,
}

impl SearchCategory {
    pub(crate) const ALL: [Self; 4] = [Self::All, Self::Stocks, Self::Funds, Self::Crypto];

    pub(crate) fn as_id(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Stocks => "stocks",
            Self::Funds => "funds",
            Self::Crypto => "crypto",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Stocks => "Stocks",
            Self::Funds => "Funds",
            Self::Crypto => "Crypto",
        }
    }

    pub(crate) fn badge(self) -> &'static str {
        match self {
            Self::All => "ALL",
            Self::Stocks => "STOCK",
            Self::Funds => "FUND",
            Self::Crypto => "CRYPTO",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.as_id() == value.trim().to_ascii_lowercase())
    }

    pub(crate) fn from_kind(kind: &str) -> Option<Self> {
        match kind.to_ascii_lowercase().as_str() {
            "stock" | "dr" => Some(Self::Stocks),
            "fund" => Some(Self::Funds),
            "crypto" | "spot" => Some(Self::Crypto),
            _ => None,
        }
    }

    pub(crate) fn matches(self, hit: &SearchHit) -> bool {
        self == Self::All || self == hit.category
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SearchHit {
    /// Provider-neutral symbol used for chart activation and deduplication.
    pub(crate) symbol: String,
    /// Ticker shown in the result row, without repeating the exchange badge.
    pub(crate) ticker: String,
    pub(crate) name: String,
    pub(crate) category: SearchCategory,
    pub(crate) exchange: String,
    pub(crate) provider: String,
    /// The exact Webull listing this row came from, if any. Carried on the row
    /// so activating it cannot pick up a listing another search observed.
    pub(crate) webull: Option<alpa_webull::Instrument>,
}

pub(crate) fn completion_display(symbol: &str, name: &str) -> String {
    let name = name.trim();
    if name.is_empty() {
        symbol.to_string()
    } else {
        format!("{symbol}  ·  {name}")
    }
}

#[derive(Clone)]
pub(crate) struct SearchActivation {
    pub(crate) state: Rc<RefCell<AppState>>,
    pub(crate) symbol_label: Label,
    pub(crate) chart: DrawingArea,
    pub(crate) ensure_chart: Rc<dyn Fn()>,
    pub(crate) watches: Rc<RefCell<HashMap<u64, WatchListUi>>>,
    pub(crate) rows: WatchRows,
    pub(crate) options: ResolveOptions,
}

impl SearchActivation {
    pub(crate) fn activate(&self, symbol: &str) {
        activate_symbol(
            symbol,
            &self.state,
            &self.symbol_label,
            &self.chart,
            &self.ensure_chart,
            &self.watches,
            &self.rows,
            &self.options,
        );
    }

    pub(crate) fn activate_new_tab(&self, symbol: &str) {
        super::watchlist_rows::activate_symbol_in_new_tab(symbol, &self.watches, &self.rows);
    }
}

fn chart_destination(symbol: &str) -> String {
    let upper = symbol.to_ascii_uppercase();
    match upper.split_once(':') {
        Some(("CRYPTO", ticker)) => {
            if let Some(base) = ticker.strip_suffix("USD") {
                if !base.is_empty() && !base.ends_with('T') {
                    return format!("{base}/USD");
                }
            }
            upper
        }
        Some(("NASDAQ" | "NYSE" | "AMEX" | "ARCA" | "NYSE ARCA" | "BATS" | "CBOE", ticker)) => {
            ticker.to_string()
        }
        _ => upper,
    }
}

fn inferred_category(symbol: &str) -> SearchCategory {
    let upper = symbol.to_ascii_uppercase();
    if symbol.contains('/') || upper.starts_with("CRYPTO:") {
        SearchCategory::Crypto
    } else {
        SearchCategory::Stocks
    }
}

fn asset_category(asset: &Asset) -> SearchCategory {
    match asset.asset_class.as_str() {
        "crypto" => SearchCategory::Crypto,
        "us_equity" => SearchCategory::Stocks,
        _ => inferred_category(&asset.symbol),
    }
}

pub(crate) fn search_hits_filtered(
    query: &str,
    assets: &[Asset],
    watchlists: &[ui_state::Watchlist],
    category: SearchCategory,
    limit: usize,
) -> Vec<SearchHit> {
    let query = query.trim();
    if query.is_empty() || limit == 0 {
        return Vec::new();
    }
    let needle = query.to_ascii_lowercase();
    let watch_symbols = watchlist_union(watchlists);
    let mut candidates: Vec<(SearchHit, bool)> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut push = |hit: SearchHit, in_watchlist: bool, candidates: &mut Vec<(SearchHit, bool)>| {
        if seen.insert(chart_destination(&hit.symbol)) {
            candidates.push((hit, in_watchlist));
        }
    };
    for symbol in &watch_symbols {
        if let Some(asset) = assets
            .iter()
            .find(|asset| chart_destination(&asset.symbol) == chart_destination(symbol))
        {
            if !asset.tradable || !matches!(asset.asset_class.as_str(), "us_equity" | "crypto") {
                continue;
            }
            push(
                SearchHit {
                    symbol: asset.symbol.clone(),
                    ticker: asset.symbol.clone(),
                    name: asset.name.clone(),
                    category: asset_category(asset),
                    exchange: asset.exchange.clone(),
                    provider: "Alpaca".to_string(),
                    webull: None,
                },
                true,
                &mut candidates,
            );
        } else {
            push(
                SearchHit {
                    symbol: symbol.clone(),
                    ticker: symbol.clone(),
                    name: String::new(),
                    category: inferred_category(symbol),
                    exchange: String::new(),
                    provider: "Watchlist".to_string(),
                    webull: None,
                },
                true,
                &mut candidates,
            );
        }
    }
    if assets.is_empty() {
        for symbol in SYMBOL_CATALOG {
            push(
                SearchHit {
                    symbol: (*symbol).to_string(),
                    ticker: (*symbol).to_string(),
                    name: String::new(),
                    category: inferred_category(symbol),
                    exchange: String::new(),
                    provider: "Built-in".to_string(),
                    webull: None,
                },
                false,
                &mut candidates,
            );
        }
    } else {
        for asset in assets.iter().filter(|asset| {
            asset.tradable && matches!(asset.asset_class.as_str(), "us_equity" | "crypto")
        }) {
            push(
                SearchHit {
                    symbol: asset.symbol.clone(),
                    ticker: asset.symbol.clone(),
                    name: asset.name.clone(),
                    category: asset_category(asset),
                    exchange: asset.exchange.clone(),
                    provider: "Alpaca".to_string(),
                    webull: None,
                },
                false,
                &mut candidates,
            );
        }
    }

    let mut buckets: [Vec<SearchHit>; 5] = std::array::from_fn(|_| Vec::new());
    for (hit, in_watchlist) in candidates {
        if !category.matches(&hit) {
            continue;
        }
        let symbol_lower = hit.symbol.to_ascii_lowercase();
        let name_lower = hit.name.to_ascii_lowercase();
        let bucket =
            if in_watchlist && (symbol_lower.contains(&needle) || name_lower.contains(&needle)) {
                0
            } else if symbol_lower.starts_with(&needle) {
                1
            } else if name_lower.starts_with(&needle) {
                2
            } else if symbol_lower.contains(&needle) {
                3
            } else if name_lower.contains(&needle) {
                4
            } else {
                continue;
            };
        buckets[bucket].push(hit);
    }
    let mut output = Vec::new();
    for mut bucket in buckets {
        bucket.sort_by(|left, right| left.symbol.cmp(&right.symbol));
        output.extend(bucket);
        if output.len() >= limit {
            break;
        }
    }
    output.truncate(limit);
    output
}

/// Append provider hits that the local list does not already contain. Local
/// results keep their ranking so typing is never reordered by a slow request.
pub(crate) fn merge_hits(local: &[SearchHit], extra: Vec<SearchHit>) -> Vec<SearchHit> {
    let mut seen = local
        .iter()
        .map(|hit| chart_destination(&hit.symbol))
        .collect::<HashSet<_>>();
    let mut merged = local.to_vec();
    for hit in extra {
        if merged.len() >= SEARCH_RESULT_LIMIT {
            break;
        }
        if seen.insert(chart_destination(&hit.symbol)) {
            merged.push(hit);
        }
    }
    merged
}

#[cfg(test)]
pub(crate) fn search_hits(
    query: &str,
    assets: &[Asset],
    watchlists: &[ui_state::Watchlist],
) -> Vec<SearchHit> {
    search_hits_filtered(query, assets, watchlists, SearchCategory::All, 8)
}

#[cfg(test)]
mod tests;
