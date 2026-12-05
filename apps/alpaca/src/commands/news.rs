//! Provider-neutral news probes for the CLI.

use alpa_client::{AlpacaClient, Auth, Error, Paths, ResolveOptions};
use alpa_domain::{merge_news, NewsArticle, Symbol};
use alpa_feeds::{validate_url, FeedConfig, NoopObserver};
use alpa_tradingview::TvError;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
struct NewsTable {
    #[serde(default)]
    feeds: Vec<FeedConfig>,
}

#[derive(Debug, Deserialize)]
struct UiNewsFile {
    #[serde(default)]
    news: Option<NewsTable>,
}

#[allow(clippy::too_many_arguments)]
pub async fn news(
    options: &ResolveOptions,
    symbol: Option<&str>,
    alpaca: bool,
    tradingview: bool,
    rss: bool,
    feeds: &[String],
    limit: u32,
    json: bool,
) -> Result<(), Error> {
    let mut articles = Vec::new();
    let mut errors = Vec::new();

    if alpaca {
        match alpaca_articles(options, symbol, limit).await {
            Ok(items) => merge_news(&mut articles, items),
            Err(error) => errors.push(format!("Alpaca: {error}")),
        }
    }
    if tradingview {
        match tv_articles(symbol, limit).await {
            Ok(items) => merge_news(&mut articles, items),
            Err(error) => errors.push(format!("TradingView: {error}")),
        }
    }
    if rss {
        match rss_articles(options, feeds).await {
            Ok((items, feed_errors)) => {
                merge_news(&mut articles, items);
                errors.extend(feed_errors);
            }
            Err(error) => errors.push(format!("RSS: {error}")),
        }
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&articles)
                .map_err(|error| Error::Config(error.to_string()))?
        );
    } else if articles.is_empty() {
        println!("No news stories found.");
    } else {
        for article in &articles {
            println!(
                "{}  {} · {}\n  {}",
                article.published_at.format("%Y-%m-%d %H:%M UTC"),
                article.source.label(),
                article.publisher,
                article.headline
            );
            if !article.symbols.is_empty() {
                println!("  {}", article.symbols.join(" "));
            }
            if let Some(url) = &article.url {
                println!("  {url}");
            }
        }
    }
    for error in &errors {
        eprintln!("warning: {error}");
    }
    if articles.is_empty() && !errors.is_empty() {
        return Err(Error::Config(errors.join("; ")));
    }
    Ok(())
}

async fn alpaca_articles(
    options: &ResolveOptions,
    symbol: Option<&str>,
    limit: u32,
) -> Result<Vec<NewsArticle>, Error> {
    let auth = Auth::resolve(options)?;
    let client = AlpacaClient::new(auth)?;
    let symbols = symbol
        .map(|symbol| vec![Symbol::from(symbol)])
        .unwrap_or_default();
    client.news(&symbols, limit).await
}

async fn tv_articles(symbol: Option<&str>, limit: u32) -> Result<Vec<NewsArticle>, TvError> {
    let resolved = match symbol {
        Some(symbol) => Some(alpa_tradingview::news_symbol(symbol).await?),
        None => None,
    };
    let feed = alpa_tradingview::headlines(resolved.as_deref(), limit as usize).await?;
    Ok(feed.articles)
}

async fn rss_articles(
    options: &ResolveOptions,
    feeds: &[String],
) -> Result<(Vec<NewsArticle>, Vec<String>), Error> {
    let configured = configured_feeds(options);
    let feeds = if !feeds.is_empty() {
        feeds
            .iter()
            .map(|url| FeedConfig::from_url(url).map_err(|error| Error::Config(error.to_string())))
            .collect::<Result<Vec<_>, _>>()?
    } else {
        configured
    };
    if feeds.is_empty() {
        return Err(Error::Config(
            "no RSS feeds configured; pass --feed URL or add feeds in Settings".to_string(),
        ));
    }
    let client = reqwest::Client::new();
    let mut etags = HashMap::new();
    Ok(alpa_feeds::fetch_all(&client, &feeds, &mut etags, &NoopObserver).await)
}

fn configured_feeds(options: &ResolveOptions) -> Vec<FeedConfig> {
    let path = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone())
        .root()
        .join("ui.toml");
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(file) = toml::from_str::<UiNewsFile>(&raw) else {
        return Vec::new();
    };
    file.news
        .map(|news| news.feeds)
        .unwrap_or_default()
        .into_iter()
        .filter(|feed| feed.enabled && validate_url(&feed.url).is_ok())
        .take(alpa_feeds::MAX_FEEDS)
        .collect()
}
