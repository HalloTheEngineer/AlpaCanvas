//! A compact close-price sparkline for the overview header.

use alpa_domain::Bar;
use alpa_theme::Token;
use gtk4::prelude::*;
use rust_decimal::prelude::ToPrimitive;

const SESSIONS: usize = 60;

pub(super) fn widget(bars: &[Bar], width: i32, height: i32) -> gtk4::DrawingArea {
    let area = gtk4::DrawingArea::new();
    area.add_css_class("overview-sparkline");
    super::super::ui_scale::content_size(&area, width, height);
    area.set_hexpand(true);
    area.set_valign(gtk4::Align::Center);

    let closes = bars
        .iter()
        .skip(bars.len().saturating_sub(SESSIONS))
        .filter_map(|bar| bar.close.to_f64())
        .collect::<Vec<_>>();
    area.set_draw_func(move |_, cairo, width, height| {
        cairo.save().ok();
        let (width, height) =
            super::super::ui_scale::begin(cairo, width, height, super::super::theme::ui_factor());
        let (grid_r, grid_g, grid_b, grid_a) = super::super::theme::rgba(Token::ChartGrid);
        cairo.set_source_rgba(grid_r, grid_g, grid_b, grid_a * 0.6);
        cairo.set_line_width(1.0);
        for fraction in [0.0, 0.5, 1.0] {
            let y = 4.0 + (height - 8.0) * fraction;
            cairo.move_to(0.0, y);
            cairo.line_to(width, y);
            cairo.stroke().ok();
        }
        cairo.set_source_rgba(grid_r, grid_g, grid_b, grid_a * 0.28);
        for fraction in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let x = width * fraction;
            cairo.move_to(x, 4.0);
            cairo.line_to(x, height - 4.0);
            cairo.stroke().ok();
        }
        if closes.len() < 2 {
            cairo.restore().ok();
            return;
        }
        let (low, high) = closes
            .iter()
            .fold((f64::MAX, f64::MIN), |(low, high), value| {
                (low.min(*value), high.max(*value))
            });
        let span = (high - low).max(0.01);
        let point = |index: usize| {
            let x = width * index as f64 / (closes.len() - 1) as f64;
            let y = 4.0 + (height - 8.0) * (1.0 - (closes[index] - low) / span);
            (x, y)
        };
        let (r, g, b, a) = super::super::theme::rgba(Token::Accent);
        // Soft fill under the line.
        cairo.move_to(0.0, height - 4.0);
        for index in 0..closes.len() {
            let (x, y) = point(index);
            cairo.line_to(x, y);
        }
        cairo.line_to(width, height - 4.0);
        cairo.close_path();
        cairo.set_source_rgba(r, g, b, a * 0.16);
        cairo.fill().ok();

        cairo.set_source_rgba(r, g, b, a);
        cairo.set_line_width(2.0);
        for index in 0..closes.len() {
            let (x, y) = point(index);
            if index == 0 {
                cairo.move_to(x, y);
            } else {
                cairo.line_to(x, y);
            }
        }
        cairo.stroke().ok();
        let (last_x, last_y) = point(closes.len() - 1);
        let last_x = (last_x - 4.0).max(4.0);
        let last_y = last_y.clamp(6.0, (height - 6.0).max(6.0));
        let (bright_r, bright_g, bright_b, bright_a) =
            super::super::theme::rgba(Token::AccentBright);
        cairo.set_source_rgba(bright_r, bright_g, bright_b, bright_a * 0.22);
        cairo.arc(last_x, last_y, 6.0, 0.0, std::f64::consts::TAU);
        cairo.fill().ok();
        cairo.set_source_rgba(bright_r, bright_g, bright_b, bright_a);
        cairo.arc(last_x, last_y, 3.2, 0.0, std::f64::consts::TAU);
        cairo.fill().ok();
        cairo.restore().ok();
    });
    area
}
