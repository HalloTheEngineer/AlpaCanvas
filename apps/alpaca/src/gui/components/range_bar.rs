//! Current-price, scenario-range, and target bar for the price model.

use super::paint::{rounded, source};
use alpa_theme::Token;
use gtk4::prelude::*;
use gtk4::{cairo, Box as GtkBox, DrawingArea, Grid, Label, Orientation};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) struct PriceRangeBar {
    pub root: GtkBox,
    area: DrawingArea,
    values: Rc<Cell<Option<[f64; 4]>>>,
    legend: [Label; 4],
}

impl PriceRangeBar {
    pub(crate) fn new() -> Self {
        let root = GtkBox::new(Orientation::Vertical, 4);
        root.add_css_class("ui-range");
        let area = DrawingArea::new();
        area.set_content_height(34);
        area.set_hexpand(true);
        let values: Rc<Cell<Option<[f64; 4]>>> = Rc::new(Cell::new(None));
        {
            let values = values.clone();
            area.set_draw_func(move |_, cr, width, height| {
                draw(cr, f64::from(width), f64::from(height), values.get());
            });
        }
        {
            let redraw = area.clone();
            crate::gui::theme::on_theme_change(&area, move || redraw.queue_draw());
        }
        root.append(&area);

        let grid = Grid::new();
        grid.add_css_class("ui-range-legend");
        grid.set_column_spacing(8);
        grid.set_row_spacing(2);
        grid.set_column_homogeneous(true);
        grid.set_hexpand(true);
        let mut legend: Vec<Label> = Vec::with_capacity(4);
        for (column, caption) in ["LOW", "CURRENT", "TARGET", "HIGH"].into_iter().enumerate() {
            let cell = GtkBox::new(Orientation::Vertical, 0);
            let name = Label::new(Some(caption));
            name.set_xalign(0.0);
            name.add_css_class("ui-metric-label");
            cell.append(&name);
            let value = Label::new(Some("—"));
            value.set_xalign(0.0);
            value.add_css_class("ui-range-value");
            cell.append(&value);
            grid.attach(&cell, column as i32, 0, 1, 1);
            legend.push(value);
        }
        root.append(&grid);

        Self {
            root,
            area,
            values,
            legend: legend.try_into().unwrap_or_else(|_| unreachable!()),
        }
    }

    /// Set current, low, target, and high prices.
    pub(crate) fn set_range(&self, current: f64, low: f64, target: f64, high: f64) {
        self.values.set(Some([current, low, target, high]));
        for (label, value) in self.legend.iter().zip([low, current, target, high]) {
            label.set_text(&format!("${value:.2}"));
        }
        self.area.queue_draw();
    }

    pub(crate) fn clear(&self) {
        self.values.set(None);
        for label in &self.legend {
            label.set_text("—");
        }
        self.area.queue_draw();
    }

    pub(crate) fn status_json(&self) -> serde_json::Value {
        match self.values.get() {
            Some([current, low, target, high]) => serde_json::json!({
                "visible": true,
                "current": current,
                "low": low,
                "target": target,
                "high": high,
                "target_fraction": fraction(target, low, high, current),
            }),
            None => serde_json::json!({"visible": false}),
        }
    }
}

/// Axis limits that always include the current price with a small margin.
pub(crate) fn domain(current: f64, low: f64, high: f64) -> (f64, f64) {
    let min = low.min(current);
    let max = high.max(current);
    let span = (max - min).abs();
    let padding = if span > f64::EPSILON {
        span * 0.08
    } else {
        1.0
    };
    (min - padding, max + padding)
}

/// Position of a value inside an axis, clamped to 0…1.
pub(crate) fn fraction(value: f64, low: f64, high: f64, current: f64) -> f64 {
    let (min, max) = domain(current, low, high);
    if (max - min).abs() <= f64::EPSILON {
        return 0.5;
    }
    ((value - min) / (max - min)).clamp(0.0, 1.0)
}

fn draw(cr: &cairo::Context, width: f64, _height: f64, values: Option<[f64; 4]>) {
    let Some([current, low, target, high]) = values else {
        return;
    };
    let pad = 10.0;
    let track_width = (width - pad * 2.0).max(1.0);
    let (min, max) = domain(current, low, high);
    let position = |value: f64| {
        if (max - min).abs() <= f64::EPSILON {
            pad + track_width / 2.0
        } else {
            pad + ((value - min) / (max - min)).clamp(0.0, 1.0) * track_width
        }
    };

    source(cr, Token::Border, 1.0);
    rounded(cr, pad, 11.0, track_width, 4.0, 2.0);
    let _ = cr.fill();

    let (left, right) = (position(low), position(high));
    source(cr, Token::Accent, 0.20);
    rounded(cr, left, 7.0, (right - left).max(2.0), 12.0, 6.0);
    let _ = cr.fill();

    let tone = if target >= current {
        Token::Up
    } else {
        Token::Down
    };
    source(cr, tone, 1.0);
    rounded(cr, position(target) - 2.0, 3.0, 4.0, 20.0, 2.0);
    let _ = cr.fill();

    source(cr, Token::Text, 0.95);
    rounded(cr, position(current) - 1.0, 5.0, 2.0, 16.0, 1.0);
    let _ = cr.fill();
}

#[cfg(test)]
mod tests {
    use super::{domain, fraction};

    #[test]
    fn the_axis_always_contains_the_current_price() {
        let (min, max) = domain(97.14, 109.70, 127.71);
        assert!(min < 97.14 && max > 127.71);
        let (min, max) = domain(140.0, 109.70, 127.71);
        assert!(min < 109.70 && max > 140.0);
    }

    #[test]
    fn markers_keep_their_order_inside_the_track() {
        let current = fraction(97.14, 109.70, 127.71, 97.14);
        let low = fraction(109.70, 109.70, 127.71, 97.14);
        let target = fraction(118.71, 109.70, 127.71, 97.14);
        let high = fraction(127.71, 109.70, 127.71, 97.14);
        assert!(current < low);
        assert!(low < target && target < high);
        assert!(current > 0.0 && high < 1.0);
        // A flat scenario still centres its single value.
        assert_eq!(fraction(5.0, 5.0, 5.0, 5.0), 0.5);
    }
}
