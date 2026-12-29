//! Account equity chart renderer and pointer interaction.

mod geometry;
mod overlay;
mod render;

pub(crate) use geometry::*;
pub(crate) use overlay::*;
pub(crate) use render::*;

use super::{ui_scale, AppState, MeasureState};
use crate::gui::theme;
use alpa_chart::{
    axis_money, equity_detailed_time_label, equity_layout, format_measure_duration, money, percent,
    signed_money, summarize_measure, EquityLayout, MeasurePoint, MeasureSummary, Rect,
};
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{pango, DrawingArea};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) fn bg() -> (f64, f64, f64) {
    theme::rgb(Token::Bg)
}
pub(crate) fn panel() -> (f64, f64, f64) {
    theme::rgb(Token::Panel)
}
pub(crate) fn grid() -> (f64, f64, f64) {
    theme::rgb(Token::ChartGrid)
}
pub(crate) fn text() -> (f64, f64, f64) {
    theme::rgb(Token::Text)
}
pub(crate) fn dim() -> (f64, f64, f64) {
    theme::rgb(Token::Muted)
}
pub(crate) fn up() -> (f64, f64, f64) {
    theme::rgb(Token::Up)
}
pub(crate) fn down() -> (f64, f64, f64) {
    theme::rgb(Token::Down)
}
pub(crate) fn accent() -> (f64, f64, f64) {
    theme::rgb(Token::Accent)
}
pub(crate) fn cross() -> (f64, f64, f64) {
    theme::rgb(Token::Crosshair)
}
pub(crate) fn benchmark() -> (f64, f64, f64) {
    theme::rgb(Token::Benchmark)
}

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy)]
pub(crate) struct ChartMode {
    percent: bool,
    base: Option<f64>,
}

impl ChartMode {
    fn percent_from_base(self, value: f64) -> Option<f64> {
        if !self.percent {
            return None;
        }
        let base = self.base.filter(|base| *base != 0.0)?;
        Some((value / base - 1.0) * 100.0)
    }

    fn label(self, value: f64) -> String {
        match self.percent_from_base(value) {
            Some(pct) => format!("{pct:+.2}%"),
            None => money(value),
        }
    }

    fn axis_label(self, value: f64) -> String {
        match self.percent_from_base(value) {
            Some(pct) => format!("{pct:+.1}%"),
            None => axis_money(value),
        }
    }
}

pub(crate) struct Painter {
    context: pango::Context,
}

impl Painter {
    fn new(area: &DrawingArea) -> Self {
        Self {
            context: area.create_pango_context(),
        }
    }

    fn layout(&self, text: &str, size: i32) -> pango::Layout {
        let layout = pango::Layout::new(&self.context);
        let mut font = pango::FontDescription::from_string(super::fonts::numeric_family());
        let size = f64::from(size) * theme::text_factor();
        font.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        let attrs = pango::AttrList::new();
        attrs.insert(pango::AttrFontFeatures::new("tnum"));
        layout.set_attributes(Some(&attrs));
        layout.set_text(text);
        layout
    }

    fn measure(&self, text: &str, size: i32) -> (i32, i32) {
        self.layout(text, size).pixel_size()
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        cr: &cairo::Context,
        x: f64,
        y: f64,
        text: &str,
        color: (f64, f64, f64),
        size: i32,
        align: Align,
    ) {
        let layout = self.layout(text, size);
        let (width, height) = layout.pixel_size();
        let px = match align {
            Align::Left => x,
            Align::Center => x - f64::from(width) / 2.0,
            Align::Right => x - f64::from(width),
        };
        cr.move_to(px, y - f64::from(height) / 2.0);
        set_color(cr, color);
        pangocairo::functions::show_layout(cr, &layout);
    }
}

pub fn build(state: Rc<RefCell<AppState>>) -> DrawingArea {
    let area = DrawingArea::new();
    area.set_hexpand(true);
    area.set_vexpand(true);
    crate::gui::ui_scale::height_request(&area, 240);
    area.set_focusable(true);
    area.add_css_class("chart-canvas");

    {
        let state = state.clone();
        let area_for_draw = area.clone();
        area.set_draw_func(move |_widget, cr, width, height| {
            let state = state.borrow();
            cr.save().ok();
            let (width, height) = ui_scale::begin(cr, width, height, theme::ui_factor());
            draw(&area_for_draw, cr, width, height, &state);
            cr.restore().ok();
        });
    }

    {
        let motion = gtk4::EventControllerMotion::new();
        let state_motion = state.clone();
        let area_motion = area.clone();
        motion.connect_motion(move |_, x, y| {
            let point = ui_scale::logical_point(x, y, theme::ui_factor());
            state_motion.borrow_mut().equity_view.hover = Some(point);
            area_motion.queue_draw();
        });
        let state_leave = state.clone();
        let area_leave = area.clone();
        motion.connect_leave(move |_| {
            state_leave.borrow_mut().equity_view.hover = None;
            area_leave.queue_draw();
        });
        area.add_controller(motion);
    }

    {
        let state = state.clone();
        let area_click = area.clone();
        let click = gtk4::GestureClick::new();
        click.set_button(1);
        click.connect_pressed(move |gesture, _n_press, x, y| {
            area_click.grab_focus();
            let factor = theme::ui_factor();
            let (x, y) = ui_scale::logical_point(x, y, factor);
            let (width, height) = ui_scale::logical_widget(&area_click, factor);
            let Some(point) = measure_point_at(&state.borrow(), width, height, x, y) else {
                return;
            };
            let shift = gesture
                .current_event_state()
                .contains(gtk4::gdk::ModifierType::SHIFT_MASK);
            let mut state = state.borrow_mut();
            let complete = state
                .viewport
                .measure
                .is_some_and(|measure| measure.end.is_some());
            if shift {
                tracing::debug!(time = ?point.time, value = point.value, "measure start");
                state.viewport.measure = Some(MeasureState {
                    start: point,
                    end: None,
                });
            } else if complete {
                tracing::debug!("measure cleared");
                state.viewport.measure = None;
            } else if let Some(measure) = state.viewport.measure.as_mut() {
                tracing::debug!(time = ?point.time, value = point.value, "measure end");
                measure.end = Some(point);
            }
            drop(state);
            area_click.queue_draw();
        });
        area.add_controller(click);
    }

    area
}

#[cfg(test)]
mod tests;
