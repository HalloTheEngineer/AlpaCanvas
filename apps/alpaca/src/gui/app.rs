//! Shared GUI entry/state types.

use super::*;

#[derive(Clone)]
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

/// Rerender current state immediately, then refresh market data.
pub(crate) fn refresh_now(
    state: &Rc<RefCell<AppState>>,
    charts: &[&gtk4::DrawingArea],
    refresh_stack: &gtk4::Stack,
    refresh_spinner: &gtk4::Spinner,
) {
    spin_refresh(refresh_stack, refresh_spinner);
    state.borrow_mut().loading = true;
    for chart in charts {
        chart.queue_draw();
    }
    let _ = state.borrow().commands.try_send(Command::Refresh);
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
/// The exchange clock decides whether the regular session is open and whether
/// today still opens (pre-market). The after-hours bounds come from the
/// session calendar the chart shades with, so an early close ends extended
/// trading at 17:00 ET instead of 20:00 and the phase cannot disagree with the
/// extended-hours bands. Providers that report no close date (TradingView) use
/// the same calendar.
pub fn quote_phase(
    clock: Option<alpa_domain::Clock>,
    now: chrono::DateTime<chrono::Utc>,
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
    if matches!(
        alpa_chart::session_at(now),
        alpa_chart::MarketSession::AfterHours
    ) {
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
    /// During pre-market, after-hours, and closed periods `Chg%` is the last
    /// completed regular-session move and `Ext` is the current move since the
    /// last regular close. During the regular session `Chg%` is the live move
    /// and `Ext` is blank.
    ///
    /// When the provider sends a separate extended price, the extended move
    /// uses it so the percentage matches the price on the same row.
    pub fn percentages(
        &self,
        symbol: &str,
        now: chrono::DateTime<chrono::Utc>,
        clock: Option<alpa_domain::Clock>,
    ) -> (Option<Decimal>, Option<Decimal>, QuotePhase) {
        let phase = quote_phase(clock, now);
        if Market::from_symbol(symbol).is_crypto() {
            return (
                percent_change(self.price, self.last_close),
                None,
                QuotePhase::Regular,
            );
        }
        let price = self.display_price(phase);
        let regular = self
            .last_close
            .and_then(|value| percent_change(value, self.prior_close));
        let extended = match phase {
            QuotePhase::PreMarket | QuotePhase::AfterHours => {
                percent_change(price, self.last_close)
            }
            _ => None,
        };
        let daily = match phase {
            QuotePhase::Regular => self
                .direct_change
                .or_else(|| percent_change(price, self.last_close)),
            QuotePhase::PreMarket | QuotePhase::AfterHours => {
                regular.or(self.direct_change).or(extended)
            }
            QuotePhase::Closed => regular.or(self.direct_change),
        };
        (daily, extended, phase)
    }
}

fn percent_change(value: Decimal, base: Option<Decimal>) -> Option<Decimal> {
    let base = base?;
    (!base.is_zero()).then(|| (value - base) / base * Decimal::from(100))
}

pub(crate) const WINDOW_DEFAULT_WIDTH: i32 = 1200;
pub(crate) const WINDOW_DEFAULT_HEIGHT: i32 = 760;
pub(crate) const WINDOW_MIN_WIDTH: i32 = 600;
pub(crate) const WINDOW_MIN_HEIGHT: i32 = 560;
pub(crate) const LEFT_PANEL_DEFAULT: i32 = 348;
pub(crate) const RIGHT_PANEL_DEFAULT: i32 = 300;
pub(crate) const BOTTOM_PANEL_DEFAULT: i32 = 320;
pub(crate) const CHART_MIN_WIDTH: i32 = 500;
pub(crate) const RAIL_WIDTH: i32 = 44;
pub(crate) const PANED_HANDLE_WIDTH: i32 = 6;

pub(crate) type RemoveWatch = Rc<dyn Fn(u64, &str)>;
pub(crate) type MoveWatch = Rc<dyn Fn(u64, &str, &str)>;
pub(crate) type WatchDrag = Rc<dyn Fn(bool)>;
pub(crate) type WatchRows = Rc<RefCell<HashMap<(u64, String), WatchRow>>>;
pub(crate) type NameValidator = Rc<dyn Fn(&str) -> Result<String, String>>;
pub(crate) type NameAccept = Rc<dyn Fn(String)>;
pub(crate) type OpenRightSlot = Rc<RefCell<Option<Rc<dyn Fn()>>>>;

pub struct AppState {
    /// The resolved settings, for a background read that needs its own client.
    /// The Alpaca calendar and Finnhub fallbacks build one per request.
    pub options: ResolveOptions,
    pub selected: String,
    /// The Webull listing the selected series was built for. Two venues can
    /// share a symbol, so the symbol alone does not identify a series.
    pub selected_listing: Option<u64>,
    /// Exact listings last used by the chart, including symbols it has left.
    /// Symbols without a selected listing have no entry.
    pub chart_listings: HashMap<String, u64>,
    pub chart_selection_generation: tokio::sync::watch::Sender<u64>,
    pub network: std::sync::Arc<alpa_client::NetworkMonitor>,
    pub clock: Option<alpa_domain::Clock>,
    pub news: Vec<alpa_domain::NewsArticle>,
    pub news_errors: Vec<String>,
    pub news_loading: bool,
    pub news_generation: u64,
    pub news_updated: Option<chrono::DateTime<chrono::Utc>>,
    pub news_read: news::NewsStore,
    pub news_prefs: news::NewsPrefs,
    pub news_notifier: news_notify::Notifier,
    pub screener: screener::ScreenerState,
    /// Anonymous daily gainers and losers. Display-only.
    pub movers: movers::MoversState,
    pub screens: Vec<alpa_domain::SavedScreen>,
    pub watchlists: Vec<ui_state::Watchlist>,
    pub watch_sort: crate::gui::watch_sort::WatchSort,
    pub watch_metrics: crate::gui::watch_sort::WatchMetricState,
    /// Next scheduled earnings per watchlist symbol (Webull guest calendar).
    pub watch_earnings: crate::gui::watch_earnings::EarningsState,
    /// Next dividend ex-date per watchlist symbol (Webull guest calendar).
    pub watch_dividends: crate::gui::watch_dividends::DividendState,
    /// Opt-in U.S.-wide earnings window. Display-only, never scored.
    pub calendar_us: crate::gui::calendar_us::CalendarUsState,
    /// Opt-in U.S.-wide split window. Display-only, never reminded.
    pub calendar_splits: crate::gui::calendar_splits::SplitsState,
    /// Opt-in U.S.-wide dividend ex-date. Display-only, never reminded.
    pub calendar_dividends: crate::gui::calendar_dividends::DividendsState,
    /// Reported and scheduled earnings markers for the open chart.
    pub chart_events: crate::gui::chart_events::ChartEvents,
    pub watch_snapshots: crate::gui::watch_snapshots::SnapshotsState,
    /// Series currently served by the Webull fallback, keyed by symbol and
    /// timeframe. Fallback bars never mix with live or primary-provider data.
    pub fallback_series: HashSet<(String, Timeframe)>,
    pub timeframe: Timeframe,
    pub assets: Vec<Asset>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub positions_visible: bool,
    pub bars: HashMap<(String, Timeframe), Vec<Bar>>,
    pub(crate) replay: Option<replay::ReplaySession>,
    pub(crate) replay_armed: bool,
    pub(crate) replay_generation: u64,
    pub(crate) volume_profile: volume_profile::VolumeProfileSession,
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
    pub log_scale: bool,
    pub motion: crate::gui::motion::MotionPrefs,
    /// Sampled viewport while a zoom or fit animation is running.
    pub view_anim: Option<crate::gui::motion::ViewAnim>,
    /// Horizontal inertia after a chart drag.
    pub momentum: Option<crate::gui::motion::PanMomentum>,
    /// Automatic price range easing after a series or data change.
    pub range_blend: Option<crate::gui::motion::RangeBlend>,
    /// Fade-in state for freshly loaded chart content.
    pub series_fade: std::cell::RefCell<Option<crate::gui::motion::SeriesFade>>,
    /// Last price range actually painted, used as the blend start.
    pub last_auto_range: std::cell::Cell<Option<(f64, f64)>>,
    /// Series key of the last chart frame, used to detect a series change.
    pub last_draw_key: std::cell::RefCell<Option<(String, Timeframe)>>,
    pub chart_extended_hours: bool,
    pub chart_candle_offset: i64,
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
    pub font_apply_all: bool,
    pub ui_scale: u16,
    pub equity_show_stats: bool,
    pub equity_percent_view: bool,
    pub equity_benchmark: bool,
    pub keybinds: crate::gui::keybinds::Keybinds,
    pub recent_tab_switching: bool,
    pub theme: String,
    pub look: crate::gui::state::Look,
    pub font: ui_state::FontPreset,
    pub numeric_font: ui_state::NumericFont,
    pub logo_provider: ui_state::LogoProvider,
    pub watch_columns: ui_state::WatchColumns,
    pub watch_flash: bool,
    pub layout: ui_state::LayoutPrefs,
    pub indicators: Vec<alpa_indicators::IndicatorConfig>,
    pub equity: Option<PortfolioHistory>,
    pub benchmark: Option<BenchmarkSeries>,
    pub benchmark_loading: bool,
    pub benchmark_error: Option<String>,
    pub equity_loading: bool,
    pub equity_error: Option<String>,
    pub equity_hover: Option<(f64, f64)>,
}
