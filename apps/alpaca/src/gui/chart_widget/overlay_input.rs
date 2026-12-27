//! Modal chart-overlay click routing.

use super::*;

pub(crate) fn click(state: &Rc<RefCell<AppState>>, area: &DrawingArea, x: f64, y: f64) -> bool {
    let width = area_width(area);
    let height = area_height(area);
    if crate::gui::volume_profile::click(state, area, width, height, x, y) {
        return true;
    }
    if crate::gui::replay::click(state, area, width, height, x, y) {
        return true;
    }
    // Event badges are small targets below the candles; they win over the
    // drawing and measure tools so their details stay reachable.
    super::events::badge_click(state, area, x, y)
}
