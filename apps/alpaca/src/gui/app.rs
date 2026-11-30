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
