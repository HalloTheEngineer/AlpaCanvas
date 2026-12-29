//! The read-only market data surface as a trait.
//!
//! A consumer that only reads market data takes \`&dyn MarketData\`, which names
//! the calls it makes and lets a test answer without credentials or a
//! network. Trading calls are deliberately absent: this crate's read path is
//! all that the trait covers.

use crate::{ActionKind, AlpacaClient, BarsQuery, CorporateActionsPage, QuoteSnapshot, Result};
use alpa_domain::{Bar, Feed, NewsArticle, Symbol};
use chrono::NaiveDate;
use std::collections::HashMap;

#[async_trait::async_trait]
pub trait MarketData: Send + Sync {
    /// Latest price and previous close for a batch of symbols.
    async fn snapshots(
        &self,
        symbols: &[Symbol],
        feed: Feed,
    ) -> Result<HashMap<String, QuoteSnapshot>>;

    /// Daily bars for one symbol.
    async fn bars(&self, symbol: &Symbol, query: &BarsQuery) -> Result<Vec<Bar>>;

    /// Bars for several symbols in one request per market.
    async fn bars_multi(
        &self,
        symbols: &[Symbol],
        query: &BarsQuery,
    ) -> Result<HashMap<String, Vec<Bar>>>;

    /// Recent headlines for the given symbols.
    async fn news(&self, symbols: &[Symbol], limit: u32) -> Result<Vec<NewsArticle>>;

    /// Every declared corporate action of one kind in a window.
    async fn corporate_actions_window(
        &self,
        symbols: Option<&[String]>,
        kind: ActionKind,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<CorporateActionsPage>;
}

#[async_trait::async_trait]
impl MarketData for AlpacaClient {
    async fn snapshots(
        &self,
        symbols: &[Symbol],
        feed: Feed,
    ) -> Result<HashMap<String, QuoteSnapshot>> {
        AlpacaClient::snapshots(self, symbols, feed).await
    }

    async fn bars(&self, symbol: &Symbol, query: &BarsQuery) -> Result<Vec<Bar>> {
        AlpacaClient::bars(self, symbol, query).await
    }

    async fn bars_multi(
        &self,
        symbols: &[Symbol],
        query: &BarsQuery,
    ) -> Result<HashMap<String, Vec<Bar>>> {
        AlpacaClient::bars_multi(self, symbols, query).await
    }

    async fn news(&self, symbols: &[Symbol], limit: u32) -> Result<Vec<NewsArticle>> {
        AlpacaClient::news(self, symbols, limit).await
    }

    async fn corporate_actions_window(
        &self,
        symbols: Option<&[String]>,
        kind: ActionKind,
        start: NaiveDate,
        end: NaiveDate,
    ) -> Result<CorporateActionsPage> {
        AlpacaClient::corporate_actions_window(self, symbols, kind, start, end).await
    }
}
