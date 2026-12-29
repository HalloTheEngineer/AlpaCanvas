//! News read state, scope selection, filters, and notification preferences.

use super::AppState;
use alpa_client::{Paths, ResolveOptions};
use alpa_domain::{NewsArticle, NewsSource};
use alpa_feeds::FeedConfig;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;

const MAX_READ_IDS: usize = 1_000;
const MAX_SEEN_IDS: usize = 2_000;
pub const MAX_FEEDS: usize = alpa_feeds::MAX_FEEDS;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NewsProviderFilter {
    #[default]
    All,
    Alpaca,
    TradingView,
    Rss,
}

impl NewsProviderFilter {
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All sources",
            Self::Alpaca => "Alpaca",
            Self::TradingView => "TradingView",
            Self::Rss => "RSS feeds",
        }
    }

    pub const fn allows(self, source: NewsSource) -> bool {
        match self {
            Self::All => true,
            Self::Alpaca => matches!(source, NewsSource::Alpaca),
            Self::TradingView => matches!(source, NewsSource::TradingView),
            Self::Rss => matches!(source, NewsSource::Rss),
        }
    }
}

/// Which providers feed the news view and the notification subscription.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsSources {
    pub alpaca: bool,
    pub tradingview: bool,
    pub rss: bool,
}

impl Default for NewsSources {
    fn default() -> Self {
        Self {
            alpaca: true,
            tradingview: true,
            rss: true,
        }
    }
}

impl NewsSources {
    pub fn allows(self, source: NewsSource) -> bool {
        match source {
            NewsSource::Alpaca => self.alpaca,
            NewsSource::TradingView => self.tradingview,
            NewsSource::Rss => self.rss,
        }
    }
}

/// Persisted news settings. Notifications are opt-in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct NewsPrefs {
    pub notifications: bool,
    pub quiet_enabled: bool,
    pub quiet_start: String,
    pub quiet_end: String,
    pub poll_secs: u64,
    pub gap_secs: u64,
    pub max_per_hour: u32,
    pub scope: NewsScope,
    pub sources: NewsSources,
    pub keyword: String,
    pub feeds: Vec<FeedConfig>,
}

impl Default for NewsPrefs {
    fn default() -> Self {
        Self {
            notifications: false,
            quiet_enabled: false,
            quiet_start: "22:00".to_string(),
            quiet_end: "07:00".to_string(),
            poll_secs: 300,
            gap_secs: 60,
            max_per_hour: 6,
            scope: NewsScope::Selected,
            sources: NewsSources::default(),
            keyword: String::new(),
            feeds: Vec::new(),
        }
    }
}

impl NewsPrefs {
    /// Clamp and sanitize values loaded from disk or edited in Settings.
    pub fn normalize(mut self) -> Self {
        self.quiet_start = normalize_time(&self.quiet_start, 22, 0);
        self.quiet_end = normalize_time(&self.quiet_end, 7, 0);
        self.poll_secs = self.poll_secs.clamp(120, 1_800);
        self.gap_secs = self.gap_secs.clamp(15, 900);
        self.max_per_hour = self.max_per_hour.clamp(1, 30);
        self.keyword = self.keyword.trim().chars().take(120).collect();
        let mut seen = HashSet::new();
        self.feeds.retain(|feed| {
            alpa_feeds::validate_url(&feed.url).is_ok()
                && !feed.id.is_empty()
                && feed.id.len() <= 80
                && seen.insert(feed.id.clone())
        });
        let feeds = &mut self.feeds;
        for feed in feeds.iter_mut() {
            feed.title = feed
                .title
                .trim()
                .chars()
                .filter(|character| !character.is_control())
                .take(60)
                .collect();
            if feed.title.is_empty() {
                feed.title = "Feed".to_string();
            }
        }
        feeds.truncate(MAX_FEEDS);
        self
    }
}

fn normalize_time(value: &str, default_hour: u32, default_minute: u32) -> String {
    let mut parts = value.split(':');
    let hour = parts.next().and_then(|value| value.parse::<u32>().ok());
    let minute = parts.next().and_then(|value| value.parse::<u32>().ok());
    match (hour, minute, parts.next()) {
        (Some(hour), Some(minute), None) if hour < 24 && minute < 60 => {
            format!("{hour:02}:{minute:02}")
        }
        _ => format!("{default_hour:02}:{default_minute:02}"),
    }
}

pub(crate) fn parse_time(value: &str) -> Option<chrono::NaiveTime> {
    let mut parts = value.split(':');
    let hour = parts.next()?.parse::<u32>().ok()?;
    let minute = parts.next()?.parse::<u32>().ok()?;
    chrono::NaiveTime::from_hms_opt(hour, minute, 0)
}

/// True when local time falls inside the configured quiet window.
pub fn quiet_hours(prefs: &NewsPrefs, now: chrono::NaiveTime) -> bool {
    if !prefs.quiet_enabled {
        return false;
    }
    let (Some(start), Some(end)) = (parse_time(&prefs.quiet_start), parse_time(&prefs.quiet_end))
    else {
        return false;
    };
    if start == end {
        return false;
    }
    if start < end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

/// Symbols requested for the chosen scope. The selected symbol comes first
/// so TradingView's limited per-symbol news budget favors the chart.
pub fn scope_symbols(state: &AppState, scope: NewsScope) -> Vec<String> {
    let mut symbols = vec![state.selection.symbol.clone()];
    if scope == NewsScope::Watchlist {
        for list in &state.watchlist.lists {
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

/// A story is notified only when its source, scope, and keyword all match.
pub fn subscription_matches(
    article: &NewsArticle,
    prefs: &NewsPrefs,
    selected: &str,
    watchlist: &[String],
) -> bool {
    if !prefs.sources.allows(article.source) {
        return false;
    }
    let keyword = prefs.keyword.trim().to_ascii_lowercase();
    if !keyword.is_empty()
        && !article.headline.to_ascii_lowercase().contains(&keyword)
        && !article.summary.to_ascii_lowercase().contains(&keyword)
        && !article
            .symbols
            .iter()
            .any(|symbol| symbol.to_ascii_lowercase().contains(&keyword))
    {
        return false;
    }
    if article.symbols.is_empty() && article.source == NewsSource::Rss {
        return true;
    }
    let selected = selected.to_string();
    let wanted = match prefs.scope {
        NewsScope::Watchlist => watchlist,
        NewsScope::Selected => std::slice::from_ref(&selected),
    };
    article.symbols.iter().any(|symbol| {
        let candidate = plain_symbol(symbol);
        wanted
            .iter()
            .any(|want| plain_symbol(want).eq_ignore_ascii_case(candidate))
    })
}

fn plain_symbol(value: &str) -> &str {
    value.rsplit(':').next().unwrap_or(value)
}

/// Stories not yet seen that match the subscription.
pub fn new_stories(
    store: &NewsStore,
    articles: &[NewsArticle],
    prefs: &NewsPrefs,
    selected: &str,
    watchlist: &[String],
) -> Vec<NewsArticle> {
    articles
        .iter()
        .filter(|article| !store.has_seen(&article.id))
        .filter(|article| subscription_matches(article, prefs, selected, watchlist))
        .cloned()
        .collect()
}

pub(crate) fn update_generation_is_current(
    latest: u64,
    loading: bool,
    incoming: Option<u64>,
) -> bool {
    match incoming {
        Some(generation) => loading && latest == generation,
        None => !loading,
    }
}

/// Apply a news update to shared state and refresh the open dialog.
pub(crate) fn apply_update(
    state: &std::rc::Rc<std::cell::RefCell<AppState>>,
    options: &ResolveOptions,
    articles: Vec<NewsArticle>,
    errors: Vec<String>,
    at: chrono::DateTime<chrono::Utc>,
) {
    {
        let mut state = state.borrow_mut();
        let fresh = new_stories(
            &state.news.read,
            &articles,
            &state.news.prefs,
            &state.selection.symbol,
            &state
                .watchlist
                .lists
                .iter()
                .flat_map(|list| list.symbols.iter())
                .cloned()
                .collect::<Vec<_>>(),
        );
        state
            .news
            .read
            .mark_seen_all(articles.iter().map(|article| article.id.as_str()));
        state.news.read.save(options);
        state.news.notifier.enqueue(fresh);
        state.news.items = articles;
        state.news.errors = errors;
        state.news.loading = false;
        state.news.updated = Some(at);
    }
    super::news_ui::refresh_open();
}

/// Persisted read and seen ids. Capped so the file cannot grow without bound.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct NewsStore {
    #[serde(default)]
    read: Vec<String>,
    #[serde(default)]
    seen: Vec<String>,
}

impl NewsStore {
    pub fn load(options: &ResolveOptions) -> Self {
        let path = path(options);
        let mut store: Self = std::fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        store.read.truncate(MAX_READ_IDS);
        store.seen.truncate(MAX_SEEN_IDS);
        store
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

    pub fn has_seen(&self, id: &str) -> bool {
        self.seen.iter().any(|known| known == id)
    }

    /// Remember delivered story ids so a refetch does not notify twice.
    pub fn mark_seen_all<'a>(&mut self, ids: impl IntoIterator<Item = &'a str>) {
        let mut changed = false;
        for id in ids {
            if !id.is_empty() && !self.has_seen(id) {
                self.seen.insert(0, id.to_string());
                changed = true;
            }
        }
        if changed {
            self.seen.truncate(MAX_SEEN_IDS);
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
            id: format!("id-{headline}"),
            source,
            publisher: "wire".to_string(),
            headline: headline.to_string(),
            summary: "summary".to_string(),
            url: None,
            reader_url: None,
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
    fn seen_state_is_capped() {
        let mut store = NewsStore::default();
        for index in 0..(MAX_SEEN_IDS + 5) {
            store.mark_seen_all([format!("story-{index}").as_str()]);
        }
        assert_eq!(store.seen.len(), MAX_SEEN_IDS);
        assert!(store.has_seen(&format!("story-{}", MAX_SEEN_IDS + 4)));
        assert!(!store.has_seen("story-0"));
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
        assert!(!matches_filter(&story, NewsProviderFilter::Rss, ""));
        assert!(!matches_filter(&story, NewsProviderFilter::All, "tesla"));
    }

    #[test]
    fn subscription_respects_scope_sources_and_keyword() {
        let apple = article(NewsSource::Rss, "Apple news", &["AAPL"]);
        let msft = article(NewsSource::Rss, "Microsoft news", &["MSFT"]);
        let wire = article(NewsSource::Alpaca, "Market news", &[]);
        let prefs = NewsPrefs::default();
        assert!(subscription_matches(&apple, &prefs, "AAPL", &[]));
        assert!(!subscription_matches(&msft, &prefs, "AAPL", &[]));
        let watchlist_prefs = NewsPrefs {
            scope: NewsScope::Watchlist,
            ..NewsPrefs::default()
        };
        assert!(subscription_matches(
            &msft,
            &watchlist_prefs,
            "AAPL",
            &["NASDAQ:MSFT".to_string()]
        ));
        assert!(!subscription_matches(&wire, &prefs, "AAPL", &[]));
        let mut filtered = NewsPrefs {
            keyword: "apple".to_string(),
            ..NewsPrefs::default()
        };
        filtered.sources.rss = false;
        assert!(!subscription_matches(&apple, &filtered, "AAPL", &[]));
    }

    #[test]
    fn new_stories_excludes_seen_and_unmatched() {
        let apple = article(NewsSource::Rss, "Apple news", &["AAPL"]);
        let msft = article(NewsSource::Rss, "Microsoft news", &["MSFT"]);
        let store = NewsStore::default();
        let prefs = NewsPrefs::default();
        let articles = vec![apple.clone(), msft];
        assert_eq!(new_stories(&store, &articles, &prefs, "AAPL", &[]).len(), 1);
        let mut store = NewsStore::default();
        store.mark_seen_all([apple.id.as_str()]);
        assert!(new_stories(&store, &articles, &prefs, "AAPL", &[]).is_empty());
    }

    #[test]
    fn stale_manual_news_updates_are_ignored() {
        assert!(!update_generation_is_current(2, true, Some(1)));
        assert!(update_generation_is_current(2, true, Some(2)));
        assert!(!update_generation_is_current(2, false, Some(2)));
    }

    #[test]
    fn periodic_news_updates_yield_to_a_pending_manual_refresh() {
        assert!(!update_generation_is_current(2, true, None));
        assert!(update_generation_is_current(2, false, None));
    }
}
