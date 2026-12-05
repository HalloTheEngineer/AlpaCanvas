//! Feed parsing and normalization for the news view.
//!
//! RSS, Atom, and JSON Feed entries are converted into
//! alpa_domain::NewsArticle so the GUI and CLI can merge them with other
//! providers without knowing the feed format.

mod feed;

pub use feed::{
    fetch_all, fetch_one, normalize_body, validate_url, FeedConfig, FeedError, FeedFetch,
    FeedObserver, NoopObserver, MAX_FEEDS, MAX_ITEMS_PER_FEED,
};
