//! Shared GUI entry/state types.

use super::*;

pub(crate) struct Ui {
    pub(crate) chart: DrawingArea,
    pub(crate) equity_chart: DrawingArea,
    pub(crate) subtitle: Label,
    pub(crate) symbol_label: Label,
    pub(crate) badge: Label,
    pub(crate) equity: Label,
    pub(crate) day_pl: Label,
    pub(crate) buying_power: Label,
    pub(crate) positions: Label,
    pub(crate) market: Label,
    pub(crate) status: Label,
    pub(crate) stack: Stack,
    pub(crate) chart_stack: Stack,
    pub(crate) not_found: Label,
    pub(crate) error_body: Label,
    pub(crate) positions_list: ListBox,
    pub(crate) orders_list: ListBox,
    pub(crate) positions_tab: ToggleButton,
    pub(crate) orders_tab: ToggleButton,
    pub(crate) table_title: Label,
    pub(crate) table_tab: Rc<StdCell<TableTab>>,
    pub(crate) connection: Label,
    pub(crate) warning: Label,
    pub(crate) performance: PerformanceWidgets,
    pub(crate) refresh_search: Rc<dyn Fn()>,
    pub(crate) options: ResolveOptions,
}

pub struct GuiOptions {
    pub profile: Option<String>,
    pub config_dir: Option<PathBuf>,
    pub backend: Backend,
    pub open_login: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureState {
    pub start: MeasurePoint,
    pub end: Option<MeasurePoint>,
}

#[derive(Clone, Copy, Debug)]
pub struct QuoteState {
    /// Last regular-session trade.
    pub price: Decimal,
    /// Last trade including pre- and post-market, when the provider sends it.
    pub extended: Option<Decimal>,
    /// Close of the most recent regular session.
    pub last_close: Option<Decimal>,
    /// Close of the session before that.
    pub prior_close: Option<Decimal>,
    pub last_close_date: Option<chrono::NaiveDate>,
    /// A provider-computed change percentage, used by TradingView quotes.
    pub direct_change: Option<Decimal>,
}

/// Market phase used by watchlist percentages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuotePhase {
    Regular,
    PreMarket,
    AfterHours,
    Closed,
}

/// Classify the current phase from Alpaca's clock.
///
/// The exchange clock handles holidays and early closes that a wall-clock
/// weekday cannot: `next_open` tells us whether today still opens, and the
/// last completed close date tells us whether today already traded.
/// Providers that do not report a close date (TradingView) fall back to the
/// session calendar the chart shades with, so the phase cannot disagree with
/// the extended-hours bands.
pub fn quote_phase(
    clock: Option<alpa_domain::Clock>,
    now: chrono::DateTime<chrono::Utc>,
    last_close_date: Option<chrono::NaiveDate>,
) -> QuotePhase {
    let Some(clock) = clock else {
        return legacy_phase(now);
    };
    if clock.is_open {
        return QuotePhase::Regular;
    }
    let et = now.with_timezone(&chrono_tz::America::New_York);
    let today = et.date_naive();
    let next_open = clock
        .next_open
        .with_timezone(&chrono_tz::America::New_York)
        .date_naive();
    if next_open == today && et.time() >= chrono::NaiveTime::from_hms_opt(4, 0, 0).unwrap() {
        return QuotePhase::PreMarket;
    }
    // TradingView quotes carry no last-close date. Trust the session
    // calendar there instead of reporting the whole evening as closed.
    let traded_today = match last_close_date {
        Some(date) => date == today,
        None => matches!(
            alpa_chart::session_at(now),
            alpa_chart::MarketSession::AfterHours
        ),
    };
    if traded_today && et.time() < chrono::NaiveTime::from_hms_opt(20, 0, 0).unwrap() {
        return QuotePhase::AfterHours;
    }
    QuotePhase::Closed
}

impl QuotePhase {
    /// Header text for the MARKET stat.
    pub fn label(self) -> &'static str {
        match self {
            QuotePhase::Regular => "Open",
            QuotePhase::PreMarket => "Pre-market",
            QuotePhase::AfterHours => "After hours",
            QuotePhase::Closed => "Closed",
        }
    }
}

fn legacy_phase(now: chrono::DateTime<chrono::Utc>) -> QuotePhase {
    match alpa_chart::session_at(now) {
        alpa_chart::MarketSession::Regular => QuotePhase::Regular,
        alpa_chart::MarketSession::PreMarket => QuotePhase::PreMarket,
        alpa_chart::MarketSession::AfterHours => QuotePhase::AfterHours,
        alpa_chart::MarketSession::Closed => QuotePhase::Closed,
    }
}

impl QuoteState {
    /// Price to show for a phase: the extended last trade outside the regular
    /// session, the regular last trade during it.
    pub fn display_price(&self, phase: QuotePhase) -> Decimal {
        match phase {
            QuotePhase::Regular => self.price,
            _ => self.extended.unwrap_or(self.price),
        }
    }

    /// Main and extended percentage moves for the watchlist.
    ///
    /// The main number is always the move from the previous trading day's
    /// close, so it means the same thing during regular and extended hours.
    /// The extended bracket is the move since the regular close and is only
    /// shown after hours, where it differs from the main number.
    ///
    /// When the provider sends a separate extended price, the moves use it so
    /// the percentage matches the price on the same row.
    pub fn percentages(
        &self,
        symbol: &str,
        now: chrono::DateTime<chrono::Utc>,
        clock: Option<alpa_domain::Clock>,
    ) -> (Option<Decimal>, Option<Decimal>, QuotePhase) {
        let phase = quote_phase(clock, now, self.last_close_date);
        if Market::from_symbol(symbol).is_crypto() {
            return (
                percent_change(self.price, self.last_close),
                None,
                QuotePhase::Regular,
            );
        }
        let price = self.display_price(phase);
        if self.extended.is_some() {
            match phase {
                QuotePhase::PreMarket => {
                    if let Some(daily) = percent_change(price, self.last_close) {
                        return (Some(daily), None, phase);
                    }
                }
                QuotePhase::AfterHours => {
                    if let (Some(daily), Some(bracket)) = (
                        percent_change(price, self.prior_close),
                        percent_change(price, self.last_close),
                    ) {
                        return (Some(daily), Some(bracket), phase);
                    }
                }
                QuotePhase::Closed => {
                    if let Some(daily) = percent_change(price, self.prior_close) {
                        return (Some(daily), None, phase);
                    }
                }
                QuotePhase::Regular => {}
            }
        }
        if let Some(change) = self.direct_change {
            return (Some(change), None, phase);
        }
        match phase {
            QuotePhase::Regular | QuotePhase::PreMarket => {
                (percent_change(price, self.last_close), None, phase)
            }
            QuotePhase::AfterHours => (
                percent_change(price, self.prior_close),
                percent_change(price, self.last_close),
                phase,
            ),
            QuotePhase::Closed => (percent_change(price, self.prior_close), None, phase),
        }
    }
}

fn percent_change(value: Decimal, base: Option<Decimal>) -> Option<Decimal> {
    let base = base?;
    (!base.is_zero()).then(|| (value - base) / base * Decimal::from(100))
}

pub(crate) const LEFT_PANEL_DEFAULT: i32 = 348;
pub(crate) const RIGHT_PANEL_DEFAULT: i32 = 300;
pub(crate) const BOTTOM_PANEL_DEFAULT: i32 = 320;
pub(crate) const CHART_MIN_WIDTH: i32 = 500;
pub(crate) const RAIL_WIDTH: i32 = 44;
pub(crate) const PANED_HANDLE_WIDTH: i32 = 6;

pub(crate) type RemoveWatch = Rc<dyn Fn(u64, &str)>;
pub(crate) type MoveWatch = Rc<dyn Fn(u64, &str, &str)>;
pub(crate) type WatchRows = Rc<RefCell<HashMap<(u64, String), WatchRow>>>;
pub(crate) type NameValidator = Rc<dyn Fn(&str) -> Result<String, String>>;
pub(crate) type NameAccept = Rc<dyn Fn(String)>;
pub(crate) type OpenRightSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct AppState {
    pub selected: String,
    pub network: std::sync::Arc<alpa_client::NetworkMonitor>,
    pub clock: Option<alpa_domain::Clock>,
    pub news: Vec<alpa_domain::NewsArticle>,
    pub news_errors: Vec<String>,
    pub news_loading: bool,
    pub news_updated: Option<chrono::DateTime<chrono::Utc>>,
    pub news_read: news::NewsStore,
    pub news_prefs: news::NewsPrefs,
    pub news_notifier: news_notify::Notifier,
    pub screener: screener::ScreenerState,
    pub screens: Vec<alpa_domain::SavedScreen>,
    pub watchlists: Vec<ui_state::Watchlist>,
    pub timeframe: Timeframe,
    pub assets: Vec<Asset>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub positions_visible: bool,
    pub bars: HashMap<(String, Timeframe), Vec<Bar>>,
    /// Per-series history backfill state (loading/exhausted).
    pub history: HashMap<(String, Timeframe), crate::gui::history::HistoryLoad>,
    pub quotes: HashMap<String, QuoteState>,
    pub dirty_quotes: HashSet<String>,
    pub visible: usize,
    pub offset: i64,
    pub hover: Option<(f64, f64)>,
    pub measure: Option<MeasureState>,
    pub drawings: DrawingStore,
    pub alerts: AlertStore,
    pub drawing_tool: DrawingTool,
    pub drawing_draft: Option<DrawingDraft>,
    pub drawing_drag: Option<DrawingDrag>,
    pub selected_drawing: Option<usize>,
    pub drawing_undo: Vec<Vec<Drawing>>,
    pub drawing_redo: Vec<Vec<Drawing>>,
    pub commands: async_channel::Sender<Command>,
    pub status: String,
    pub loading: bool,
    pub feed: Feed,
    pub market_data: ui_state::MarketDataSource,
    /// Optional fundamentals source for local screener scans.
    pub local_fundamentals: ui_state::FundamentalsSource,
    pub tv_account: Option<String>,
    pub refresh_secs: u64,
    pub account_refresh_secs: u64,
    pub quote_refresh_secs: u64,
    pub auto_scale: bool,
    pub chart_extended_hours: bool,
    pub chart_style: crate::gui::chart_style::ChartStyle,
    pub chart_bars: std::collections::HashMap<(String, Timeframe), Vec<Bar>>,
    pub price_range: Option<(f64, f64)>,
    pub equity_stream: StreamState,
    pub crypto_stream: StreamState,
    pub view: ui_state::ChartView,
    pub equity_range: EquityRange,
    pub equity_adjust_cashflows: bool,
    pub equity_extended_hours: bool,
    pub text_scale: u16,
    pub equity_show_stats: bool,
    pub equity_percent_view: bool,
    pub equity_benchmark: bool,
    pub keybinds: crate::gui::keybinds::Keybinds,
    pub theme: String,
    pub look: crate::gui::state::Look,
    pub font: ui_state::FontPreset,
    pub logo_provider: ui_state::LogoProvider,
    pub watch_columns: ui_state::WatchColumns,
    pub watch_flash: bool,
    pub indicators: Vec<alpa_indicators::IndicatorConfig>,
    pub equity: Option<PortfolioHistory>,
    pub benchmark: Option<BenchmarkSeries>,
    pub benchmark_loading: bool,
    pub benchmark_error: Option<String>,
    pub equity_loading: bool,
    pub equity_error: Option<String>,
    pub equity_hover: Option<(f64, f64)>,
}
