//! Provider-neutral news probes for the CLI.

use alpa_client::{AlpacaClient, Auth, Error, ResolveOptions};
use alpa_domain::{merge_news, NewsArticle, Symbol};
use alpa_tradingview::TvError;

pub async fn news(
    options: &ResolveOptions,
    symbol: Option<&str>,
    alpaca: bool,
    tradingview: bool,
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
