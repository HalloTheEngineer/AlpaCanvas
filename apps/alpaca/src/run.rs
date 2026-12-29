//! Command dispatch for the command line.

use crate::cli::*;
use crate::{cache_cli, commands, gui_unavailable, login};
use alpa_client::{EnvSnapshot, Error, Paths, ResolveOptions};

pub(crate) async fn dispatch(cli: Cli) -> Result<(), Error> {
    let Some(command) = cli.command else {
        return Ok(());
    };
    let options = ResolveOptions {
        profile: cli.profile,
        config_dir: cli.config_dir,
        backend: cli.secrets.into(),
        env: EnvSnapshot::from_process(),
    };
    let json = cli.json;

    match command {
        Command::Doctor => commands::doctor(&options, json).await,
        Command::Account => commands::account(&options, json).await,
        Command::Positions => commands::positions(&options, json).await,
        Command::Orders { status } => commands::orders(&options, &status, json).await,
        Command::Bars {
            symbol,
            timeframe,
            limit,
            feed,
            adjustment,
            start,
            end,
        } => {
            commands::bars(
                &options,
                commands::BarsRequest {
                    symbol: &symbol,
                    timeframe: &timeframe,
                    limit,
                    feed: &feed,
                    adjustment: &adjustment,
                    start: start.as_deref(),
                    end: end.as_deref(),
                    as_json: json,
                },
            )
            .await
        }
        Command::Clock => commands::clock(&options, json).await,
        Command::Screen {
            min_cap,
            max_cap,
            min_price,
            max_price,
            min_volume,
            min_change,
            max_change,
            max_pe,
            min_yield,
            min_rsi,
            max_rsi,
            sector,
            sort,
            order,
            limit,
            offset,
            filters,
            provider,
            symbols,
            feed,
            fundamentals,
        } => {
            commands::screen(
                &options,
                commands::ScreenRequest {
                    min_cap: min_cap.as_deref(),
                    max_cap: max_cap.as_deref(),
                    min_price,
                    max_price,
                    min_volume: min_volume.as_deref(),
                    min_change,
                    max_change,
                    max_pe,
                    min_yield,
                    min_rsi,
                    max_rsi,
                    sector: sector.as_deref(),
                    sort: sort.as_deref(),
                    order: &order,
                    limit,
                    offset,
                    provider: &provider,
                    symbols: &symbols,
                    feed: &feed,
                    fundamentals: &fundamentals,
                },
                &filters,
                json,
            )
            .await
        }
        Command::Research {
            symbol,
            model,
            horizon_days,
            horizon_trading_days,
            max_minutes,
            list,
            web_search,
            repair_latest,
            prune,
            keep,
            days,
            dry_run,
            calibrate,
        } => {
            commands::research(
                &options,
                commands::ResearchCliRequest {
                    symbol,
                    model,
                    horizon_days,
                    horizon_trading_days,
                    max_minutes,
                    list,
                    web_search,
                    repair_latest,
                    prune,
                    keep,
                    days,
                    dry_run,
                    calibrate,
                },
                json,
            )
            .await
        }
        Command::Verify {
            symbol,
            feed,
            timeout,
            require_stream,
        } => commands::verify(&options, &symbol, &feed, timeout, require_stream, json).await,
        Command::Watch {
            symbols,
            count,
            trades,
            bars,
            quotes,
            feed,
        } => commands::watch(&options, &symbols, count, trades, bars, quotes, &feed).await,
        Command::Login {
            oauth,
            no_browser,
            live,
            name,
            key,
            secret,
            no_validate,
        } => {
            login::login(
                &options,
                login::LoginRequest {
                    live,
                    name,
                    key,
                    secret,
                    no_validate,
                    oauth,
                    no_browser,
                },
            )
            .await
        }
        Command::Logout { name } => login::logout(&options, name),
        Command::Profiles => login::profiles(&options, json),
        Command::Switch { name } => login::switch(&options, &name),
        Command::ConfigPath => {
            let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
            println!("{}", paths.root().display());
            Ok(())
        }
        Command::News {
            symbol,
            source,
            limit,
            feeds,
        } => {
            let (alpaca, tradingview, rss) = match source {
                NewsSourceArg::All => (true, true, true),
                NewsSourceArg::Alpaca => (true, false, false),
                NewsSourceArg::TradingView => (false, true, false),
                NewsSourceArg::Rss => (false, false, true),
            };
            commands::news(
                &options,
                symbol.as_deref(),
                alpaca,
                tradingview,
                rss,
                &feeds,
                limit,
                json,
            )
            .await
        }
        Command::Summary { watchlist, no_llm } => {
            commands::summary_run(
                &options,
                commands::SummaryArgs {
                    watchlist: watchlist.as_deref(),
                    json,
                    no_llm,
                },
            )
            .await
        }
        Command::Style { check } => commands::check_style(check),
        Command::Cache { action } => cache_cli::run(action, json),
        Command::Webull { command } => commands::webull_dispatch(command, json).await,
        Command::Tv { command } => match command {
            TvCommand::Resolve { symbol } => commands::tv_resolve(&options, &symbol, json).await,
            TvCommand::History {
                symbol,
                resolution,
                count,
                total,
                extended,
            } => {
                commands::tv_history(&options, &symbol, &resolution, count, total, extended, json)
                    .await
            }
            TvCommand::Quote { symbols } => commands::tv_quote(&options, &symbols, json).await,
            TvCommand::Search { text, limit } => commands::tv_search(&text, limit, json).await,
            TvCommand::Stream {
                symbol,
                resolution,
                seconds,
                quotes,
                extended,
            } => {
                commands::tv_stream(
                    &options,
                    &symbol,
                    &resolution,
                    seconds,
                    &quotes,
                    extended,
                    json,
                )
                .await
            }
            TvCommand::Login {
                no_browser,
                two_factor_code,
                force,
            } => commands::tv_login(&options, no_browser, two_factor_code, force, json).await,
            TvCommand::Status => commands::tv_status(&options, json),
            TvCommand::Logout => commands::tv_logout(&options, json),
            TvCommand::Handle { url } => commands::tv_handle(&options, &url).await,
            TvCommand::RestoreHandler => commands::tv_restore_handler(&options),
        },
        Command::Gui { .. } => gui_unavailable(),
    }
}
