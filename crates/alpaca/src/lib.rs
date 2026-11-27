//! Alpaca authentication, REST, and streaming primitives.
//!
//! The crate is UI-agnostic: shells (GTK, headless CLI) depend on it and never
//! touch credentials or HTTP directly.

pub mod auth;
pub mod config;
pub mod error;
pub mod oauth;
pub mod rest;
pub mod secrets;
pub mod ws;

pub use auth::{Auth, AuthSource, Credentials, EnvSnapshot, ResolveOptions};
pub use config::{CredentialKind, GlobalConfig, Paths, ProfileMeta};
pub use error::{Error, Result};
pub use oauth::{CancelToken, OAuthConfig, OAuthLoginOptions, OAuthToken};
pub use rest::{AlpacaClient, BarsQuery};
pub use secrets::{
    make_store, Backend, FileStore, KeyringStore, SecretBundle, SecretStore, SecretString,
};
pub use ws::{MarketStream, MarketSubscriptions, StreamBar, StreamEvent};
