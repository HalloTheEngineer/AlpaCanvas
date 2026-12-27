//! Market and account types shared by every AlpaCanvas shell.
//!
//! These mirror Alpaca's REST payloads. Decimal fields are parsed from strings
//! (or JSON numbers) so money never passes through `f64`.

pub mod calendar;
pub mod decimal;
pub mod fundamentals;
pub mod heatmap;
pub mod market;
pub mod models;
pub mod news;
pub mod news_body;
pub mod portfolio;
pub mod screen;

pub use fundamentals::{Fundamentals, FundamentalsMap};
pub use heatmap::{squarify, HeatmapData, HeatmapMetric, HeatmapScale, HeatmapTile, TreemapRect};
pub use market::{Adjustment, Feed, Market, Timeframe};
pub use models::{
    Account, Asset, Bar, BarsResponse, Clock, Order, OrderStatus, OrderStatusFilter, OrderType,
    Position, Side, Symbol,
};
pub use news::{merge_news, NewsArticle, NewsSource};
pub use news_body::{NewsBlock, NewsBody, NewsSpan, NewsTable};
pub use portfolio::{
    BenchmarkSeries, DailyReturn, Drawdown, EquityPoint, EquityRange, IntradayReporting,
    MonthlyReturn, PortfolioHistory, PortfolioHistoryResponse, PortfolioPerformance,
    PortfolioRange, PortfolioSummary, EXTERNAL_CASHFLOW_TYPES,
};
pub use screen::{
    build_query, format_amount, format_number, format_percent, format_price, parse_amount,
    FilterOp, FundamentalsSource, SavedScreen, ScreenField, ScreenFilter, ScreenInput,
    ScreenProvider, ScreenQuery, ScreenResult, ScreenRow, ScreenSort, ScreenValue,
    MAX_SAVED_SCREENS, MAX_SCREEN_FILTERS, MAX_SCREEN_LIMIT, MAX_SCREEN_OFFSET, SECTORS,
};
