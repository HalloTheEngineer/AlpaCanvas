//! Wheel gesture routing for the price chart.
//!
//! Keeping modifier precedence here makes the user-facing gesture map
//! testable without a display and keeps the widget callbacks small.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WheelModifiers {
    pub shift: bool,
    /// Ctrl, or Cmd/Meta on platforms that provide it.
    pub uniform: bool,
    /// Alt, or Option on macOS.
    pub alternate: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WheelRegion {
    Plot,
    PriceAxis,
    OtherChart,
    Outside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WheelAction {
    ZoomX,
    PanX,
    ZoomXy,
    ZoomY,
}

/// Resolve the requested wheel action. The price axis is an explicit Y-only
/// target; elsewhere Alt/Option requests Y zoom, Ctrl/Cmd requests uniform
/// zoom, and Shift requests a horizontal pan. XY and Y zoom apply throughout
/// the chart, including volume and indicator panes; margins retain X zoom.
pub(crate) fn action(modifiers: WheelModifiers, region: WheelRegion) -> WheelAction {
    let requested = if region == WheelRegion::PriceAxis || modifiers.alternate {
        WheelAction::ZoomY
    } else if modifiers.uniform {
        WheelAction::ZoomXy
    } else if modifiers.shift {
        WheelAction::PanX
    } else {
        WheelAction::ZoomX
    };
    match (requested, region) {
        (WheelAction::ZoomXy, WheelRegion::Plot | WheelRegion::OtherChart) => WheelAction::ZoomXy,
        (WheelAction::ZoomXy, _) => WheelAction::ZoomX,
        (
            WheelAction::ZoomY,
            WheelRegion::Plot | WheelRegion::PriceAxis | WheelRegion::OtherChart,
        ) => WheelAction::ZoomY,
        (WheelAction::ZoomY, _) => WheelAction::ZoomX,
        (other, _) => other,
    }
}

/// Delta used by a wheel zoom. Vertical wheel input is the normal source;
/// Shift+Ctrl can still use the dominant trackpad axis.
pub(crate) fn zoom_delta(dx: f64, dy: f64, shift: bool) -> f64 {
    if shift && dx.abs() > dy.abs() {
        dx
    } else {
        dy
    }
}

/// Delta used by Shift+wheel horizontal panning. Either a horizontal
/// trackpad swipe or a vertical wheel notch can drive it.
pub(crate) fn pan_delta(dx: f64, dy: f64) -> f64 {
    if dx.abs() > dy.abs() {
        dx
    } else {
        dy
    }
}

/// Offset after a Shift+wheel pan. Positive wheel deltas move toward newer
/// bars; negative deltas move into older history. The existing one-screen
/// future padding and oldest-bar limits are preserved.
pub(crate) fn pan_offset(visible: f64, offset: f64, len: usize, delta: f64) -> f64 {
    if len == 0 || !visible.is_finite() || !offset.is_finite() || !delta.is_finite() {
        return offset;
    }
    let visible = visible.max(1.0);
    let bars = delta.clamp(-3.0, 3.0) * visible * 0.08;
    (offset - bars).clamp(-(visible - 1.0), (len as f64 - 1.0).max(0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn modifiers(shift: bool, uniform: bool, alternate: bool) -> WheelModifiers {
        WheelModifiers {
            shift,
            uniform,
            alternate,
        }
    }

    #[test]
    fn plain_and_shift_have_distinct_jobs() {
        assert_eq!(
            action(WheelModifiers::default(), WheelRegion::Plot),
            WheelAction::ZoomX
        );
        assert_eq!(
            action(modifiers(true, false, false), WheelRegion::Plot),
            WheelAction::PanX
        );
    }

    #[test]
    fn uniform_and_alternate_modifiers_are_explicit() {
        assert_eq!(
            action(modifiers(false, true, false), WheelRegion::Plot),
            WheelAction::ZoomXy
        );
        assert_eq!(
            action(modifiers(false, false, true), WheelRegion::Plot),
            WheelAction::ZoomY
        );
        assert_eq!(
            action(WheelModifiers::default(), WheelRegion::PriceAxis),
            WheelAction::ZoomY
        );
    }

    #[test]
    fn price_axis_and_alternate_take_precedence() {
        assert_eq!(
            action(modifiers(true, true, false), WheelRegion::PriceAxis),
            WheelAction::ZoomY
        );
        assert_eq!(
            action(modifiers(true, true, true), WheelRegion::Plot),
            WheelAction::ZoomY
        );
        assert_eq!(
            action(modifiers(true, true, false), WheelRegion::Plot),
            WheelAction::ZoomXy
        );
    }

    #[test]
    fn modified_zoom_covers_chart_panes_but_not_margins() {
        for region in [WheelRegion::Plot, WheelRegion::OtherChart] {
            assert_eq!(
                action(modifiers(false, true, false), region),
                WheelAction::ZoomXy
            );
            assert_eq!(
                action(modifiers(false, false, true), region),
                WheelAction::ZoomY
            );
        }
        assert_eq!(
            action(modifiers(false, true, false), WheelRegion::Outside),
            WheelAction::ZoomX
        );
        assert_eq!(
            action(modifiers(false, false, true), WheelRegion::Outside),
            WheelAction::ZoomX
        );
    }

    #[test]
    fn pan_accepts_either_trackpad_axis() {
        assert_eq!(pan_delta(2.0, 1.0), 2.0);
        assert_eq!(pan_delta(1.0, 2.0), 2.0);
        assert_eq!(zoom_delta(2.0, 1.0, false), 1.0);
        assert_eq!(zoom_delta(2.0, 1.0, true), 2.0);
    }

    #[test]
    fn pan_offset_moves_in_the_wheel_direction_and_clamps() {
        assert_eq!(pan_offset(100.0, 0.0, 500, 1.0), -8.0);
        assert_eq!(pan_offset(100.0, 0.0, 500, -1.0), 8.0);
        assert_eq!(pan_offset(100.0, 0.0, 500, 100.0), -24.0);
        assert_eq!(pan_offset(100.0, 0.0, 500, -100.0), 24.0);
        assert_eq!(pan_offset(100.0, -95.0, 500, 100.0), -99.0);
        assert_eq!(pan_offset(100.0, 495.0, 500, -100.0), 499.0);
        assert_eq!(pan_offset(100.0, 7.0, 0, 1.0), 7.0);
    }
}
