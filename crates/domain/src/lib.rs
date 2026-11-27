//! Market and account types shared by every AlpaCanvas shell.
//!
//! These mirror Alpaca's REST payloads. Decimal fields are parsed from strings
//! (or JSON numbers) so money never passes through `f64`.

pub mod decimal;
pub mod market;
pub mod models;

pub use market::{Adjustment, Feed, Timeframe};
pub use models::{
    Account, Bar, BarsResponse, Clock, Order, OrderStatus, OrderStatusFilter, OrderType, Position,
    Side, Symbol,
};
