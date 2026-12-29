//! Everything the News tab owns.
//!
//! Keeping the feed, its request generation, the read store and the
//! notification queue together gives the feature one owner instead of eight
//! fields spread across AppState.

use crate::gui::{news, news_notify};

#[derive(Default)]
pub struct NewsState {
    /// Articles for the current scope, newest first.
    pub items: Vec<alpa_domain::NewsArticle>,
    /// Errors from the last read, kept for the status line.
    pub errors: Vec<String>,
    pub loading: bool,
    /// Increments per request, so a late answer cannot replace a newer one.
    pub generation: u64,
    pub updated: Option<chrono::DateTime<chrono::Utc>>,
    /// Read and seen ids, persisted separately.
    pub read: news::NewsStore,
    pub prefs: news::NewsPrefs,
    /// Desktop notifications queued for delivery.
    pub notifier: news_notify::Notifier,
}
