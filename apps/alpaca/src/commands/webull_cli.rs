//! Command-line shape for the Webull guest commands.

use clap::Subcommand;

impl WebullCommand {
    /// The `ALPA_WEBULL` capability this read needs. The GUI checks the same
    /// names, so a command can never reach a route the app would refuse.
    pub fn capability(&self) -> &'static str {
        match self {
            Self::Lookup { .. } | Self::Search { .. } => "search",
            Self::Quote { .. } => "quotes",
            Self::Bars { .. } => "history",
            Self::Screen { .. } => "screener",
            Self::Calendar { .. } | Self::Splits { .. } | Self::Dividends { .. } => "earnings",
            Self::Movers { .. } => "movers",
        }
    }
}

#[derive(Subcommand)]
pub enum WebullCommand {
    /// Resolve a symbol to its listing and report ambiguous matches
    Lookup { symbol: String },

    /// Search Webull listings by name or symbol
    Search {
        query: String,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },

    /// Fetch one snapshot per listing, with source and timestamps
    Quote {
        #[arg(required = true)]
        symbols: Vec<String>,
    },

    /// Fetch verified daily or weekly guest history
    Bars {
        symbol: String,
        /// day or week; intraday intervals are not offered by the guest route
        #[arg(long, default_value = "day")]
        interval: String,
        /// Rows printed in text mode (JSON always includes every bar)
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },

    /// Filter the anonymous U.S. screener and report its match count
    Screen {
        /// Minimum last price in US dollars
        #[arg(long)]
        min_price: Option<f64>,
        /// Maximum last price in US dollars
        #[arg(long)]
        max_price: Option<f64>,
        /// Minimum market capitalization in US dollars
        #[arg(long)]
        min_market_cap: Option<f64>,
        /// Maximum market capitalization in US dollars
        #[arg(long)]
        max_market_cap: Option<f64>,
        /// Minimum session volume in shares
        #[arg(long)]
        min_volume: Option<f64>,
        /// Rows returned, at most 500
        #[arg(long, default_value_t = 50)]
        limit: usize,
        /// Also show how the matches are spread across one filter:
        /// price, market-cap, or volume
        #[arg(long)]
        distribution: Option<String>,
    },

    /// List the U.S.-wide earnings calendar for the next days
    Calendar {
        /// Days ahead to read, 1 to 90
        #[arg(long, default_value_t = 7)]
        days: u32,
    },

    /// List the U.S.-wide split calendar for the next days
    Splits {
        /// Days ahead to read, 1 to 90
        #[arg(long, default_value_t = 7)]
        days: u32,
    },

    /// List the U.S.-wide dividend ex-dates for one day
    Dividends {
        /// Days after today, 0 to 6
        #[arg(long, default_value_t = 0)]
        day: u32,
    },

    /// Show the anonymous daily gainers or losers ranking
    Movers {
        /// Ranking side: gainers (default) or losers
        #[arg(long, default_value = "gainers")]
        side: String,
        /// Rows returned, at most 100
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}
