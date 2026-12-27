//! TradingView guest market data used by the engine when selected.

use alpa_domain::{Bar, Market, Timeframe};
use alpa_tradingview::{resolution_for, NewsFeed, Session, TvClient, TvError, GUEST_TOKEN};
use rust_decimal::Decimal;

#[derive(Clone, Debug)]
pub(super) struct TvQuote {
    pub requested: String,
    pub last: Decimal,
    pub extended: Option<Decimal>,
    pub trade_at: Option<chrono::DateTime<chrono::Utc>>,
    pub extended_trade_at: Option<chrono::DateTime<chrono::Utc>>,
    pub regular_close: Option<Decimal>,
    pub previous_close: Option<Decimal>,
    pub change_percent: Option<Decimal>,
    pub update_mode: Option<String>,
}

#[derive(Default)]
pub(super) struct TvMarket {
    client: Option<TvClient>,
    session: Option<Session>,
    session_lost: bool,
    extended: bool,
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
    pub(super) fn new(session: Option<Session>, extended: bool) -> Self {
        Self {
            client: None,
            session,
            session_lost: false,
            extended,
        }
    }

    pub(super) fn set_extended(&mut self, extended: bool) {
        if self.extended != extended {
            self.extended = extended;
            self.client = None;
        }
    }

    pub(super) fn set_session(&mut self, session: Option<Session>) {
        self.session = session;
        self.client = None;
        self.session_lost = false;
    }

    /// True when TradingView rejected the stored session during this pass.
    pub(super) fn take_session_lost(&mut self) -> bool {
        std::mem::take(&mut self.session_lost)
    }

    pub(super) fn reset(&mut self) {
        self.client = None;
    }

    async fn client(&mut self) -> Result<&mut TvClient, TvError> {
        if self.client.is_none() {
            let mut token = self
                .session
                .as_ref()
                .map(|session| session.token().to_string())
                .unwrap_or_else(|| GUEST_TOKEN.to_string());
            let mut drop_session = false;
            if self
                .session
                .as_ref()
                .is_some_and(|session| session.needs_refresh(chrono::Utc::now().timestamp()))
            {
                let result = self
                    .session
                    .as_mut()
                    .expect("session exists")
                    .ensure_token()
                    .await;
                match result {
                    Ok(_) => {
                        token = self
                            .session
                            .as_ref()
                            .map(|session| session.token().to_string())
                            .unwrap_or(token);
                    }
                    Err(TvError::Auth(_)) => drop_session = true,
                    Err(error) => tracing::warn!(%error, "TradingView token refresh failed"),
                }
            }
            if drop_session {
                tracing::warn!("TradingView session expired; using guest data");
                self.session = None;
                self.session_lost = true;
                token = GUEST_TOKEN.to_string();
            }
            self.client = Some(TvClient::connect_with(&token).await?);
        }
        Ok(self.client.as_mut().expect("client was just created"))
    }

    async fn refresh_auth(&mut self) {
        let refreshed = match self.session.as_mut() {
            Some(session) => session.refresh().await.is_ok(),
            None => false,
        };
        if !refreshed {
            if self.session.is_some() {
                self.session_lost = true;
            }
            self.session = None;
        }
        self.client = None;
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
        let extended = self.extended;
        tracing::debug!(%mapped, %resolution, count, extended, "TradingView history");
        match self
            .client()
            .await?
            .history(&mapped, resolution, count, None, extended)
            .await
        {
            Ok(bars) => Ok(bars),
            Err(error) => {
                if matches!(&error, TvError::Auth(_)) {
                    self.refresh_auth().await;
                } else {
                    self.reset();
                }
                match self
                    .client()
                    .await?
                    .history(&mapped, resolution, count, None, extended)
                    .await
                {
                    Ok(bars) => Ok(bars),
                    Err(_) => Err(error),
                }
            }
        }
    }

    /// Recent public news for a chart symbol, resolved to the primary
    /// exchange listing used by TradingView's news endpoint.
    pub(super) async fn news(&mut self, symbol: &str) -> Result<NewsFeed, TvError> {
        let mapped = alpa_tradingview::news_symbol(&tv_symbol(symbol)).await?;
        alpa_tradingview::headlines(Some(&mapped), 50).await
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
                if matches!(&error, TvError::Auth(_)) {
                    self.refresh_auth().await;
                } else {
                    self.reset();
                }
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
                        extended: quote.extended,
                        trade_at: quote.time,
                        extended_trade_at: quote.extended_time,
                        regular_close: quote.regular_close,
                        previous_close: quote.previous_close,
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
