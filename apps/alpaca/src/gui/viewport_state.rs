//! What the chart is looking at: the visible bar count, the viewport offset,
//! the crosshair and measure readouts, the price range, the chart/equity view,
//! the running view animation, and the volume-profile session.

use crate::gui::app::MeasureState;
use crate::gui::motion::ViewAnim;
use crate::gui::ui_state::ChartView;
use crate::gui::volume_profile::VolumeProfileSession;

pub struct ViewportState {
    pub visible: usize,
    pub offset: i64,
    pub hover: Option<(f64, f64)>,
    pub measure: Option<MeasureState>,
    pub price_range: Option<(f64, f64)>,
    pub view: ChartView,
    pub view_anim: Option<ViewAnim>,
    pub volume_profile: VolumeProfileSession,
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            visible: 140,
            offset: 0,
            hover: None,
            measure: None,
            price_range: None,
            view: ChartView::Chart,
            view_anim: None,
            volume_profile: VolumeProfileSession::default(),
        }
    }
}
