//! Finnhub fundamentals client, cache, and sector normalization.
//!
//! The free Finnhub plan exposes company profiles and a rich metric map for
//! US symbols. This crate keeps the HTTP, rate-limit, cache, and parsing
//! concerns out of the GUI and CLI, and never logs or serializes the key.

mod cache;
mod client;
mod error;
mod market;
mod sector;
mod service;
mod snapshot;

pub use cache::{Cache, Entry};
pub use client::{Client, Quote};
pub use error::{Error, Result};
pub use market::{
    EarningsCalendar, EarningsSurprise, InsiderTransaction, NewsItem, PriceTargetConsensus,
    Recommendation, Upgrade,
};
pub use sector::canonical;
pub use service::{Service, MAX_SYMBOLS, METRIC_TTL, PROFILE_TTL};
pub use snapshot::{Profile, Snapshot};
