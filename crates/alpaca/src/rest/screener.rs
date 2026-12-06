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

/// One stock among the day's biggest gainers or losers.
#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    pub symbol: String,
    /// Percent change: 5.2 means up 5.2%.
    pub percent_change: f64,
    pub change: f64,
    pub price: f64,
}

/// The day's gainers and losers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Movers {
    pub gainers: Vec<Mover>,
    pub losers: Vec<Mover>,
}

impl Movers {
    /// Symbols in gainers-then-losers order.
    pub fn symbols(&self) -> impl Iterator<Item = &str> {
        self.gainers
            .iter()
            .chain(self.losers.iter())
            .map(|mover| mover.symbol.as_str())
    }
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

    /// Fetch the day's biggest gainers and losers.
    pub async fn movers(&self, top: u32) -> Result<Movers> {
        let params = [("top", top.clamp(1, 50).to_string())];
        let response: MoversResponse = self
            .get(
                &self.auth.data_url,
                "/v1beta1/screener/stocks/movers",
                &params,
            )
            .await?;
        Ok(Movers {
            gainers: response
                .gainers
                .into_iter()
                .filter_map(MoverItem::into_mover)
                .collect(),
            losers: response
                .losers
                .into_iter()
                .filter_map(MoverItem::into_mover)
                .collect(),
        })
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

#[derive(Debug, Deserialize)]
struct MoversResponse {
    #[serde(default)]
    gainers: Vec<MoverItem>,
    #[serde(default)]
    losers: Vec<MoverItem>,
}

#[derive(Debug, Deserialize)]
struct MoverItem {
    #[serde(default)]
    symbol: String,
    #[serde(default)]
    percent_change: f64,
    #[serde(default)]
    change: f64,
    #[serde(default)]
    price: f64,
}

impl MoverItem {
    fn into_mover(self) -> Option<Mover> {
        let symbol = self.symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() {
            return None;
        }
        Some(Mover {
            symbol,
            percent_change: self.percent_change,
            change: self.change,
            price: self.price,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_movers_and_drops_blank_symbols() {
        let response: MoversResponse = serde_json::from_str(
            r#"{"last_updated":"2026-12-05T16:00:00Z",
                "gainers":[{"symbol":"aapl","percent_change":5.2,"change":10.1,"price":200.3},{"symbol":" ","percent_change":1.0,"change":0.1,"price":1.0}],
                "losers":[{"symbol":"msft","percent_change":-4.1,"change":-20.2,"price":480.0}]}"#,
        )
        .unwrap();
        let movers = Movers {
            gainers: response
                .gainers
                .into_iter()
                .filter_map(MoverItem::into_mover)
                .collect(),
            losers: response
                .losers
                .into_iter()
                .filter_map(MoverItem::into_mover)
                .collect(),
        };
        assert_eq!(movers.gainers.len(), 1);
        assert_eq!(movers.gainers[0].symbol, "AAPL");
        assert_eq!(movers.gainers[0].percent_change, 5.2);
        assert_eq!(movers.losers.len(), 1);
        assert_eq!(movers.symbols().collect::<Vec<_>>(), vec!["AAPL", "MSFT"]);
    }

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
