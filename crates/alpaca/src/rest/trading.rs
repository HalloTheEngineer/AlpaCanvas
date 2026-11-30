//! Account, position, order, clock, and asset endpoints.

use super::AlpacaClient;
use crate::error::Result;
use alpa_domain::{Account, Asset, Clock, Order, OrderStatusFilter, Position};

impl AlpacaClient {
    pub async fn account(&self) -> Result<Account> {
        self.get(&self.auth.base_url, "/v2/account", &[]).await
    }

    pub async fn positions(&self) -> Result<Vec<Position>> {
        self.get(&self.auth.base_url, "/v2/positions", &[]).await
    }

    pub async fn orders(&self, filter: OrderStatusFilter) -> Result<Vec<Order>> {
        let query = [("status", filter.as_api().to_string())];
        self.get(&self.auth.base_url, "/v2/orders", &query).await
    }

    pub async fn clock(&self) -> Result<Clock> {
        self.get(&self.auth.base_url, "/v2/clock", &[]).await
    }

    /// Fetch every active tradable asset: US equities and crypto pairs.
    ///
    /// A crypto failure (for example on an account without crypto data) does
    /// not discard the equity list.
    pub async fn assets(&self) -> Result<Vec<Asset>> {
        let equities = self.assets_for("us_equity").await?;
        let mut assets = equities;
        match self.assets_for("crypto").await {
            Ok(mut crypto) => assets.append(&mut crypto),
            Err(error) => tracing::warn!(%error, "crypto asset list unavailable"),
        }
        Ok(assets)
    }

    async fn assets_for(&self, asset_class: &str) -> Result<Vec<Asset>> {
        let params = [
            ("status", "active".to_string()),
            ("asset_class", asset_class.to_string()),
        ];
        self.get(&self.auth.base_url, "/v2/assets", &params).await
    }
}
