//! Alpaca market screener endpoints.

use super::AlpacaClient;
use crate::error::Result;
use serde::Deserialize;

/// Ranking used by the most-actives screener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MostActiveBy {
    Volume,
    Trades,
}

impl MostActiveBy {
    const fn as_api(self) -> &'static str {
        match self {
            Self::Volume => "volume",
            Self::Trades => "trades",
        }
    }
}

/// One most-active stock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MostActive {
    pub symbol: String,
    pub volume: u64,
    pub trade_count: u64,
}

impl AlpacaClient {
    /// Fetch the most active stocks by volume or trade count.
    pub async fn most_actives(&self, by: MostActiveBy, top: u32) -> Result<Vec<MostActive>> {
        let params = [
            ("by", by.as_api().to_string()),
            ("top", top.clamp(1, 100).to_string()),
        ];
        let response: MostActivesResponse = self
            .get(
                &self.auth.data_url,
                "/v1beta1/screener/stocks/most-actives",
                &params,
            )
            .await?;
        Ok(response
            .most_actives
            .into_iter()
            .filter_map(MostActiveItem::into_most_active)
            .collect())
    }
}

#[derive(Debug, Deserialize)]
struct MostActivesResponse {
    #[serde(default)]
    most_actives: Vec<MostActiveItem>,
}

#[derive(Debug, Deserialize)]
struct MostActiveItem {
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    volume: u64,
    #[serde(default)]
    trade_count: u64,
}

impl MostActiveItem {
    fn into_most_active(self) -> Option<MostActive> {
        let symbol = self.symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() {
            return None;
        }
        Some(MostActive {
            symbol,
            volume: self.volume,
            trade_count: self.trade_count,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_most_actives_and_drops_blank_symbols() {
        let response: MostActivesResponse = serde_json::from_str(
            r#"{"last_updated":"2026-12-05T16:00:00Z","most_actives":[
                {"symbol":"aapl","volume":122709184,"trade_count":639626},
                {"symbol":"  msft  ","volume":500,"trade_count":20},
                {"symbol":"","volume":10,"trade_count":1}
            ]}"#,
        )
        .unwrap();
        let items = response
            .most_actives
            .into_iter()
            .filter_map(MostActiveItem::into_most_active)
            .collect::<Vec<_>>();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].symbol, "AAPL");
        assert_eq!(items[0].volume, 122_709_184);
        assert_eq!(items[1].symbol, "MSFT");
    }
}
