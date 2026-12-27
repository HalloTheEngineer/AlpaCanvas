//! AlpaCanvas CLI and GTK shell.

// The developer status snapshot is one large JSON literal; the default macro
// recursion budget is not enough for every section.
#![recursion_limit = "512"]

#[cfg(feature = "gui")]
mod gui;

mod ai;
mod browser;
mod cache_cli;
mod commands;
mod fundamentals;
mod login;
mod render;
mod research;
mod screen_service;
mod tv_login;
mod tv_session;
mod web_search;

use alpa_client::{Backend, EnvSnapshot, Error, Paths, ResolveOptions};
use clap::{CommandFactory, Parser, Subcommand, ValueEnum};
use commands::WebullCommand;
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, ValueEnum)]
enum NewsSourceArg {
    All,
    Alpaca,
    #[value(alias = "tradingview", alias = "tv")]
    TradingView,
    Rss,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum BackendArg {
    Auto,
    Keyring,
    File,
}

impl From<BackendArg> for Backend {
    fn from(value: BackendArg) -> Self {
        match value {
            BackendArg::Auto => Self::Auto,
            BackendArg::Keyring => Self::Keyring,
            BackendArg::File => Self::File,
        }
    }
}

#[derive(Parser)]
#[command(
    name = "alpa",
    version,
    about = "Read-only Alpaca desktop and CLI dashboard",
    long_about = "Read-only Alpaca dashboard with a native GTK4 chart, positions, open \
                  orders, and live market data. Order entry is deliberately absent."
)]
struct Cli {
    /// Config directory (default: ~/.config/alpa)
    #[arg(long, global = true)]
    config_dir: Option<PathBuf>,

    /// Profile to use
    #[arg(long, short, global = true)]
    profile: Option<String>,

    /// Secret storage backend
    #[arg(long, global = true, value_enum, default_value_t = BackendArg::Auto)]
    secrets: BackendArg,

    /// Machine-readable JSON output
    #[arg(long, global = true)]
    json: bool,

    /// Verbose logs on stderr
    #[arg(long, short, global = true)]
    verbose: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum TvCommand {
    /// Resolve a symbol to its canonical TradingView symbol
    Resolve {
        /// Exchange-qualified or plain symbol, e.g. NASDAQ:AAPL
        symbol: String,
    },

    /// Fetch OHLCV history
    History {
        /// Exchange-qualified or plain symbol, e.g. CRYPTO:BTCUSD
        symbol: String,
        /// 1, 5, 15, 30, 60, 240, D, W, or M
        #[arg(long, default_value = "D")]
        resolution: String,
        /// Bars in the first page
        #[arg(long, default_value_t = 30)]
        count: usize,
        /// Page older bars until this many are loaded
        #[arg(long)]
        total: Option<usize>,
        /// Include pre-market and after-hours bars
        #[arg(long)]
        extended: bool,
    },

    /// Fetch quote snapshots
    Quote {
        #[arg(required = true)]
        symbols: Vec<String>,
    },

    /// Search TradingView's public symbol directory
    Search {
        text: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },

    /// Sign in to TradingView through the browser
    Login {
        /// Print the sign-in URL instead of opening a browser
        #[arg(long)]
        no_browser: bool,
        /// Two-factor code, when TradingView asks for one
        #[arg(long = "2fa-code")]
        two_factor_code: Option<String>,
        /// Sign in again even when a session is stored
        #[arg(long)]
        force: bool,
    },

    /// Show the stored TradingView account
    Status,

    /// Remove the stored TradingView session
    Logout,

    /// Internal tradingview:// callback handler
    #[command(hide = true)]
    Handle { url: String },

    /// Restore the previous tradingview:// handler after a failed login
    RestoreHandler,

    /// Stream live chart bars and quotes for a few seconds
    Stream {
        /// Exchange-qualified or plain symbol, e.g. CRYPTO:BTCUSD
        symbol: String,
        /// 1, 5, 15, 30, 60, 240, D, W, or M
        #[arg(long, default_value = "D")]
        resolution: String,
        /// How long to listen, in seconds
        #[arg(long, default_value_t = 20)]
        seconds: u64,
        /// Also subscribe to quotes for these symbols
        #[arg(long = "quote")]
        quotes: Vec<String>,
        /// Include pre-market and after-hours bars
        #[arg(long)]
        extended: bool,
    },
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Command {
    /// Diagnose config, credentials, and connectivity
    Doctor,

    /// Show the account summary
    Account,

    /// List open positions
    Positions,

    /// List orders
    Orders {
        /// open, closed, or all
        #[arg(long, default_value = "open")]
        status: String,
    },

    /// Fetch historical bars
    Bars {
        symbol: String,
        #[arg(long, default_value = "1Day")]
        timeframe: String,
        #[arg(long, default_value_t = 30)]
        limit: u32,
        #[arg(long, default_value = "iex")]
        feed: String,
        #[arg(long, default_value = "all")]
        adjustment: String,
        /// Start of the range (RFC3339 or YYYY-MM-DD); defaults to a recent window
        #[arg(long)]
        start: Option<String>,
        /// End of the range (RFC3339 or YYYY-MM-DD); defaults to now
        #[arg(long)]
        end: Option<String>,
    },

    /// Show the market clock
    Clock,

    /// Fetch recent news headlines
    News {
        /// Symbol, exchange-qualified or plain; omit for market-wide headlines
        symbol: Option<String>,
        /// Provider to query
        #[arg(long, value_enum, default_value_t = NewsSourceArg::All)]
        source: NewsSourceArg,
        #[arg(long, default_value_t = 30)]
        limit: u32,
        /// RSS or Atom feed URL; repeatable, otherwise configured feeds are used
        #[arg(long = "feed")]
        feeds: Vec<String>,
    },

    /// Screen US stocks by price, fundamentals, and technicals
    Screen {
        /// Minimum market cap, for example 10B or 1e9
        #[arg(long)]
        min_cap: Option<String>,
        #[arg(long)]
        max_cap: Option<String>,
        #[arg(long)]
        min_price: Option<f64>,
        #[arg(long)]
        max_price: Option<f64>,
        /// Minimum volume, for example 1M
        #[arg(long)]
        min_volume: Option<String>,
        #[arg(long)]
        min_change: Option<f64>,
        #[arg(long)]
        max_change: Option<f64>,
        #[arg(long)]
        max_pe: Option<f64>,
        #[arg(long)]
        min_yield: Option<f64>,
        #[arg(long)]
        min_rsi: Option<f64>,
        #[arg(long)]
        max_rsi: Option<f64>,
        #[arg(long)]
        sector: Option<String>,
        /// market_cap, price, change, volume, pe, rsi, dividend_yield, or symbol
        /// (default: market_cap for tradingview and webull, volume for local)
        #[arg(long)]
        sort: Option<String>,
        /// asc or desc
        #[arg(long, default_value = "desc")]
        order: String,
        #[arg(long, default_value_t = 50)]
        limit: usize,
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Extra filter as field:op:value, repeatable (for example pe:lt:25)
        #[arg(long = "filter")]
        filters: Vec<String>,
        /// tradingview (default), local, or webull (guest, opt-in); local uses Alpaca data and indicators
        #[arg(long, default_value = "tradingview")]
        provider: String,
        /// Extra symbols for a local scan (comma-separated)
        #[arg(long, value_delimiter = ',')]
        symbols: Vec<String>,
        /// Market data feed for a local scan
        #[arg(long, default_value = "iex")]
        feed: String,
        /// Fundamentals for a local scan: none (default), tradingview, or
        /// finnhub. TradingView data is unofficial and may be delayed; Finnhub
        /// uses FINNHUB_API_KEY or a key saved in Settings.
        #[arg(long, default_value = "none")]
        fundamentals: String,
    },

    /// Run evidence-backed research, list saved runs, or prune local history
    Research {
        /// Plain asset symbol, for example AAPL. Required unless --prune or
        /// --calibrate is set.
        #[arg(required_unless_present_any = ["prune", "calibrate"])]
        symbol: Option<String>,
        /// Override the configured cloud model
        #[arg(long)]
        model: Option<String>,
        /// Research horizon in calendar days
        #[arg(long, default_value_t = 365)]
        horizon_days: u32,
        /// Forecast horizon in trading days (5-252); overrides --horizon-days
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..=252))]
        horizon_trading_days: Option<u32>,
        /// Hard maximum duration in minutes (1-30)
        #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=30))]
        max_minutes: u64,
        /// List saved runs instead of starting a new one
        #[arg(long)]
        list: bool,
        /// Enable Brave web search for this cloud run
        #[arg(long)]
        web_search: bool,
        /// Repair the newest incomplete run from its saved model output
        #[arg(long)]
        repair_latest: bool,
        /// Prune saved runs using the retention policy
        #[arg(long)]
        prune: bool,
        /// Keep the newest N runs per symbol when pruning (0 disables the limit)
        #[arg(long, default_value_t = 100)]
        keep: usize,
        /// Remove runs older than N days when pruning (0 disables the limit)
        #[arg(long, default_value_t = 365)]
        days: u64,
        /// Report what pruning would remove without deleting anything
        #[arg(long)]
        dry_run: bool,
        /// Score matured forecasts against realized quotes
        #[arg(long)]
        calibrate: bool,
    },

    /// Check read-only access end to end
    Verify {
        #[arg(long, default_value = "SPY")]
        symbol: String,
        #[arg(long, default_value = "iex")]
        feed: String,
        /// Seconds to wait for websocket authentication and subscription
        #[arg(long, default_value_t = 15)]
        timeout: u64,
        /// Treat a skipped stream check as a failure (OAuth profiles)
        #[arg(long)]
        require_stream: bool,
    },

    /// Stream market data over websocket
    Watch {
        #[arg(required = true)]
        symbols: Vec<String>,
        /// Stop after this many data events
        #[arg(long, default_value_t = 10)]
        count: usize,
        #[arg(long)]
        trades: bool,
        #[arg(long)]
        bars: bool,
        #[arg(long)]
        quotes: bool,
        #[arg(long, default_value = "iex")]
        feed: String,
    },

    /// Store credentials in a profile
    Login {
        /// Use browser OAuth instead of API keys (paper accounts only)
        #[arg(long)]
        oauth: bool,
        /// Print the OAuth URL instead of opening a browser
        #[arg(long, requires = "oauth")]
        no_browser: bool,
        #[arg(long)]
        live: bool,
        #[arg(long)]
        name: Option<String>,
        #[arg(long, conflicts_with = "oauth")]
        key: Option<String>,
        #[arg(long, conflicts_with = "oauth")]
        secret: Option<String>,
        #[arg(long)]
        no_validate: bool,
    },

    /// Remove a profile
    Logout { name: Option<String> },

    /// List profiles
    Profiles,

    /// Set the default profile
    Switch { name: String },

    /// Print the config directory
    ConfigPath,

    /// Inspect or clear the bar or account-equity cache
    Cache {
        #[command(subcommand)]
        action: cache_cli::CacheAction,
    },

    /// Probe the unofficial TradingView guest market-data protocol
    Tv {
        #[command(subcommand)]
        command: TvCommand,
    },

    /// Probe Webull's anonymous guest listings and earnings data
    Webull {
        #[command(subcommand)]
        command: WebullCommand,
    },

    /// Open the native chart window
    Gui {
        /// Open the sign-in dialog at startup
        #[arg(long)]
        sign_in: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    init_tracing(cli.verbose);

    #[cfg(feature = "gui")]
    {
        let gui_request = match &cli.command {
            Some(Command::Gui { sign_in }) => Some(*sign_in),
            None if display_available() => Some(false),
            _ => None,
        };
        if let Some(open_login) = gui_request {
            let options = gui::GuiOptions {
                profile: cli.profile.clone(),
                config_dir: cli.config_dir.clone(),
                backend: cli.secrets.into(),
                open_login,
            };
            return finish(gui::run(options));
        }
    }

    if cli.command.is_none() {
        let mut command = Cli::command();
        let _ = command.print_help();
        println!();
        return ExitCode::SUCCESS;
    }

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: could not start async runtime: {error}");
            return ExitCode::FAILURE;
        }
    };

    finish(runtime.block_on(run(cli)))
}

fn finish(result: Result<(), Error>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            if let Some(hint) = error.hint() {
                eprintln!("hint: {hint}");
            }
            if error.is_auth() {
                ExitCode::from(2)
            } else {
                ExitCode::from(1)
            }
        }
    }
}

#[cfg(feature = "gui")]
fn display_available() -> bool {
    std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

#[cfg(feature = "gui")]
fn gui_unavailable() -> Result<(), Error> {
    unreachable!("the GUI is handled before the async runtime starts")
}

#[cfg(not(feature = "gui"))]
fn gui_unavailable() -> Result<(), Error> {
    Err(Error::Config(
        "this build has no GUI support; rebuild with --features gui".to_string(),
    ))
}

async fn run(cli: Cli) -> Result<(), Error> {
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
        Command::Cache { action } => cache_cli::run(action, json),
        Command::Webull { command } => match command {
            WebullCommand::Lookup { symbol } => commands::webull_lookup(&symbol, json).await,
            WebullCommand::Search { query, limit } => {
                commands::webull_search(&query, limit, json).await
            }
            WebullCommand::Quote { symbols } => commands::webull_quote(&symbols, json).await,
            WebullCommand::Bars {
                symbol,
                interval,
                limit,
            } => commands::webull_bars(&symbol, &interval, limit, json).await,
            WebullCommand::Screen {
                min_price,
                max_price,
                min_market_cap,
                max_market_cap,
                min_volume,
                limit,
                distribution,
            } => {
                let screen = commands::webull_screen_request(
                    min_price,
                    max_price,
                    min_market_cap,
                    max_market_cap,
                    min_volume,
                );
                commands::webull_screen(&screen, limit, distribution.as_deref(), json).await
            }
            WebullCommand::Calendar { days } => commands::webull_calendar(days, json).await,
            WebullCommand::Splits { days } => commands::webull_splits(days, json).await,
            WebullCommand::Dividends { day } => commands::webull_dividends(day, json).await,
            WebullCommand::Movers { side, limit } => {
                commands::webull_movers(&side, limit, json).await
            }
        },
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

fn init_tracing(verbose: bool) {
    let default = if verbose {
        "alpa=debug,alpa_client=debug,alpa_tradingview=debug"
    } else {
        "alpa=warn,alpa_client=warn,alpa_tradingview=warn"
    };
    let filter =
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| default.into());
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .without_time()
        .init();
}
