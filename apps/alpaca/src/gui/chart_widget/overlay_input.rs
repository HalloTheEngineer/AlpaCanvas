//! Modal chart-overlay click routing.

use super::{area_height, area_width};
use crate::gui::AppState;
use gtk4::DrawingArea;
use std::cell::RefCell;
use std::rc::Rc;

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
