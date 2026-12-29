//! Read the fields the summary needs.
//!
//! Every field comes from a source that was actually queried, and every value
//! that has an observation date carries it. A provider that is not configured,
//! is rate-limited, or answers without a field leaves that field `None`, which
//! renders as `N/A`; nothing here derives a number from a different one. One
//! symbol failing does not fail the block.

use super::news::{self, Item};
use super::{
    BarsSource, Metric, NextEarnings, Pair, Pivots, RatingChange, RatingCounts, Session, Summary,
    SymbolSummary,
};
use alpa_client::{
    AlpacaClient, Auth, BarsCache, BarsQuery, NetworkMonitor, NetworkTap, ResolveOptions,
};
use alpa_domain::{Bar, Feed, Symbol, Timeframe};
use chrono::{DateTime, Duration, Utc};
use std::collections::HashMap;
use std::sync::Arc;

/// How many days of news a section carries.
const NEWS_DAYS: i64 = 14;
/// How far ahead the event list looks.
const EVENTS_DAYS: i64 = 14;
/// A symbol with fewer items than this is asked about on its own.
const NEWS_TOPUP_BELOW: usize = 5;
/// The most symbols one build asks about separately.
const NEWS_TOPUP_LIMIT: usize = 6;

pub(crate) struct Request<'a> {
    pub(crate) symbols: &'a [String],
    pub(crate) options: &'a ResolveOptions,
    pub(crate) feed: Feed,
    /// Whether the news bullets may be compressed by the configured model.
    pub(crate) compress_news: bool,
    /// The quotes the watchlist is showing, keyed by symbol. The block uses
    /// them so a row and its section never disagree.
    pub(crate) watch_quotes: &'a HashMap<String, QuoteInput>,
    /// Which provider's daily bars the technical line describes. The chart's
    /// provider is the one on screen, so the block follows it.
    pub(crate) bars_source: BarsSource,
    /// The provider clients, built once by the caller.
    pub(crate) services: &'a Services,
}

/// One quote as the watchlist displays it: the regular price, the regular
/// change, and the pre- or after-hours change.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct QuoteInput {
    pub(crate) price: Option<f64>,
    pub(crate) daily: Option<f64>,
    pub(crate) extended: Option<f64>,
}

/// Keyed fundamentals, analyst ratings and the earnings calendar.
#[async_trait::async_trait]
pub(crate) trait FundamentalsSource: Send + Sync {
    async fn snapshot(&self, symbol: &str) -> Option<alpa_finnhub::Snapshot>;
    async fn earnings(
        &self,
        symbol: &str,
        from: &str,
        to: &str,
    ) -> Vec<alpa_finnhub::EarningsCalendar>;
    async fn price_targets(
        &self,
        symbol: &str,
    ) -> alpa_finnhub::Result<alpa_finnhub::PriceTargetConsensus>;
    async fn recommendation(
        &self,
        symbol: &str,
    ) -> alpa_finnhub::Result<Vec<alpa_finnhub::Recommendation>>;
    async fn upgrades(&self, symbol: &str) -> alpa_finnhub::Result<Vec<alpa_finnhub::Upgrade>>;
}

#[async_trait::async_trait]
impl FundamentalsSource for alpa_finnhub::Service {
    async fn snapshot(&self, symbol: &str) -> Option<alpa_finnhub::Snapshot> {
        alpa_finnhub::Service::snapshot(self, symbol).await.ok()
    }

    async fn earnings(
        &self,
        symbol: &str,
        from: &str,
        to: &str,
    ) -> Vec<alpa_finnhub::EarningsCalendar> {
        self.earnings_calendar(symbol, from, to)
            .await
            .unwrap_or_default()
    }

    async fn price_targets(
        &self,
        symbol: &str,
    ) -> alpa_finnhub::Result<alpa_finnhub::PriceTargetConsensus> {
        alpa_finnhub::Service::price_targets(self, symbol).await
    }

    async fn recommendation(
        &self,
        symbol: &str,
    ) -> alpa_finnhub::Result<Vec<alpa_finnhub::Recommendation>> {
        alpa_finnhub::Service::recommendation(self, symbol).await
    }

    async fn upgrades(&self, symbol: &str) -> alpa_finnhub::Result<Vec<alpa_finnhub::Upgrade>> {
        alpa_finnhub::Service::upgrades(self, symbol).await
    }
}

/// The provider clients one block uses, built once at the edge.
///
/// `build` used to construct each client itself, which hid where the
/// credentials and caches came from and left no way to substitute a source.
/// The shell and the command line now build this bundle and pass it in.
pub(crate) struct Services {
    pub(crate) alpaca: Arc<dyn alpa_client::MarketData>,
    pub(crate) finnhub: Option<std::sync::Arc<dyn FundamentalsSource>>,
    pub(crate) sec: std::sync::Arc<dyn filings::FilingsSource>,
}

impl Services {
    pub(crate) fn discover(
        options: &ResolveOptions,
        monitor: &Arc<NetworkMonitor>,
    ) -> Result<Self, String> {
        let auth = Auth::resolve(options).map_err(|error| {
            let mut message = error.to_string();
            if let Some(hint) = error.hint() {
                message.push_str(" — ");
                message.push_str(hint);
            }
            message
        })?;
        let alpaca = AlpacaClient::with_network(auth, NetworkTap::new(monitor))
            .map_err(|error| error.to_string())?;
        let finnhub = crate::fundamentals::load_key(options)
            .ok()
            .flatten()
            .and_then(|key| alpa_finnhub::Service::discover(key).ok())
            .map(|service| std::sync::Arc::new(service) as std::sync::Arc<dyn FundamentalsSource>);
        Ok(Self {
            alpaca: std::sync::Arc::new(alpaca),
            finnhub,
            sec: std::sync::Arc::new(alpa_sec::SecClient::discover()),
        })
    }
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
    let client = request.services.alpaca.as_ref();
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
    // The chart's provider is the one on screen, so its bars describe the
    // technical line. Alpaca is read only for the symbols TradingView could not
    // answer, and for the whole list when it is the source.
    let mut bars = HashMap::new();
    let mut technicals = HashMap::new();
    if request.bars_source == BarsSource::TradingView {
        for (symbol, series) in tradingview::daily_bars(&symbols, BAR_LIMIT as usize).await {
            if let Some(tech) = tech_from_bars(&symbol, &series) {
                technicals.insert(symbol.clone(), tech);
                bars.insert(symbol, series);
            }
        }
    }
    let remaining = symbols
        .iter()
        .filter(|symbol| !bars.contains_key(*symbol))
        .cloned()
        .collect::<Vec<_>>();
    if !remaining.is_empty() {
        technicals.extend(technical_rows(client, &remaining, request.feed, &cache).await);
        bars.extend(load_bars(client, &cache, &remaining, request.feed, now).await);
    }
    let macro_snapshot = macro_snapshot(request, client, &bars).await;
    let finnhub = request.services.finnhub.as_deref();
    let sec = &request.services.sec;
    let (mut articles, news_error) = fetch_news(client, &symbols).await;
    coverage.news_error = news_error;
    let mut news_by_symbol = group_news(&articles, &symbols, now);
    // The batch is one request for the whole list, so a busy ticker can crowd
    // out a quiet one; a symbol with few items is asked about on its own.
    let thin = symbols
        .iter()
        .filter(|symbol| {
            news_by_symbol
                .get(*symbol)
                .is_none_or(|items| items.len() < NEWS_TOPUP_BELOW)
        })
        .take(NEWS_TOPUP_LIMIT)
        .cloned()
        .collect::<Vec<_>>();
    if !thin.is_empty() {
        let mut topped = false;
        for symbol in &thin {
            if let Ok(mut more) = client.news(&[Symbol::from(symbol.as_str())], 50).await {
                articles.append(&mut more);
                topped = true;
            }
        }
        if topped {
            news_by_symbol = group_news(&articles, &symbols, now);
        }
    }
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
        let crypto = alpa_domain::Market::from_symbol(symbol).is_crypto();
        let mut row = SymbolSummary {
            symbol: symbol.clone(),
            crypto,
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
        // A bar older than the last session that should have one is stale, and
        // the block says which session it really covers.
        if let Some(day) = row.bars_date {
            coverage.bars_stale |= day < last_completed_session(today, session);
        }
        // A crypto pair has no filings and no earnings; asking would cost a
        // request and answer nothing.
        if !crypto {
            // One SEC read serves cash, debt, and both trailing multiples.
            let filings = read_filings(sec.as_ref(), symbol, now).await;
            if let Some(service) = finnhub {
                fill_fundamentals(&mut row, service, symbol, &mut coverage).await;
                if let Some(next) = next_earnings(service, symbol, now).await {
                    row.next_earnings = Some(next);
                }
            }
            apply_filings(&mut row, filings, &mut coverage, today);
        }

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
            None => news::verbatim(&items),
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

async fn fill_fundamentals(
    row: &mut SymbolSummary,
    service: &dyn FundamentalsSource,
    symbol: &str,
    coverage: &mut Coverage,
) {
    if let Some(snapshot) = service.snapshot(symbol).await {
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
    service: &dyn FundamentalsSource,
    symbol: &str,
    now: DateTime<Utc>,
) -> Option<NextEarnings> {
    let today = alpa_chart::et_date(now);
    let rows = service
        .earnings(
            symbol,
            &today.to_string(),
            &(today + Duration::days(400)).to_string(),
        )
        .await;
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
    client: &dyn alpa_client::MarketData,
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
        // A template headline ("stock was the subject of a report") says
        // nothing to compress; it is dropped unless its body explains the move.
        if news::item_is_vague(&article.headline, &article.summary) {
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
    client: &dyn alpa_client::MarketData,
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

mod bars;
mod filings;
mod ratings;
#[cfg(test)]
mod tests;
mod tradingview;

use bars::{
    close, last_completed_session, load_bars, pivots, tech_from_bars, technical_rows, week_change,
    ytd_change, BAR_LIMIT,
};
use filings::{apply_filings, read_filings};
use tradingview::{fill_targets, tradingview_news};
