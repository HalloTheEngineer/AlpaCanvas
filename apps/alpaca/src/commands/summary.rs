//! The copyable watchlist summary on the command line.

use alpa_client::{Error, ResolveOptions};
/// What the command line passes in.
pub struct SummaryArgs<'a> {
    pub watchlist: Option<&'a str>,
    pub json: bool,
    /// Print provider headlines instead of compressing them with the model.
    pub no_llm: bool,
}

pub async fn run(options: &ResolveOptions, pos: SummaryArgs<'_>) -> Result<(), Error> {
    let (symbols, bars_source) = saved_list(options, pos.watchlist)?;
    if symbols.is_empty() {
        return Err(Error::Config(
            "the selected watchlist has no symbols".to_string(),
        ));
    }
    let monitor = std::sync::Arc::new(alpa_client::NetworkMonitor::new());
    let services =
        crate::summary::collect::Services::discover(options, &monitor).map_err(Error::Config)?;
    // The command has no watchlist on screen; prices come from the snapshot.
    let watch_quotes = std::collections::HashMap::new();
    let request = crate::summary::collect::Request {
        symbols: &symbols,
        options,
        feed: alpa_domain::Feed::Iex,
        compress_news: !pos.no_llm && !pos.json,
        watch_quotes: &watch_quotes,
        bars_source,
        services: &services,
    };
    let (summary, coverage) = crate::summary::collect::build(&request)
        .await
        .map_err(Error::Config)?;
    let text = crate::summary::format::render(&summary);
    if pos.json {
        let body = serde_json::json!({
            "watchlist": { "symbols": symbols },
            "bars_source": match bars_source {
                crate::summary::BarsSource::Alpaca => "alpaca",
                crate::summary::BarsSource::TradingView => "tradingview",
            },
            "missing": text.matches(crate::summary::format::MISSING).count(),
            "coverage": {
                "news_items": coverage.news_items,
                "news_error": coverage.news_error,
                "targets_error": coverage.targets_error,
                "targets_fallback": coverage.targets_fallback,
                "sec_errors": coverage.sec_errors,
                "bars_stale": coverage.bars_stale,
            },
            "text": text,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&body).unwrap_or_default()
        );
    } else {
        println!("{text}");
    }
    Ok(())
}
/// The selected list and the bars source the desktop app uses.
fn saved_list(
    options: &ResolveOptions,
    name: Option<&str>,
) -> Result<(Vec<String>, crate::summary::BarsSource), Error> {
    let catalog = crate::settings::Catalog::load(options)?;
    let (_, symbols) = catalog.select(name)?;
    Ok((
        symbols,
        crate::summary::BarsSource::from_config(catalog.market_data()),
    ))
}
