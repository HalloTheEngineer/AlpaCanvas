//! Vertical pane stack for the price chart and separate indicator panes.
//!
//! The price/volume layout still comes from `layout_with_range_sessions`. This
//! module only reserves room below it and returns the pane rectangles, keeping
//! existing candle, drawing, and hit-test geometry unchanged.

use crate::{Rect, LEFT, RIGHT, VERTICAL_PADDING};

/// Height reserved at the bottom of the widget for the shared time axis.
pub const AXIS_HEIGHT: f64 = 26.0;
/// Minimum gap between indicator panes.
pub const PANE_GAP: f64 = 6.0;
/// Preferred height of one indicator pane.
pub const PANE_HEIGHT_MAX: f64 = 96.0;
/// Height below which a pane becomes unreadable.
pub const PANE_HEIGHT_MIN: f64 = 48.0;
/// The combined price and volume area should not collapse.
///
/// This is the usable area after the price layout subtracts its own vertical
/// padding, so the reservation below includes that padding as well.
pub const MIN_PRICE_AREA: f64 = 180.0;
/// Keep the price pane usable by limiting how many panes can stack.
pub const MAX_PANES: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct PaneStack {
    /// Height to pass to the price/volume layout.
    pub layout_height: f64,
    /// Rectangles for separate indicator panes, top to bottom.
    pub panes: Vec<Rect>,
}

impl PaneStack {
    pub fn is_empty(&self) -> bool {
        self.panes.is_empty()
    }

    pub fn bottom(&self) -> f64 {
        self.panes.last().map_or(self.layout_height, Rect::bottom)
    }
}

/// Reserve stacked panes below a price/volume layout.
pub fn pane_stack(width: f64, total_height: f64, count: usize) -> PaneStack {
    let count = count.min(MAX_PANES);
    if count == 0 {
        return PaneStack {
            layout_height: total_height,
            panes: Vec::new(),
        };
    }
    let plot_width = (width - LEFT - RIGHT).max(10.0);
    let pane_space = (total_height
        - AXIS_HEIGHT
        - MIN_PRICE_AREA
        - VERTICAL_PADDING
        - (count - 1) as f64 * PANE_GAP)
        .max(0.0);
    let pane_height = (pane_space / count as f64).clamp(PANE_HEIGHT_MIN, PANE_HEIGHT_MAX);
    let layout_height =
        (total_height - AXIS_HEIGHT - pane_height * count as f64 - (count - 1) as f64 * PANE_GAP)
            .max(0.0);
    let panes = (0..count)
        .map(|index| Rect {
            x: LEFT,
            y: layout_height + index as f64 * (pane_height + PANE_GAP),
            w: plot_width,
            h: pane_height,
        })
        .collect();
    PaneStack {
        layout_height,
        panes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_panes_keep_the_full_layout_height() {
        let stack = pane_stack(1200.0, 760.0, 0);
        assert_eq!(stack.layout_height, 760.0);
        assert!(stack.panes.is_empty());
        assert_eq!(stack.bottom(), 760.0);
    }

    #[test]
    fn panes_stack_without_overlapping_and_stop_at_the_axis() {
        let stack = pane_stack(1200.0, 760.0, 3);
        assert_eq!(stack.panes.len(), 3);
        assert!(stack.layout_height - VERTICAL_PADDING >= MIN_PRICE_AREA);
        for pair in stack.panes.windows(2) {
            assert!(pair[0].bottom() + PANE_GAP <= pair[1].y + 1e-9);
        }
        let last = stack.panes.last().unwrap();
        assert!((last.bottom() - (760.0 - AXIS_HEIGHT)).abs() < 1e-9);
        assert_eq!(last.x, LEFT);
        assert!((last.w - (1200.0 - LEFT - RIGHT)).abs() < 1e-9);
    }

    #[test]
    fn pane_count_is_capped() {
        let stack = pane_stack(1200.0, 900.0, 9);
        assert_eq!(stack.panes.len(), MAX_PANES);
    }

    #[test]
    fn minimum_window_height_still_has_a_price_area() {
        let stack = pane_stack(800.0, 560.0, MAX_PANES);
        assert_eq!(stack.panes.len(), MAX_PANES);
        assert!(stack.layout_height >= MIN_PRICE_AREA);
        assert!(stack.panes.last().unwrap().bottom() <= 560.0 - AXIS_HEIGHT + 1e-9);
    }
}
