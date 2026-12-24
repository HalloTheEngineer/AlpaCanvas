//! Score gauge for the −100…+100 research scale.

use super::paint::{rounded, source};
use crate::gui::theme;
use alpa_theme::Token;
use gtk4::prelude::*;
use gtk4::{cairo, Box as GtkBox, DrawingArea, Label, Orientation};
use std::cell::Cell;
use std::f64::consts::TAU;
use std::rc::Rc;

pub(crate) struct ScoreGauge {
    pub root: GtkBox,
    area: DrawingArea,
    value: Rc<Cell<Option<i32>>>,
}

impl ScoreGauge {
    pub(crate) fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 2);
        root.add_css_class("ui-gauge");
        let area = DrawingArea::new();
        area.set_content_height(30);
        area.set_hexpand(true);
        let value = Rc::new(Cell::new(None));
        {
            let value = value.clone();
            area.set_draw_func(move |_, cr, width, height| {
                draw(cr, f64::from(width), f64::from(height), value.get());
            });
        }
        {
            let redraw = area.clone();
            theme::on_theme_change(&area, move || redraw.queue_draw());
        }
        root.append(&area);

        let scale = GtkBox::new(Orientation::Horizontal, 0);
        scale.add_css_class("ui-gauge-scale");
        let low = Label::new(Some("−100"));
        let mid = Label::new(Some("0"));
        let high = Label::new(Some("+100"));
        for (label, align) in [(&low, 0.0), (&mid, 0.5), (&high, 1.0)] {
            label.set_xalign(align);
            label.set_hexpand(true);
            label.set_halign(match align {
                a if a < 0.25 => gtk4::Align::Start,
                a if a > 0.75 => gtk4::Align::End,
                _ => gtk4::Align::Center,
            });
            label.add_css_class("ui-gauge-scale-label");
            scale.append(label);
        }
        root.append(&scale);

        Self { root, area, value }
    }

    /// Show a score, or hide the marker when the run has none.
    pub(crate) fn set_score(&self, score: Option<i32>) {
        self.value.set(score);
        self.area.queue_draw();
    }

    pub(crate) fn status_json(&self) -> serde_json::Value {
        let score = self.value.get();
        serde_json::json!({
            "score": score,
            "fraction": score.map(fraction),
            "marker_visible": score.is_some(),
        })
    }
}

/// Map a score onto the 0…1 track position.
pub(crate) fn fraction(score: i32) -> f64 {
    (f64::from(score.clamp(-100, 100)) + 100.0) / 200.0
}

fn draw(cr: &cairo::Context, width: f64, height: f64, value: Option<i32>) {
    let pad = 12.0;
    let track_width = (width - pad * 2.0).max(1.0);
    let track_height = 10.0;
    let top = (height - track_height) / 2.0;

    let gradient = cairo::LinearGradient::new(pad, 0.0, pad + track_width, 0.0);
    for (offset, token) in [(0.0, Token::Down), (0.5, Token::Muted), (1.0, Token::Up)] {
        let (red, green, blue, alpha) = theme::rgba(token);
        gradient.add_color_stop_rgba(offset, red, green, blue, alpha * 0.85);
    }
    rounded(cr, pad, top, track_width, track_height, track_height / 2.0);
    let _ = cr.set_source(&gradient);
    let _ = cr.fill();

    source(cr, Token::Border, 0.9);
    rounded(
        cr,
        pad + track_width / 2.0 - 0.5,
        top - 3.0,
        1.0,
        track_height + 6.0,
        0.5,
    );
    let _ = cr.fill();

    let Some(score) = value else {
        return;
    };
    let x = pad + fraction(score) * track_width;
    source(cr, Token::Text, 1.0);
    rounded(cr, x - 1.5, top - 6.0, 3.0, track_height + 12.0, 1.5);
    let _ = cr.fill();
    cr.arc(x, top + track_height / 2.0, 4.5, 0.0, TAU);
    let _ = cr.fill();
}

#[cfg(test)]
mod tests {
    use super::fraction;

    #[test]
    fn score_maps_onto_the_full_track() {
        assert_eq!(fraction(-100), 0.0);
        assert_eq!(fraction(0), 0.5);
        assert_eq!(fraction(100), 1.0);
        assert_eq!(fraction(-250), 0.0);
        assert_eq!(fraction(250), 1.0);
        assert!((fraction(40) - 0.7).abs() < f64::EPSILON);
    }
}
