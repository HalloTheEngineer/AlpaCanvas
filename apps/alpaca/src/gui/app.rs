//! Shared GUI entry/state types.

use super::*;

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
    pub price: Decimal,
    pub change_pct: Option<Decimal>,
    pub prev_close: Option<Decimal>,
}

pub(crate) const LEFT_PANEL_DEFAULT: i32 = 348;
pub(crate) const RIGHT_PANEL_DEFAULT: i32 = 240;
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
    pub watchlists: Vec<ui_state::Watchlist>,
    pub timeframe: Timeframe,
    pub assets: Vec<Asset>,
    pub positions: Vec<Position>,
    pub orders: Vec<Order>,
    pub positions_visible: bool,
    pub bars: HashMap<(String, Timeframe), Vec<Bar>>,
    pub quotes: HashMap<String, QuoteState>,
    pub dirty_quotes: HashSet<String>,
    pub visible: usize,
    pub offset: usize,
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
    pub refresh_secs: u64,
    pub account_refresh_secs: u64,
    pub quote_refresh_secs: u64,
    pub auto_scale: bool,
    pub chart_extended_hours: bool,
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
    pub equity: Option<PortfolioHistory>,
    pub benchmark: Option<BenchmarkSeries>,
    pub benchmark_loading: bool,
    pub benchmark_error: Option<String>,
    pub equity_loading: bool,
    pub equity_error: Option<String>,
    pub equity_hover: Option<(f64, f64)>,
}
