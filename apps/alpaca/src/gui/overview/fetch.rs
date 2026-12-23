//! Background data loading for the stock overview.
//!
//! The core load gets bars, a quote, and the Finnhub snapshot plus analyst
//! consensus. The Company, News, and Earnings tabs fetch their own data the
//! first time they are opened, which keeps a glance at the Overview cheap.

use alpa_client::{AlpacaClient, Auth, BarsQuery, QuoteSnapshot, ResolveOptions};
use alpa_domain::{Bar, Feed, ScreenRow, Symbol, Timeframe};
use alpa_finnhub::{
    EarningsCalendar, EarningsSurprise, InsiderTransaction, NewsItem, Recommendation, Service,
    Snapshot,
};
use chrono::{Duration, Utc};

pub(super) const MISSING_KEY: &str = "Add a Finnhub API key in Settings → Screener fundamentals.";

/// Everything the Overview, Fundamentals, and Technicals tabs need.
#[derive(Default)]
pub(super) struct Core {
    pub bars: Vec<Bar>,
    pub quote: Option<QuoteSnapshot>,
    pub metrics: Option<ScreenRow>,
    pub snapshot: Option<Snapshot>,
    pub recommendation: Option<Recommendation>,
    pub next_earnings: Option<EarningsCalendar>,
    pub notices: Vec<String>,
    pub fundamentals_error: Option<String>,
}

pub(super) struct CompanyData {
    pub peers: Vec<String>,
    pub insiders: Vec<InsiderTransaction>,
    pub notices: Vec<String>,
}

pub(super) struct EarningsData {
    pub surprises: Vec<EarningsSurprise>,
    pub upcoming: Vec<EarningsCalendar>,
    pub notices: Vec<String>,
}

pub(super) fn load_core(options: &ResolveOptions, symbol: &str, feed: Feed) -> Core {
    let mut core = Core::default();
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            core.notices.push(format!("worker unavailable: {error}"));
            return core;
        }
    };
    let service = match keyed_service(options) {
        Ok(service) => Some(service),
        Err(error) => {
            core.fundamentals_error = Some(error);
            None
        }
    };

    runtime.block_on(async {
        match Auth::resolve(options).and_then(AlpacaClient::new) {
            Ok(client) => {
                let target = Symbol::new(symbol);
                let query = BarsQuery::recent(Timeframe::Day1, 260, feed);
                match client.bars(&target, &query).await {
                    Ok(bars) => core.bars = bars,
                    Err(error) => core.notices.push(format!("bars unavailable: {error}")),
                }
                match client.snapshots(std::slice::from_ref(&target), feed).await {
                    Ok(mut quotes) => core.quote = quotes.remove(symbol),
                    Err(error) => core.notices.push(format!("quote unavailable: {error}")),
                }
                if core.bars.len() >= 2 {
                    core.metrics =
                        alpa_screener::metrics(symbol, &core.bars, core.quote.as_ref(), None);
                }
            }
            Err(error) => {
                let mut message = error.to_string();
                if let Some(hint) = error.hint() {
                    message.push_str(" — ");
                    message.push_str(hint);
                }
                core.notices.push(format!("Alpaca unavailable: {message}"));
            }
        }

        let Some(service) = service else {
            return;
        };
        match service.snapshot(symbol).await {
            Ok(snapshot) => core.snapshot = Some(snapshot),
            Err(error) => core.notices.push(format!("profile: {error}")),
        }
        match service.recommendation(symbol).await {
            Ok(rows) => core.recommendation = rows.into_iter().next(),
            Err(error) => core.notices.push(format!("analysts: {error}")),
        }
        let today = Utc::now().date_naive();
        let later = today + Duration::days(180);
        match service
            .earnings_calendar(symbol, &day(today), &day(later))
            .await
        {
            Ok(rows) => {
                core.next_earnings = rows
                    .into_iter()
                    .filter(|row| !row.date.is_empty() && row.date >= day(today))
                    .min_by(|left, right| left.date.cmp(&right.date));
            }
            Err(error) => core.notices.push(format!("calendar: {error}")),
        }
    });

    core
}

pub(super) fn load_company(options: &ResolveOptions, symbol: &str) -> Result<CompanyData, String> {
    let service = keyed_service(options)?;
    let runtime = current()?;
    runtime.block_on(async {
        let mut data = CompanyData {
            peers: Vec::new(),
            insiders: Vec::new(),
            notices: Vec::new(),
        };
        match service.peers(symbol).await {
            Ok(peers) => data.peers = peers,
            Err(error) => data.notices.push(format!("peers: {error}")),
        }
        match service.insiders(symbol).await {
            Ok(mut rows) => {
                rows.truncate(12);
                data.insiders = rows;
            }
            Err(error) => data.notices.push(format!("insiders: {error}")),
        }
        Ok(data)
    })
}

pub(super) fn load_news(options: &ResolveOptions, symbol: &str) -> Result<Vec<NewsItem>, String> {
    let service = keyed_service(options)?;
    let runtime = current()?;
    runtime.block_on(async {
        let today = Utc::now().date_naive();
        let from = today - Duration::days(14);
        let mut rows = service
            .news(symbol, &day(from), &day(today))
            .await
            .map_err(|error| format!("news: {error}"))?;
        rows.sort_by_key(|row| std::cmp::Reverse(row.datetime));
        rows.truncate(12);
        Ok(rows)
    })
}

pub(super) fn load_earnings(
    options: &ResolveOptions,
    symbol: &str,
) -> Result<EarningsData, String> {
    let service = keyed_service(options)?;
    let runtime = current()?;
    runtime.block_on(async {
        let mut data = EarningsData {
            surprises: Vec::new(),
            upcoming: Vec::new(),
            notices: Vec::new(),
        };
        match service.earnings(symbol).await {
            Ok(rows) => data.surprises = rows,
            Err(error) => data.notices.push(format!("earnings: {error}")),
        }
        let today = Utc::now().date_naive();
        let later = today + Duration::days(180);
        match service
            .earnings_calendar(symbol, &day(today), &day(later))
            .await
        {
            Ok(mut rows) => {
                rows.retain(|row| !row.date.is_empty() && row.date >= day(today));
                rows.sort_by(|left, right| left.date.cmp(&right.date));
                rows.truncate(4);
                data.upcoming = rows;
            }
            Err(error) => data.notices.push(format!("calendar: {error}")),
        }
        Ok(data)
    })
}

fn keyed_service(options: &ResolveOptions) -> Result<Service, String> {
    let key = crate::fundamentals::load_key(options)
        .map_err(|error| format!("Finnhub key: {error}"))?
        .ok_or_else(|| MISSING_KEY.to_string())?;
    // Only the developer-action harness may redirect Finnhub to loopback fixtures.
    let fixture_base = (std::env::var("ALPA_DEV_ACTIONS").as_deref() == Ok("1"))
        .then(|| std::env::var("FINNHUB_BASE_URL").ok())
        .flatten();
    let client = match fixture_base {
        Some(base) => alpa_finnhub::Client::with_base(key, &base)
            .map(|client| client.with_interval(std::time::Duration::ZERO)),
        None => alpa_finnhub::Client::new(key),
    }
    .map_err(|error| format!("Finnhub client: {error}"))?;
    Ok(Service::with_client(
        client,
        alpa_finnhub::Cache::discover(),
    ))
}

fn current() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("worker unavailable: {error}"))
}

fn day(date: chrono::NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}
