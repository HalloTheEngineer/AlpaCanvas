//! The copyable watchlist summary on the command line.

use alpa_client::{Error, Paths, ResolveOptions};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct UiFile {
    #[serde(default)]
    watchlists: Vec<UiList>,
    #[serde(default)]
    layout: UiLayout,
    /// The chart's provider, so the block's technicals describe the candles
    /// the desktop app is drawing.
    #[serde(default)]
    market_data: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UiList {
    #[serde(default)]
    name: String,
    #[serde(default)]
    symbols: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct UiLayout {
    #[serde(default)]
    watchlist: String,
}

/// What the command line passes in.
pub struct SummaryArgs<'a> {
    pub watchlist: Option<&'a str>,
    pub json: bool,
    /// Print provider headlines instead of compressing them with the model.
    pub no_llm: bool,
}

/// The selected list and the bars source the desktop app uses.
///
/// `name` picks a list by name; empty means the list the desktop app last had
/// open, and failing that the first one.
fn saved_list(
    options: &ResolveOptions,
    name: Option<&str>,
) -> Result<(Vec<String>, crate::summary::BarsSource), Error> {
    let path = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
        .root()
        .join("ui.toml");
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return Err(Error::Config(format!(
            "no saved watchlists at {}; open the desktop app once",
            path.display()
        )));
    };
    let file = toml::from_str::<UiFile>(&raw)
        .map_err(|error| Error::Config(format!("ui.toml is invalid: {error}")))?;
    let wanted = name.unwrap_or(file.layout.watchlist.as_str()).trim();
    let list = if wanted.is_empty() {
        file.watchlists.first()
    } else {
        file.watchlists
            .iter()
            .find(|list| list.name.eq_ignore_ascii_case(wanted))
    };
    let Some(list) = list else {
        let names = file
            .watchlists
            .iter()
            .map(|list| list.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(Error::Config(format!(
            "no watchlist named \"{wanted}\"; saved lists: {names}"
        )));
    };
    let source = file
        .market_data
        .as_deref()
        .map(crate::summary::BarsSource::from_config)
        .unwrap_or_default();
    Ok((list.symbols.clone(), source))
}

pub async fn run(options: &ResolveOptions, pos: SummaryArgs<'_>) -> Result<(), Error> {
    let (symbols, bars_source) = saved_list(options, pos.watchlist)?;
    if symbols.is_empty() {
        return Err(Error::Config(
            "the selected watchlist has no symbols".to_string(),
        ));
    }
    let monitor = std::sync::Arc::new(alpa_client::NetworkMonitor::new());
    // The command has no watchlist on screen; prices come from the snapshot.
    let watch_quotes = std::collections::HashMap::new();
    let request = crate::summary::collect::Request {
        symbols: &symbols,
        options,
        feed: alpa_domain::Feed::Iex,
        monitor,
        compress_news: !pos.no_llm && !pos.json,
        watch_quotes: &watch_quotes,
        bars_source,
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
