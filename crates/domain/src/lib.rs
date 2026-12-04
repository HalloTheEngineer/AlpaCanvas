//! Market and account types shared by every AlpaCanvas shell.
//!
//! These mirror Alpaca's REST payloads. Decimal fields are parsed from strings
//! (or JSON numbers) so money never passes through `f64`.

pub mod decimal;
pub mod market;
pub mod models;
pub mod news;
pub mod portfolio;

pub use market::{Adjustment, Feed, Market, Timeframe};
pub use models::{
    Account, Asset, Bar, BarsResponse, Clock, Order, OrderStatus, OrderStatusFilter, OrderType,
    Position, Side, Symbol,
};
pub use news::{merge_news, NewsArticle, NewsSource};
pub use portfolio::{
    BenchmarkSeries, DailyReturn, Drawdown, EquityPoint, EquityRange, IntradayReporting,
    MonthlyReturn, PortfolioHistory, PortfolioHistoryResponse, PortfolioPerformance,
    PortfolioRange, PortfolioSummary, EXTERNAL_CASHFLOW_TYPES,
};
