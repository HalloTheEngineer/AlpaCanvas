//! News read state, scope selection, and client-side filters.

use super::AppState;
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::{NewsArticle, NewsSource};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

const MAX_READ_IDS: usize = 1_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewsScope {
    #[default]
    Selected,
    Watchlist,
}

impl NewsScope {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Selected => "Selected symbol",
            Self::Watchlist => "Watchlist symbols",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NewsProviderFilter {
    #[default]
    All,
    Alpaca,
    TradingView,
}

impl NewsProviderFilter {
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All sources",
            Self::Alpaca => "Alpaca",
            Self::TradingView => "TradingView",
        }
    }

    pub const fn allows(self, source: NewsSource) -> bool {
        match self {
            Self::All => true,
            Self::Alpaca => matches!(source, NewsSource::Alpaca),
            Self::TradingView => matches!(source, NewsSource::TradingView),
        }
    }
}

/// Apply a news update to shared state and refresh the open dialog.
pub(crate) fn apply_update(
    state: &std::rc::Rc<std::cell::RefCell<AppState>>,
    articles: Vec<NewsArticle>,
    errors: Vec<String>,
    at: chrono::DateTime<chrono::Utc>,
) {
    {
        let mut state = state.borrow_mut();
        state.news = articles;
        state.news_errors = errors;
        state.news_loading = false;
        state.news_updated = Some(at);
    }
    super::news_ui::refresh_open();
}

/// Symbols to request for the chosen scope. The selected symbol comes first
/// so TradingView's limited per-symbol news budget favors the chart.
pub fn scope_symbols(state: &AppState, scope: NewsScope) -> Vec<String> {
    let mut symbols = vec![state.selected.clone()];
    if scope == NewsScope::Watchlist {
        for list in &state.watchlists {
            symbols.extend(list.symbols.iter().cloned());
        }
    }
    let mut seen = HashSet::new();
    symbols.retain(|symbol| {
        let symbol = symbol.trim();
        !symbol.is_empty() && seen.insert(symbol.to_ascii_uppercase())
    });
    symbols.truncate(50);
    symbols
}

/// Apply the source filter and a case-insensitive headline/symbol keyword.
pub fn matches_filter(article: &NewsArticle, provider: NewsProviderFilter, keyword: &str) -> bool {
    if !provider.allows(article.source) {
        return false;
    }
    let keyword = keyword.trim().to_ascii_lowercase();
    keyword.is_empty()
        || article.headline.to_ascii_lowercase().contains(&keyword)
        || article.summary.to_ascii_lowercase().contains(&keyword)
        || article
            .symbols
            .iter()
            .any(|symbol| symbol.to_ascii_lowercase().contains(&keyword))
}

/// Persisted read ids. Capped so the file cannot grow without bound.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct NewsStore {
    #[serde(default)]
    read: Vec<String>,
}

impl NewsStore {
    pub fn load(options: &ResolveOptions) -> Self {
        let path = path(options);
        std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, options: &ResolveOptions) {
        let path = path(options);
        if let Some(parent) = path.parent() {
            if let Err(error) = std::fs::create_dir_all(parent) {
                tracing::warn!(%error, "creating news state directory failed");
                return;
            }
        }
        match serde_json::to_string_pretty(self) {
            Ok(body) => {
                if let Err(error) = std::fs::write(&path, body) {
                    tracing::warn!(%error, "saving news read state failed");
                }
            }
            Err(error) => tracing::warn!(%error, "encoding news read state failed"),
        }
    }

    pub fn is_read(&self, id: &str) -> bool {
        self.read.iter().any(|known| known == id)
    }

    /// Mark a story read, newest first, and enforce the cap.
    pub fn mark(&mut self, id: &str) {
        if id.is_empty() || self.is_read(id) {
            return;
        }
        self.read.insert(0, id.to_string());
        self.read.truncate(MAX_READ_IDS);
    }

    pub fn mark_all<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        let mut changed = false;
        for id in ids {
            if !id.is_empty() && !self.is_read(id) {
                self.read.insert(0, id.to_string());
                changed = true;
            }
        }
        if changed {
            self.read.truncate(MAX_READ_IDS);
        }
    }
}

fn path(options: &ResolveOptions) -> PathBuf {
    Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
        .root()
        .join("news-read.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn article(source: NewsSource, headline: &str, symbols: &[&str]) -> NewsArticle {
        NewsArticle {
            id: "id".to_string(),
            source,
            publisher: "wire".to_string(),
            headline: headline.to_string(),
            summary: "summary".to_string(),
            url: None,
            symbols: symbols.iter().map(|symbol| symbol.to_string()).collect(),
            published_at: chrono::Utc::now(),
            image_url: None,
            urgent: false,
            premium: false,
        }
    }

    #[test]
    fn read_state_is_capped_and_deduplicated() {
        let mut store = NewsStore::default();
        for index in 0..(MAX_READ_IDS + 10) {
            store.mark(&format!("id-{index}"));
        }
        assert_eq!(store.read.len(), MAX_READ_IDS);
        assert!(store.is_read(&format!("id-{}", MAX_READ_IDS + 9)));
        assert!(!store.is_read("id-0"));
        store.mark(&format!("id-{}", MAX_READ_IDS + 9));
        assert_eq!(store.read.len(), MAX_READ_IDS);
    }

    #[test]
    fn provider_and_keyword_filters_compose() {
        let story = article(NewsSource::TradingView, "Apple ships a chip", &["AAPL"]);
        assert!(matches_filter(&story, NewsProviderFilter::All, ""));
        assert!(matches_filter(
            &story,
            NewsProviderFilter::TradingView,
            "APPLE"
        ));
        assert!(matches_filter(&story, NewsProviderFilter::All, "aapl"));
        assert!(!matches_filter(&story, NewsProviderFilter::Alpaca, ""));
        assert!(!matches_filter(&story, NewsProviderFilter::All, "tesla"));
    }
}
