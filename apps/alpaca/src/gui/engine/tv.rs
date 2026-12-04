//! TradingView guest market data used by the engine when selected.

use alpa_domain::{Bar, Market, Timeframe};
use alpa_tradingview::{resolution_for, TvClient, TvError};
use rust_decimal::Decimal;

#[derive(Clone, Debug)]
pub(super) struct TvQuote {
    pub requested: String,
    pub last: Decimal,
    pub change_percent: Option<Decimal>,
    pub update_mode: Option<String>,
}

#[derive(Default)]
pub(super) struct TvMarket {
    client: Option<TvClient>,
}

/// Exchange-qualified symbol accepted by TradingView for an app symbol.
pub(super) fn tv_symbol(symbol: &str) -> String {
    if symbol.contains(':') {
        return symbol.to_string();
    }
    if Market::from_symbol(symbol).is_crypto() {
        return format!("CRYPTO:{}", symbol.replace('/', "").to_ascii_uppercase());
    }
    symbol.to_string()
}

/// Number of bars to request for a timeframe.
pub(super) fn bar_count(timeframe: Timeframe) -> usize {
    match timeframe {
        Timeframe::Day1 | Timeframe::Week1 | Timeframe::Month1 => 260,
        _ => 300,
    }
}

impl TvMarket {
    pub(super) fn reset(&mut self) {
        self.client = None;
    }

    async fn client(&mut self) -> Result<&mut TvClient, TvError> {
        if self.client.is_none() {
            self.client = Some(TvClient::connect().await?);
        }
        Ok(self.client.as_mut().expect("client was just created"))
    }

    pub(super) async fn bars(
        &mut self,
        symbol: &str,
        timeframe: Timeframe,
        limit: u32,
    ) -> Result<Vec<Bar>, TvError> {
        let mapped = tv_symbol(symbol);
        let resolution = resolution_for(timeframe);
        let count = limit.clamp(1, 5_000) as usize;
        match self
            .client()
            .await?
            .history(&mapped, resolution, count, None)
            .await
        {
            Ok(bars) => Ok(bars),
            Err(error) => {
                self.reset();
                match self
                    .client()
                    .await?
                    .history(&mapped, resolution, count, None)
                    .await
                {
                    Ok(bars) => Ok(bars),
                    Err(_) => Err(error),
                }
            }
        }
    }

    pub(super) async fn quotes(&mut self, symbols: &[String]) -> Result<Vec<TvQuote>, TvError> {
        if symbols.is_empty() {
            return Ok(Vec::new());
        }
        let mapped = symbols
            .iter()
            .map(|symbol| tv_symbol(symbol))
            .collect::<Vec<_>>();
        let quotes = match self.client().await?.quotes(&mapped).await {
            Ok(quotes) => quotes,
            Err(error) => {
                self.reset();
                match self.client().await?.quotes(&mapped).await {
                    Ok(quotes) => quotes,
                    Err(_) => return Err(error),
                }
            }
        };
        Ok(symbols
            .iter()
            .filter_map(|requested| {
                let tail = symbol_tail(requested);
                quotes
                    .iter()
                    .find(|quote| {
                        quote.symbol.eq_ignore_ascii_case(requested)
                            || symbol_tail(&quote.symbol).eq_ignore_ascii_case(&tail)
                    })
                    .map(|quote| TvQuote {
                        requested: requested.clone(),
                        last: quote.last.unwrap_or(Decimal::ZERO),
                        change_percent: quote.change_percent,
                        update_mode: quote.update_mode.clone(),
                    })
            })
            .collect())
    }
}

fn symbol_tail(symbol: &str) -> String {
    symbol
        .rsplit(':')
        .next()
        .unwrap_or(symbol)
        .replace('/', "")
        .to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_crypto_and_equity_symbols() {
        assert_eq!(tv_symbol("AAPL"), "AAPL");
        assert_eq!(tv_symbol("BTC/USD"), "CRYPTO:BTCUSD");
        assert_eq!(tv_symbol("NASDAQ:AAPL"), "NASDAQ:AAPL");
        assert_eq!(symbol_tail("CRYPTO:BTCUSD"), "BTCUSD");
        assert_eq!(symbol_tail("BTC/USD"), "BTCUSD");
    }
}
