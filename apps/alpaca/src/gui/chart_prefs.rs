//! Chart presentation preferences and the transient view state they drive:
//! scale mode, series style, extended-hours inclusion, the latest-candle
//! margin, and the momentum/fade snapshots used while the view animates.

use crate::gui::chart_style::ChartStyle;
use crate::gui::motion::{PanMomentum, RangeBlend, SeriesFade};
use alpa_domain::Timeframe;
use std::cell::{Cell, RefCell};

#[derive(Default)]
pub struct ChartPrefs {
    pub auto_scale: bool,
    pub log_scale: bool,
    /// Flick momentum while a pan settles.
    pub momentum: Option<PanMomentum>,
    /// Blend used when the visible range changes.
    pub range_blend: Option<RangeBlend>,
    pub series_fade: RefCell<Option<SeriesFade>>,
    pub last_auto_range: Cell<Option<(f64, f64)>>,
    /// The last (symbol, timeframe) a drawing key was resolved for.
    pub last_draw_key: RefCell<Option<(String, Timeframe)>>,
    pub extended_hours: bool,
    /// Blank slots right of the latest bar.
    pub candle_offset: i64,
    pub style: ChartStyle,
}
