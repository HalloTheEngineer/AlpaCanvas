//! Read the fields the summary needs.
//!
//! Every field comes from a source that was actually queried. A provider that
//! is not configured, is rate-limited, or answers without a field leaves that
//! field `None`, which renders as `N/A`; nothing here derives a number from a
//! different one. One symbol failing does not fail the block.

use super::news::{self, Item};
use super::{
    Metric, NextEarnings, Pair, Pivots, RatingChange, RatingCounts, Session, Summary, SymbolSummary,
};
use alpa_client::{
    AlpacaClient, Auth, BarKey, BarsCache, BarsQuery, NetworkMonitor, NetworkTap, ResolveOptions,
};
use alpa_domain::{Adjustment, Feed, Symbol, Timeframe};
use chrono::{DateTime, Datelike, Duration, Utc};
use std::collections::HashMap;
use std::sync::Arc;

/// How many days of news a section carries.
const NEWS_DAYS: i64 = 14;
/// How far ahead the event list looks.
const EVENTS_DAYS: i64 = 14;
/// Daily bars read per symbol: enough for a 52-week range and the averages.
const BAR_LIMIT: u32 = 260;

pub(crate) struct Request<'a> {
    pub(crate) symbols: &'a [String],
    pub(crate) options: &'a ResolveOptions,
    pub(crate) feed: Feed,
    pub(crate) monitor: Arc<NetworkMonitor>,
    /// Whether the news bullets may be compressed by the configured model.
    pub(crate) compress_news: bool,
}

/// Build the whole block. An empty symbol list still produces a valid block.
pub(crate) async fn build(request: &Request<'_>) -> Result<Summary, String> {
    let symbols = request
        .symbols
        .iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
        .collect::<Vec<_>>();
    let now = Utc::now();
    let session = Session::at(now);
    let client = client(request.options, &request.monitor)?;
    let cache = BarsCache::discover();
    let quotes = client
        .snapshots(
            &symbols
                .iter()
                .map(|symbol| Symbol::from(symbol.as_str()))
                .collect::<Vec<_>>(),
            request.feed,
        )
        .await
        .unwrap_or_default();
    let technicals = technical_rows(&client, &symbols, request.feed, &cache).await;
    let macro_snapshot = macro_snapshot(request, &client, &cache).await;
    let finnhub = finnhub(request.options);
    let articles = client
        .news(
            &symbols
                .iter()
                .map(|symbol| Symbol::from(symbol.as_str()))
                .collect::<Vec<_>>(),
            50,
        )
        .await
        .unwrap_or_default();
    let news_by_symbol = group_news(&articles, &symbols, now);
    let model = if request.compress_news {
        model(request.options)
    } else {
        None
    };

    let mut rows = Vec::new();
    let mut events = Vec::new();
    for symbol in &symbols {
        let bars = load_bars(&client, &cache, symbol, request.feed).await;
        let mut row = SymbolSummary {
            symbol: symbol.clone(),
            ..SymbolSummary::default()
        };
        if let Some(quote) = quotes.get(symbol) {
            row.price = quote.price.and_then(|price| f64::try_from(price).ok());
            // Extended hours: today's regular close is the reference once a
            // session bar exists, otherwise the previous close.
            let today = alpa_chart::et_date(now);
            let session_close = bars
                .last()
                .filter(|bar| alpa_chart::et_date(bar.time) == today)
                .and_then(close);
            let reference = session_close
                .or_else(|| quote.prev_close.and_then(|close| f64::try_from(close).ok()))
                .filter(|reference| *reference > 0.0);
            if let (Some(price), Some(reference)) = (row.price, reference) {
                if matches!(session, Session::PreMarket | Session::AfterHours) {
                    row.extended = Some((price / reference - 1.0) * 100.0);
                }
            }
        }
        if let Some(tech) = technicals.get(symbol) {
            row.perf_1d = tech.day;
            row.perf_1m = tech.return_1m;
            row.low_52w = tech.low_52w;
            row.high_52w = tech.high_52w;
            row.rsi = tech.rsi;
            row.rel_vol = tech.rel_vol;
            row.vs_sma50 = tech.vs_sma50;
            row.vs_sma200 = tech.vs_sma200;
        }
        row.perf_1w = week_change(&bars);
        row.perf_ytd = ytd_change(&bars, now);
        row.pivots = pivots(&bars, now);
        if let Some(service) = finnhub.as_ref() {
            fill_fundamentals(&mut row, service, symbol).await;
        }
        if let Some(service) = finnhub.as_ref() {
            if let Some(next) = next_earnings(service, symbol, now).await {
                if next.date <= today_date(now) + Duration::days(EVENTS_DAYS) {
                    events.push(format!(
                        "{}: {symbol} earnings (est_eps={})",
                        next.date,
                        next.estimate_eps
                            .map(|eps| format!("{eps:.2}"))
                            .unwrap_or_else(|| "N/A".to_string())
                    ));
                }
                row.next_earnings = Some(next);
            }
        }
        let items = news_by_symbol.get(symbol).cloned().unwrap_or_default();
        row.news = match model.as_ref() {
            Some(provider) => {
                let items = items.clone();
                news::compress(&items, |prompt| async move { ask(provider, prompt).await }).await
            }
            None => items.iter().map(Item::verbatim).collect(),
        };
        rows.push(row);
    }

    // Dividends and splits in the event window come from the documented feed.
    if let Ok(page) = client
        .corporate_actions_window(
            Some(&symbols),
            alpa_client::ActionKind::Dividend,
            today_date(now),
            today_date(now) + Duration::days(EVENTS_DAYS),
        )
        .await
    {
        for action in page.actions {
            events.push(format!(
                "{}: {} ex-dividend{}",
                action.ex_date,
                action.symbol,
                action
                    .rate
                    .map(|rate| format!(" ({rate:.2})"))
                    .unwrap_or_default()
            ));
        }
    }
    events.sort();

    Ok(Summary {
        as_of: Some(now),
        session: Some(session),
        eur_usd: macro_snapshot.eur_usd,
        spy: macro_snapshot.spy,
        qqq: macro_snapshot.qqq,
        soxx: macro_snapshot.soxx,
        vix: macro_snapshot.vix,
        us10y: macro_snapshot.us10y,
        wti: macro_snapshot.wti,
        events,
        symbols: rows,
    })
}

fn today_date(now: DateTime<Utc>) -> chrono::NaiveDate {
    alpa_chart::et_date(now)
}

fn client(options: &ResolveOptions, monitor: &Arc<NetworkMonitor>) -> Result<AlpacaClient, String> {
    let auth = Auth::resolve(options).map_err(|error| {
        let mut message = error.to_string();
        if let Some(hint) = error.hint() {
            message.push_str(" — ");
            message.push_str(hint);
        }
        message
    })?;
    AlpacaClient::with_network(auth, NetworkTap::new(monitor)).map_err(|error| error.to_string())
}

fn finnhub(options: &ResolveOptions) -> Option<alpa_finnhub::Service> {
    let key = crate::fundamentals::load_key(options).ok().flatten()?;
    alpa_finnhub::Service::discover(key).ok()
}

fn model(options: &ResolveOptions) -> Option<Arc<dyn alpa_llm::LlmProvider>> {
    let resolved = crate::ai::resolve_research(options, None, None)
        .ok()
        .flatten()?;
    let config = resolved.openai_config().ok()?;
    let provider = alpa_llm::OpenAiProvider::new(config).ok()?;
    Some(Arc::new(provider))
}

async fn ask(provider: &Arc<dyn alpa_llm::LlmProvider>, prompt: String) -> Result<String, String> {
    let request = alpa_llm::LlmRequest {
        model: None,
        messages: vec![
            alpa_llm::Message::system(news::SYSTEM),
            alpa_llm::Message::user(prompt),
        ],
        tools: Vec::new(),
        max_tokens: Some(400),
        temperature: Some(0.0),
        stream: false,
    };
    let response = provider
        .complete(request, tokio_util::sync::CancellationToken::new())
        .await
        .map_err(|error| error.to_string())?;
    Ok(response.content)
}

/// One technical row, from the screener's bar pass.
#[derive(Clone, Copy, Debug, Default)]
struct Tech {
    day: Option<f64>,
    return_1m: Option<f64>,
    low_52w: Option<f64>,
    high_52w: Option<f64>,
    rsi: Option<f64>,
    rel_vol: Option<f64>,
    vs_sma50: Option<f64>,
    vs_sma200: Option<f64>,
}

async fn technical_rows(
    client: &AlpacaClient,
    symbols: &[String],
    feed: Feed,
    cache: &BarsCache,
) -> HashMap<String, Tech> {
    if symbols.is_empty() {
        return HashMap::new();
    }
    let universe = alpa_screener::LocalUniverse {
        symbols: symbols.to_vec(),
        most_active: Vec::new(),
        notice: None,
    };
    let query = alpa_domain::ScreenQuery {
        filters: Vec::new(),
        sort: alpa_domain::ScreenSort {
            field: alpa_domain::ScreenField::Symbol,
            descending: false,
        },
        limit: symbols.len(),
        offset: 0,
    };
    let Ok(scan) = alpa_screener::scan_universe(
        client,
        &query,
        &universe,
        feed,
        &alpa_domain::FundamentalsMap::new(),
        false,
        Some(cache),
    )
    .await
    else {
        return HashMap::new();
    };
    scan.result
        .rows
        .iter()
        .map(|row| {
            let vs = |sma: Option<f64>| match (row.price, sma) {
                (Some(price), Some(sma)) if sma > 0.0 => Some((price / sma - 1.0) * 100.0),
                _ => None,
            };
            (
                row.plain_symbol().to_ascii_uppercase(),
                Tech {
                    day: row.change,
                    return_1m: row.return_1m,
                    low_52w: row.week52_low,
                    high_52w: row.week52_high,
                    rsi: row.rsi,
                    rel_vol: row.relative_volume,
                    vs_sma50: vs(row.sma50),
                    vs_sma200: vs(row.sma200),
                },
            )
        })
        .collect()
}

/// Daily bars: the cache the scan just filled, or one request when it is cold.
async fn load_bars(
    client: &AlpacaClient,
    cache: &BarsCache,
    symbol: &str,
    feed: Feed,
) -> Vec<alpa_domain::Bar> {
    let query = BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, feed);
    let key = BarKey::new(symbol, query.timeframe, query.feed, Adjustment::All);
    if let Some(cached) = cache.load(&key) {
        if cached.bars.len() >= 2 {
            return cached.bars;
        }
    }
    let Ok(bars) = client.bars(&Symbol::from(symbol), &query).await else {
        return Vec::new();
    };
    if let Err(error) = cache.save(&key, &bars, Utc::now()) {
        tracing::debug!(%error, %symbol, "bars cache write failed");
    }
    bars
}

/// A bar's close as a float, which every comparison here needs.
fn close(bar: &alpa_domain::Bar) -> Option<f64> {
    f64::try_from(bar.close).ok()
}

fn week_change(bars: &[alpa_domain::Bar]) -> Option<f64> {
    let last = close(bars.last()?)?;
    let base = close(bars.iter().rev().nth(5)?)?;
    (base > 0.0).then(|| (last / base - 1.0) * 100.0)
}

fn ytd_change(bars: &[alpa_domain::Bar], now: DateTime<Utc>) -> Option<f64> {
    let year = alpa_chart::et_date(now).year();
    let first = bars
        .iter()
        .find(|bar| alpa_chart::et_date(bar.time).year() == year)?;
    let base = close(first)?;
    let last = close(bars.last()?)?;
    (base > 0.0).then(|| (last / base - 1.0) * 100.0)
}

/// Classic floor-trader pivots from the last completed session.
fn pivots(bars: &[alpa_domain::Bar], now: DateTime<Utc>) -> Option<Pivots> {
    let today = alpa_chart::et_date(now);
    let session = bars
        .iter()
        .rev()
        .find(|bar| alpa_chart::et_date(bar.time) < today)?;
    let high = f64::try_from(session.high).ok()?;
    let low = f64::try_from(session.low).ok()?;
    let last = close(session)?;
    let pivot = (high + low + last) / 3.0;
    Some(Pivots {
        s1: 2.0 * pivot - high,
        s2: pivot - (high - low),
        r1: 2.0 * pivot - low,
        r2: pivot + (high - low),
    })
}

async fn fill_fundamentals(row: &mut SymbolSummary, service: &alpa_finnhub::Service, symbol: &str) {
    if let Ok(snapshot) = service.snapshot(symbol).await {
        row.market_cap = snapshot.profile.market_cap;
        // The metric endpoint states monetary values in millions, the same
        // convention as the market cap the profile parser already scales.
        let millions = |key: &str| snapshot.metric(key).map(|value| value * 1_000_000.0);
        row.enterprise_value = millions("enterpriseValue");
        row.cash = millions("totalCash");
        row.debt = millions("totalDebt");
        row.net_margin = snapshot.metric("netProfitMarginTTM");
    }
    if let Ok(target) = service.price_targets(symbol).await {
        row.median_pt = target.target_median;
        row.avg_pt = target.target_mean;
    }
    if let Ok(rows) = service.recommendation(symbol).await {
        // The endpoint returns one row per month, newest first.
        if let Some(latest) = rows.first() {
            row.rating = Some(RatingCounts {
                buy: u32::try_from(latest.strong_buy + latest.buy).unwrap_or(0),
                hold: u32::try_from(latest.hold).unwrap_or(0),
                sell: u32::try_from(latest.sell + latest.strong_sell).unwrap_or(0),
            });
        }
    }
    if let Ok(actions) = service.upgrades(symbol).await {
        row.recent = actions
            .iter()
            .filter_map(|action| {
                let date = action.date()?;
                Some(RatingChange {
                    date,
                    firm: action.company.clone(),
                    action: action.action.clone(),
                    from: action.from_grade.clone(),
                    to: action.to_grade.clone(),
                    reason: None,
                })
            })
            .take(3)
            .collect();
    }
}

async fn next_earnings(
    service: &alpa_finnhub::Service,
    symbol: &str,
    now: DateTime<Utc>,
) -> Option<NextEarnings> {
    let today = today_date(now);
    let rows = service
        .earnings_calendar(
            symbol,
            &today.to_string(),
            &(today + Duration::days(400)).to_string(),
        )
        .await
        .ok()?;
    let next = rows
        .iter()
        .filter_map(|row| {
            let date = chrono::NaiveDate::parse_from_str(row.date.trim(), "%Y-%m-%d").ok()?;
            (date >= today).then_some((date, row))
        })
        .min_by_key(|(date, _)| *date)?;
    Some(NextEarnings {
        date: next.0,
        estimate_revenue: next.1.revenue_estimate,
        estimate_eps: next.1.eps_estimate,
    })
}

/// Recent articles per symbol, newest first.
fn group_news(
    articles: &[alpa_domain::NewsArticle],
    symbols: &[String],
    now: DateTime<Utc>,
) -> HashMap<String, Vec<Item>> {
    let cutoff = now - Duration::days(NEWS_DAYS);
    let mut grouped: HashMap<String, Vec<Item>> = HashMap::new();
    for article in articles {
        if article.published_at < cutoff {
            continue;
        }
        for symbol in &article.symbols {
            let symbol = symbol.to_ascii_uppercase();
            if !symbols.contains(&symbol) {
                continue;
            }
            grouped.entry(symbol).or_default().push(Item {
                date: alpa_chart::et_date(article.published_at),
                headline: article.headline.clone(),
                summary: article.summary.clone(),
            });
        }
    }
    for items in grouped.values_mut() {
        items.sort_by_key(|item| item.date);
        items.reverse();
        items.dedup_by(|left, right| left.headline == right.headline);
    }
    grouped
}

/// The market-wide part of the block.
struct MacroSnapshot {
    eur_usd: Metric,
    spy: Pair,
    qqq: Pair,
    soxx: Pair,
    vix: Metric,
    us10y: Metric,
    wti: Metric,
}

async fn macro_snapshot(
    request: &Request<'_>,
    client: &AlpacaClient,
    cache: &BarsCache,
) -> MacroSnapshot {
    let now = Utc::now();
    let mut snapshot = MacroSnapshot {
        eur_usd: Metric::default(),
        spy: Pair::default(),
        qqq: Pair::default(),
        soxx: Pair::default(),
        vix: Metric::default(),
        us10y: Metric::default(),
        wti: Metric::default(),
    };
    let fred = alpa_fred::FredClient::discover();
    let macro_data = fred.macro_data(now).await;
    snapshot.vix = Metric {
        value: macro_data.vix,
        date: macro_data.latest.get("VIXCLS").copied(),
    };
    snapshot.us10y = Metric {
        value: macro_data.risk_free.map(|rate| rate * 100.0),
        date: macro_data.latest.get("DGS10").copied(),
    };
    snapshot.wti = Metric {
        value: macro_data.wti,
        date: macro_data.latest.get("DCOILWTICO").copied(),
    };
    snapshot.eur_usd = Metric {
        value: macro_data.eur_usd,
        date: macro_data.latest.get("DEXUSEU").copied(),
    };
    for (symbol, target) in [("SPY", 0u8), ("QQQ", 1), ("SOXX", 2)] {
        let bars = load_bars(client, cache, symbol, request.feed).await;
        let pair = Pair {
            price: bars.last().and_then(close),
            day: bars
                .last()
                .zip(bars.iter().rev().nth(1))
                .and_then(|(last, previous)| Some((close(last)?, close(previous)?)))
                .filter(|(_, previous)| *previous > 0.0)
                .map(|(last, previous)| (last / previous - 1.0) * 100.0),
            week: week_change(&bars),
        };
        match target {
            0 => snapshot.spy = pair,
            1 => snapshot.qqq = pair,
            _ => snapshot.soxx = pair,
        }
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn decimal(value: f64) -> rust_decimal::Decimal {
        rust_decimal::Decimal::try_from(value).expect("decimal")
    }

    fn bar(day: u32, close: f64) -> alpa_domain::Bar {
        alpa_domain::Bar {
            time: Utc.with_ymd_and_hms(2026, 12, day, 14, 30, 0).unwrap(),
            open: decimal(close),
            high: decimal(close + 2.0),
            low: decimal(close - 2.0),
            close: decimal(close),
            volume: 1_000,
            trade_count: None,
            vwap: None,
        }
    }

    fn bars(closes: &[f64]) -> Vec<alpa_domain::Bar> {
        closes
            .iter()
            .enumerate()
            .map(|(index, close)| bar(1 + index as u32, *close))
            .collect()
    }

    #[test]
    fn a_week_is_five_sessions_back() {
        let bars = bars(&[100.0, 101.0, 102.0, 103.0, 104.0, 105.0, 110.0]);
        // Five sessions before the last close (110) is 101, so +8.91%.
        assert!((week_change(&bars).unwrap() - (110.0 / 101.0 - 1.0) * 100.0).abs() < 1e-9);
        assert!(
            week_change(&bars[..5]).is_none(),
            "a short series has no week"
        );
    }

    #[test]
    fn pivots_use_the_last_completed_session() {
        let now = Utc.with_ymd_and_hms(2026, 12, 20, 14, 0, 0).unwrap();
        let bars = vec![bar(18, 100.0), bar(19, 110.0)];
        let pivots = pivots(&bars, now).expect("a completed session");
        // H=112, L=108, C=110 -> P=110; S1=108, R1=112, S2=106, R2=114.
        assert!((pivots.s1 - 108.0).abs() < 1e-9);
        assert!((pivots.r1 - 112.0).abs() < 1e-9);
        assert!((pivots.s2 - 106.0).abs() < 1e-9);
        assert!((pivots.r2 - 114.0).abs() < 1e-9);
    }

    #[test]
    fn a_session_that_never_closed_has_no_pivots() {
        let now = Utc.with_ymd_and_hms(2026, 12, 19, 14, 0, 0).unwrap();
        let bars = vec![bar(19, 110.0)];
        assert!(pivots(&bars, now).is_none());
    }
}
