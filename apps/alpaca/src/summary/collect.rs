//! Read the fields the summary needs.
//!
//! Every field comes from a source that was actually queried, and every value
//! that has an observation date carries it. A provider that is not configured,
//! is rate-limited, or answers without a field leaves that field `None`, which
//! renders as `N/A`; nothing here derives a number from a different one. One
//! symbol failing does not fail the block.

use super::news::{self, Item};
use super::{
    Metric, NextEarnings, Pair, Pivots, RatingChange, RatingCounts, Session, Summary, SymbolSummary,
};
use alpa_client::{
    AlpacaClient, Auth, BarKey, BarsCache, BarsQuery, NetworkMonitor, NetworkTap, ResolveOptions,
};
use alpa_domain::{Adjustment, Bar, Feed, Symbol, Timeframe};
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
    /// The quotes the watchlist is showing, keyed by symbol. The block uses
    /// them so a row and its section never disagree.
    pub(crate) watch_quotes: &'a HashMap<String, QuoteInput>,
}

/// One quote as the watchlist displays it: the regular price, the regular
/// change, and the pre- or after-hours change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct QuoteInput {
    pub(crate) price: Option<f64>,
    pub(crate) daily: Option<f64>,
    pub(crate) extended: Option<f64>,
}

/// What the block could not read, for the preview's status line. The block
/// itself stays honest with `N/A`; this says why.
#[derive(Clone, Debug, Default)]
pub(crate) struct Coverage {
    pub(crate) news_items: usize,
    pub(crate) news_error: Option<String>,
    pub(crate) targets_error: Option<String>,
    /// True when the consensus came from TradingView instead of the plan-gated
    /// provider endpoint.
    pub(crate) targets_fallback: bool,
    /// Symbols whose cash or debt needed the SEC fallback and did not get it.
    pub(crate) sec_errors: usize,
    /// True when the newest bar is older than the session it should cover.
    pub(crate) bars_stale: bool,
}

/// Build the whole block. An empty symbol list still produces a valid block.
pub(crate) async fn build(request: &Request<'_>) -> Result<(Summary, Coverage), String> {
    let symbols = request
        .symbols
        .iter()
        .map(|symbol| symbol.trim().to_ascii_uppercase())
        .filter(|symbol| !symbol.is_empty())
        .collect::<Vec<_>>();
    let now = Utc::now();
    let session = Session::at(now);
    let today = alpa_chart::et_date(now);
    let client = client(request.options, &request.monitor)?;
    let cache = BarsCache::discover();
    let mut coverage = Coverage::default();

    let snapshots = client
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
    let bars = load_bars(&client, &cache, &symbols, request.feed, now).await;
    let macro_snapshot = macro_snapshot(request, &client, &bars).await;
    let finnhub = finnhub(request.options);
    let sec = alpa_sec::SecClient::discover();
    let (articles, news_error) = fetch_news(&client, &symbols).await;
    coverage.news_error = news_error;
    let news_by_symbol = group_news(&articles, &symbols, now);
    coverage.news_items = news_by_symbol.values().map(Vec::len).sum();
    let model = if request.compress_news {
        model(request.options)
    } else {
        None
    };

    let mut rows = Vec::new();
    let mut events = Vec::new();
    for symbol in &symbols {
        let series = bars.get(symbol).cloned().unwrap_or_default();
        let snapshot = snapshots.get(symbol);
        let mut row = SymbolSummary {
            symbol: symbol.clone(),
            bars_date: series.last().map(|bar| alpa_chart::et_date(bar.time)),
            ..SymbolSummary::default()
        };
        // The watchlist's own quote wins, so the section shows the number on
        // screen; without one, the session's regular price is rebuilt from the
        // snapshot and the bars.
        if !apply_watch_quote(&mut row, request.watch_quotes.get(symbol)) {
            let (price, day, extended) = session_quote(
                session,
                &series,
                today,
                snapshot.and_then(|quote| quote.price).and_then(float),
                snapshot.and_then(|quote| quote.prev_close).and_then(float),
            );
            row.price = price;
            row.perf_1d = day;
            row.extended = extended;
        }
        if row.perf_1d.is_none() {
            row.perf_1d = technicals.get(symbol).and_then(|tech| tech.day);
        }
        if let Some(tech) = technicals.get(symbol) {
            row.perf_1m = tech.return_1m;
            row.low_52w = tech.low_52w;
            row.high_52w = tech.high_52w;
            row.rsi = tech.rsi;
            row.rel_vol = tech.rel_vol;
            row.vs_sma50 = tech.vs_sma50;
            row.vs_sma200 = tech.vs_sma200;
        }
        row.perf_1w = week_change(&series);
        row.perf_ytd = ytd_change(&series, now);
        row.pivots = pivots(&series, now);
        if let Some(tech) = technicals.get(symbol) {
            if let Some(day) = tech.last_bar {
                // A bar older than the last trading session is stale, and the
                // block says which session it really covers.
                coverage.bars_stale |= day < today;
            }
        }
        // One SEC read serves cash, debt, and both trailing multiples.
        let filings = read_filings(&sec, symbol, now).await;
        if let Some(service) = finnhub.as_ref() {
            fill_fundamentals(&mut row, service, symbol, &mut coverage).await;
            if let Some(next) = next_earnings(service, symbol, now).await {
                row.next_earnings = Some(next);
            }
        }
        apply_filings(&mut row, filings, &mut coverage, today);

        let mut items = news_by_symbol.get(symbol).cloned().unwrap_or_default();
        if items.is_empty() {
            // The documented Alpaca feed sometimes has nothing for a ticker;
            // TradingView headlines are the fallback, still dated.
            items = tradingview_news(symbol, now).await;
        }
        // The provider's analyst actions are plan-gated; a statement of the
        // action in the news is the same fact with a date.
        if row.recent.is_empty() {
            row.recent = ratings::from_news(&items);
        }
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
    for kind in [
        alpa_client::ActionKind::Dividend,
        alpa_client::ActionKind::Split,
    ] {
        let Ok(page) = client
            .corporate_actions_window(
                Some(&symbols),
                kind,
                today,
                today + Duration::days(EVENTS_DAYS),
            )
            .await
        else {
            continue;
        };
        for action in page.actions {
            let detail = match kind {
                alpa_client::ActionKind::Dividend => action
                    .rate
                    .map(|rate| format!(" ex-dividend ({rate:.2})"))
                    .unwrap_or_else(|| " ex-dividend".to_string()),
                alpa_client::ActionKind::Split => match (action.new_rate, action.old_rate) {
                    (Some(new), Some(old)) if old != 0.0 => format!(" split {new}:{old}"),
                    _ => " split".to_string(),
                },
            };
            events.push(format!("{}: {}{detail}", action.ex_date, action.symbol));
        }
    }
    events.sort();

    // The provider's price-target endpoint is plan-gated, and its earnings
    // dates can drift from the company's own announcement; the public scanner
    // answers both for the whole list in one call.
    fill_targets(&mut rows, &mut coverage).await;

    // Earnings events are built once the date is final, so the list and the
    // section never name different days.
    for row in &rows {
        let Some(next) = row.next_earnings else {
            continue;
        };
        if next.date < today || next.date > today + Duration::days(EVENTS_DAYS) {
            continue;
        }
        let suffix = next
            .slot
            .map(|slot| format!(", {slot}"))
            .unwrap_or_default();
        events.push(format!(
            "{}: {} earnings (est_eps={}{suffix})",
            next.date,
            row.symbol,
            next.estimate_eps
                .map(|eps| format!("{eps:.2}"))
                .unwrap_or_else(|| "N/A".to_string())
        ));
    }

    Ok((
        Summary {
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
        },
        coverage,
    ))
}

/// Put the watchlist's quote on the row. False when there is no price to use.
fn apply_watch_quote(row: &mut SymbolSummary, quote: Option<&QuoteInput>) -> bool {
    let Some(quote) = quote.filter(|quote| quote.price.is_some()) else {
        return false;
    };
    row.price = quote.price;
    row.perf_1d = quote.daily;
    row.extended = quote.extended;
    true
}

/// The regular-session price, its change, and the extended-hours change.
///
/// The headline price is the regular-session one, as the watchlist shows it:
/// the live trade while the session is open, the closing price after it. The
/// latest trade only feeds the pre- or after-hours change, so an after-hours
/// print never poses as the day's close.
fn session_quote(
    session: Session,
    bars: &[Bar],
    today: chrono::NaiveDate,
    trade: Option<f64>,
    prev_close: Option<f64>,
) -> (Option<f64>, Option<f64>, Option<f64>) {
    let completed = || {
        bars.iter()
            .rev()
            .filter(|bar| alpa_chart::et_date(bar.time) < today)
    };
    let last_close = completed().next().and_then(close).or(prev_close);
    let previous_close = completed().nth(1).and_then(close);
    let today_close = bars
        .iter()
        .rev()
        .find(|bar| alpa_chart::et_date(bar.time) == today)
        .and_then(close);
    let change = |price: Option<f64>, base: Option<f64>| match (price, base) {
        (Some(price), Some(base)) if base > 0.0 => Some((price / base - 1.0) * 100.0),
        _ => None,
    };
    match session {
        Session::Regular => (trade, change(trade, last_close), None),
        Session::PreMarket => (
            last_close,
            change(last_close, previous_close),
            change(trade, last_close),
        ),
        Session::AfterHours => {
            let close_today = today_close.or(last_close);
            (
                close_today,
                change(close_today, last_close),
                change(trade, close_today),
            )
        }
        Session::Closed => (last_close, change(last_close, previous_close), None),
    }
}

fn float(value: rust_decimal::Decimal) -> Option<f64> {
    f64::try_from(value).ok()
}

fn close(bar: &Bar) -> Option<f64> {
    f64::try_from(bar.close).ok()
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
    last_bar: Option<chrono::NaiveDate>,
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
                    last_bar: None,
                },
            )
        })
        .collect()
}

/// Daily bars for the whole list: fresh cache hits, then one batched fetch.
///
/// Freshness matters more than the network here: a cached series from an older
/// session would report yesterday's change as today's. The window is the one
/// the screener uses for the same data.
async fn load_bars(
    client: &AlpacaClient,
    cache: &BarsCache,
    symbols: &[String],
    feed: Feed,
    now: DateTime<Utc>,
) -> HashMap<String, Vec<Bar>> {
    let query = BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, feed);
    let mut series = HashMap::new();
    let mut missing = Vec::new();
    for symbol in symbols {
        let key = BarKey::new(symbol, query.timeframe, query.feed, Adjustment::All);
        match cache.load(&key) {
            Some(cached)
                if cached.bars.len() >= 2
                    && now
                        .signed_duration_since(cached.fetched_at)
                        .to_std()
                        .is_ok_and(|age| age <= alpa_screener::CACHE_TTL) =>
            {
                // A cache hit can hold the chart's longer history; only the
                // window this build asked for is used.
                let limit = query.limit as usize;
                let start = cached.bars.len().saturating_sub(limit);
                series.insert(symbol.clone(), cached.bars[start..].to_vec());
            }
            _ => missing.push(Symbol::from(symbol.as_str())),
        }
    }
    if missing.is_empty() {
        return series;
    }
    let Ok(fetched) = client.bars_multi(&missing, &query).await else {
        return series;
    };
    for (symbol, bars) in fetched {
        if bars.is_empty() {
            continue;
        }
        let key = BarKey::new(&symbol, query.timeframe, query.feed, Adjustment::All);
        if let Err(error) = cache.save(&key, &bars, Utc::now()) {
            tracing::debug!(%error, %symbol, "bars cache write failed");
        }
        series.insert(symbol.to_ascii_uppercase(), bars);
    }
    series
}

fn week_change(bars: &[Bar]) -> Option<f64> {
    let last = close(bars.last()?)?;
    let base = close(bars.iter().rev().nth(5)?)?;
    (base > 0.0).then(|| (last / base - 1.0) * 100.0)
}

/// Year to date: the last close of the previous year against the newest close.
///
/// A series that does not reach back that far has no year-to-date figure; its
/// first bar is the listing, not January, and calling it YTD would overstate.
fn ytd_change(bars: &[Bar], now: DateTime<Utc>) -> Option<f64> {
    let year = alpa_chart::et_date(now).year();
    let base = bars
        .iter()
        .rev()
        .find(|bar| alpa_chart::et_date(bar.time).year() < year)
        .and_then(close)?;
    let last = close(bars.last()?)?;
    (base > 0.0).then(|| (last / base - 1.0) * 100.0)
}

/// Classic floor-trader pivots from the last completed session.
fn pivots(bars: &[Bar], now: DateTime<Utc>) -> Option<Pivots> {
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

async fn fill_fundamentals(
    row: &mut SymbolSummary,
    service: &alpa_finnhub::Service,
    symbol: &str,
    coverage: &mut Coverage,
) {
    if let Ok(snapshot) = service.snapshot(symbol).await {
        row.market_cap = snapshot.profile.market_cap;
        // The metric endpoint states monetary values in millions, the same
        // convention as the market cap the profile parser already scales.
        let millions = |key: &str| snapshot.metric(key).map(|value| value * 1_000_000.0);
        row.enterprise_value = millions("enterpriseValue");
        row.cash = millions("totalCash");
        row.debt = millions("totalDebt");
        row.net_margin = snapshot.metric("netProfitMarginTTM");
        row.pe_ttm = snapshot.metric("peTTM").filter(|value| *value > 0.0);
        if row.pe_ttm.is_some() {
            // The provider does not date its multiple; it says so.
            row.pe_ttm_basis = Some(super::Basis::Provider);
        }
    }
    match service.price_targets(symbol).await {
        Ok(target) => {
            row.median_pt = target.target_median;
            row.avg_pt = target.target_mean;
        }
        Err(error) => {
            if coverage.targets_error.is_none() {
                coverage.targets_error = Some(error.to_string());
            }
        }
    }
    if let Ok(rows) = service.recommendation(symbol).await {
        // The endpoint returns one row per month, newest first.
        if let Some(latest) = rows.first() {
            row.rating = Some(RatingCounts {
                buy: u32::try_from(latest.strong_buy + latest.buy).unwrap_or(0),
                hold: u32::try_from(latest.hold).unwrap_or(0),
                sell: u32::try_from(latest.sell + latest.strong_sell).unwrap_or(0),
            });
            row.rating_period =
                chrono::NaiveDate::parse_from_str(latest.period.trim(), "%Y-%m-%d").ok();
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
                    to: action.to_grade.clone(),
                    from: action.from_grade.clone(),
                    reason: None,
                    target: false,
                })
            })
            .take(3)
            .collect();
    }
}

/// The next report and the slot it is expected in.
async fn next_earnings(
    service: &alpa_finnhub::Service,
    symbol: &str,
    now: DateTime<Utc>,
) -> Option<NextEarnings> {
    let today = alpa_chart::et_date(now);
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
        slot: slot_code(&next.1.hour),
    })
}

/// The provider's slot, as the three codes a reader knows.
fn slot_code(hour: &str) -> Option<&'static str> {
    match hour.trim().to_ascii_lowercase().as_str() {
        "bmo" => Some("bmo"),
        "amc" => Some("amc"),
        "dmh" => Some("dmh"),
        _ => None,
    }
}

/// Recent articles for the whole list. A batch that fails or answers nothing is
/// retried per symbol, and the error is kept for the status line.
async fn fetch_news(
    client: &AlpacaClient,
    symbols: &[String],
) -> (Vec<alpa_domain::NewsArticle>, Option<String>) {
    let all = symbols
        .iter()
        .map(|symbol| Symbol::from(symbol.as_str()))
        .collect::<Vec<_>>();
    let mut error = None;
    let batch = match client.news(&all, 50).await {
        Ok(articles) if !articles.is_empty() => return (articles, None),
        Ok(_) => None,
        Err(failure) => {
            error = Some(failure.to_string());
            None
        }
    };
    if let Some(articles) = batch {
        return (articles, error);
    }
    let mut articles = Vec::new();
    for symbol in symbols {
        match client.news(&[Symbol::from(symbol.as_str())], 10).await {
            Ok(mut rows) => articles.append(&mut rows),
            Err(failure) => {
                if error.is_none() {
                    error = Some(failure.to_string());
                }
            }
        }
    }
    (articles, error)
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
    bars: &HashMap<String, Vec<Bar>>,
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
    let macro_data = alpa_fred::FredClient::discover().macro_data(now).await;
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
        let series = match bars.get(symbol) {
            Some(series) => series.clone(),
            None => {
                // An index outside the list is fetched on its own.
                let query = BarsQuery::recent(Timeframe::Day1, BAR_LIMIT, request.feed);
                client
                    .bars(&Symbol::from(symbol), &query)
                    .await
                    .unwrap_or_default()
            }
        };
        let pair = Pair {
            price: series.last().and_then(close),
            day: series
                .last()
                .zip(series.iter().rev().nth(1))
                .and_then(|(last, previous)| Some((close(last)?, close(previous)?)))
                .filter(|(_, previous)| *previous > 0.0)
                .map(|(last, previous)| (last / previous - 1.0) * 100.0),
            week: week_change(&series),
        };
        match target {
            0 => snapshot.spy = pair,
            1 => snapshot.qqq = pair,
            _ => snapshot.soxx = pair,
        }
    }
    snapshot
}

mod filings;
mod ratings;
#[cfg(test)]
mod tests;
mod tradingview;

use filings::{apply_filings, read_filings};
use tradingview::{fill_targets, tradingview_news};
