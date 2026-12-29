//! AlpaCanvas CLI and GTK shell.

// The developer status snapshot is one large JSON literal; the default macro
// recursion budget is not enough for every section.
#![recursion_limit = "512"]

#[cfg(feature = "gui")]
mod gui;

mod ai;
mod browser;
mod cache_cli;
mod cli;
mod commands;
mod fundamentals;
mod login;
mod render;
mod research;
mod run;
#[cfg(feature = "gui")]
mod runtime;
mod screen_service;
mod settings;
mod style;
mod summary;
mod tv_login;
mod tv_session;
mod web_search;

use alpa_client::Error;
use clap::{CommandFactory, Parser};
use cli::Cli;
#[cfg(feature = "gui")]
use cli::Command;
use std::process::ExitCode;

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

    finish(runtime.block_on(run::dispatch(cli)))
}

pub(crate) fn finish(result: Result<(), Error>) -> ExitCode {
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
pub(crate) fn display_available() -> bool {
    std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
}

#[cfg(feature = "gui")]
pub(crate) fn gui_unavailable() -> Result<(), Error> {
    unreachable!("the GUI is handled before the async runtime starts")
}

#[cfg(not(feature = "gui"))]
pub(crate) fn gui_unavailable() -> Result<(), Error> {
    Err(Error::Config(
        "this build has no GUI support; rebuild with --features gui".to_string(),
    ))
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
