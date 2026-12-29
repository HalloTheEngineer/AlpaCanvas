//! Alpaca authentication, REST, and streaming primitives.
//!
//! The crate is UI-agnostic: shells (GTK, headless CLI) depend on it and never
//! touch credentials or HTTP directly.

pub mod assets_cache;
pub mod auth;
pub mod cache;
pub mod config;
pub mod equity_cache;
pub mod error;
pub mod market;
mod network;
pub mod oauth;
pub mod rest;
pub mod secrets;
pub mod ws;

pub use assets_cache::{AssetCache, CachedAssets};
pub use auth::{Auth, AuthSource, Credentials, EnvSnapshot, ResolveOptions};
pub use cache::{BarKey, BarsCache, CachedBars};
pub use config::{AiConfig, CredentialKind, GlobalConfig, Paths, ProfileMeta, ResearchPrefs};
pub use equity_cache::{CachedEquity, EquityCache, EquityScope};
pub use error::{Error, Result};
pub use market::MarketData;
pub use network::{
    NetworkDirection, NetworkEvent, NetworkMonitor, NetworkSnapshot, NetworkSource, NetworkStats,
    NetworkTap,
};
pub use oauth::{CancelToken, OAuthConfig, OAuthLoginOptions, OAuthToken};
pub use rest::{
    ActionKind, AlpacaClient, BarsQuery, CorporateAction, CorporateActionsPage, MostActive,
    MostActiveBy, Mover, Movers, QuoteSnapshot,
};
pub use secrets::{
    make_store, Backend, FileStore, KeyringStore, NamedSecrets, SecretBundle, SecretStore,
    SecretString,
};
pub use ws::{MarketStream, MarketSubscriptions, StreamBar, StreamEvent};
