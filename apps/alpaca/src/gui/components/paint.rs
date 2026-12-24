//! Small Cairo helpers shared by the gauge and the range bar.

use crate::gui::theme;
use alpa_theme::Token;
use gtk4::cairo;

/// Add a rounded-rectangle path to the current context.
pub(crate) fn rounded(cr: &cairo::Context, x: f64, y: f64, width: f64, height: f64, radius: f64) {
    use std::f64::consts::{FRAC_PI_2, PI};
    let radius = radius.min(width / 2.0).min(height / 2.0).max(0.0);
    cr.new_sub_path();
    cr.arc(x + width - radius, y + radius, radius, -FRAC_PI_2, 0.0);
    cr.arc(
        x + width - radius,
        y + height - radius,
        radius,
        0.0,
        FRAC_PI_2,
    );
    cr.arc(x + radius, y + height - radius, radius, FRAC_PI_2, PI);
    cr.arc(x + radius, y + radius, radius, PI, 1.5 * PI);
    cr.close_path();
}

/// Set the source colour from a theme token with an extra alpha multiplier.
pub(crate) fn source(cr: &cairo::Context, token: Token, alpha: f64) {
    let (red, green, blue, base) = theme::rgba(token);
    cr.set_source_rgba(red, green, blue, base * alpha.clamp(0.0, 1.0));
}
