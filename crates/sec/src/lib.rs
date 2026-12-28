//! Free SEC EDGAR company-facts client and annual fundamentals parser.

mod cache;
mod client;
mod error;
mod facts;
mod interim;

pub use client::SecClient;
pub use error::{Error, Result};
pub use facts::{AnnualFundamentals, AnnualYear, Balance, QuarterlyEps, Ttm};
