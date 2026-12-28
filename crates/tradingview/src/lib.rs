//! Unofficial Rust client for TradingView's chart data socket.
//!
//! This crate only covers guest market data used by the protocol spike:
//! symbol resolution, history, quote snapshots, and symbol search. It has no
//! GTK or Alpaca dependencies and is not a supported TradingView API.
//!
//! The protocol is extracted from the shipped client; see
//! `docs/tradingview.md` for evidence and limitations. Do not redistribute
//! provider data or use this against TradingView's terms.

pub mod auth;
pub mod error;
pub mod frame;
pub mod heatmap;
mod market;
mod news;
mod scanner;
mod screen;
mod story;
mod stream;
mod targets;
mod transport;
mod types;

pub use auth::{
    build_session, complete_login, complete_two_factor, connect_url, cookie_header, decode_jwt,
    fetch_profile, fetch_quote_token, generate_key, key_hash, parse_deeplink, parse_set_cookie,
    Claims, CompleteResult, Cookie, Session, SessionSummary, GUEST_TOKEN, USER_AGENT,
};
pub use error::{Result, TvError};
pub use market::{search, TvClient, SEARCH_URL};
pub use news::resolve as resolve_symbol;
pub use news::{headlines, news_symbol, NewsFeed, NEWS_URL};
pub use screen::{
    fundamentals_for, fundamentals_request, metrics_for, metrics_for_url, metrics_request,
    parse_fundamentals, scan, scanner_request, ScanResponse, FUNDAMENTALS_CHUNK,
    FUNDAMENTALS_MAX_SYMBOLS, SCANNER_URL,
};
pub use story::{parse_story, story, NewsStory};
pub use stream::{TvStream, TvStreamEvent, DATA_URL};
pub use targets::{price_targets, Targets, TARGETS_URL};
pub use types::{
    decimal_value, normalize_resolution, resolution_for, strip_highlights, Quote, SearchHit,
    SessionInfo, SymbolInfo,
};
