//! Cairo treemap rendering, hit testing, and viewport zoom.

use super::{HeatmapSource, HeatmapWindow};
use crate::gui::theme;

mod layout;
mod logo;
mod paint;
mod text;

pub(crate) use layout::short_sector;
pub(crate) use layout::LayoutCache;
use layout::LayoutKey;
pub(crate) use logo::LogoCache;
pub(crate) use paint::PaintCache;
use paint::Painter;
pub(crate) use text::TextCache;

use alpa_domain::TreemapRect;
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::prelude::*;
use std::rc::Rc;

/// Deep enough that any single constituent can fill the viewport. Labels are
/// capped in screen space, so the limit is only about numeric headroom.
const MAX_ZOOM: f64 = 256.0;

pub(crate) fn redraw(window: &HeatmapWindow) {
    redraw_map(window);
    window.legend.queue_draw();
}

pub(crate) fn redraw_map(window: &HeatmapWindow) {
    window.drawing.queue_draw();
}

fn to_virtual(window: &HeatmapWindow, x: f64, y: f64) -> (f64, f64) {
    let zoom = window.zoom.get().max(0.01);
    let (pan_x, pan_y) = window.pan.get();
    ((x + pan_x) / zoom, (y + pan_y) / zoom)
}

pub(crate) fn hit_test(window: &HeatmapWindow, x: f64, y: f64) -> Option<usize> {
    let (x, y) = to_virtual(window, x, y);
    window
        .layout
        .borrow()
        .placed
        .iter()
        .find(|placed| placed.rect.contains(x, y))
        .map(|placed| placed.tile)
}

/// Sector header under the pointer, used for click-to-focus.
pub(crate) fn header_at(window: &HeatmapWindow, x: f64, y: f64) -> Option<String> {
    let (x, y) = to_virtual(window, x, y);
    window
        .layout
        .borrow()
        .headers
        .iter()
        .find(|header| header.rect.contains(x, y))
        .map(|header| header.label.clone())
}

/// Update the hovered tile. Returns true when the tile changed.
pub(crate) fn set_hover(window: &HeatmapWindow, x: f64, y: f64) -> bool {
    let hit = hit_test(window, x, y);
    let mut state = window.state.borrow_mut();
    if state.hover == hit {
        return false;
    }
    state.hover = hit;
    true
}

pub(crate) fn clear_hover(window: &HeatmapWindow) -> bool {
    let mut state = window.state.borrow_mut();
    if state.hover.is_none() {
        return false;
    }
    state.hover = None;
    true
}

/// Zoom around the cursor and keep the point under it fixed. Returns true when
/// the zoom changed.
pub(crate) fn zoom_at(window: &HeatmapWindow, x: f64, y: f64, factor: f64) -> bool {
    let old = window.zoom.get();
    let next = (old * factor).clamp(1.0, MAX_ZOOM);
    if (next - old).abs() < 0.001 {
        return false;
    }
    let (pan_x, pan_y) = window.pan.get();
    let virtual_x = (x + pan_x) / old;
    let virtual_y = (y + pan_y) / old;
    let (width, height) = crate::gui::ui_scale::logical_widget(&window.drawing, theme::ui_factor());
    let next_x = (virtual_x * next - x).clamp(0.0, (width * (next - 1.0)).max(0.0));
    let next_y = (virtual_y * next - y).clamp(0.0, (height * (next - 1.0)).max(0.0));
    window.zoom.set(next);
    window.zoom_changed.set(true);
    window.pan.set((next_x, next_y));
    true
}

pub(crate) fn pan_by(window: &HeatmapWindow, delta_x: f64, delta_y: f64) -> bool {
    let zoom = window.zoom.get();
    if zoom <= 1.0 {
        return false;
    }
    let current @ (pan_x, pan_y) = window.pan.get();
    let (width, height) = crate::gui::ui_scale::logical_widget(&window.drawing, theme::ui_factor());
    let max_x = (width * (zoom - 1.0)).max(0.0);
    let max_y = (height * (zoom - 1.0)).max(0.0);
    let next = (
        (pan_x - delta_x).clamp(0.0, max_x),
        (pan_y - delta_y).clamp(0.0, max_y),
    );
    if next == current {
        return false;
    }
    window.pan.set(next);
    true
}

pub(crate) fn reset(window: &HeatmapWindow) {
    window.zoom.set(1.0);
    window.zoom_changed.set(true);
    window.pan.set((0.0, 0.0));
}

pub(crate) fn draw(
    window: &Rc<HeatmapWindow>,
    area: &gtk4::DrawingArea,
    cr: &cairo::Context,
    width: f64,
    height: f64,
) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let background = theme::rgb(Token::Bg);
    cr.set_source_rgb(background.0, background.1, background.2);
    cr.paint().ok();
    logo::refresh(window);
    let direct_logos = window.zoom_changed.replace(false);

    let state = window.state.borrow();
    let Some(data) = state.data.as_ref() else {
        let text = if state.loading {
            "Loading…".to_string()
        } else if let Some(error) = &state.error {
            error.clone()
        } else if matches!(state.source, HeatmapSource::Portfolio) {
            "No open positions".to_string()
        } else {
            "No data".to_string()
        };
        paint::message(area, cr, width, height, &text, theme::rgb(Token::Muted));
        return;
    };
    if data.tiles.is_empty() {
        let text = if matches!(state.source, HeatmapSource::Portfolio) {
            "No open positions"
        } else {
            "No constituents returned"
        };
        paint::message(area, cr, width, height, text, theme::rgb(Token::Muted));
        return;
    }

    let key = LayoutKey {
        revision: state.revision,
        metric: state.metric,
        size: state.size_mode,
        group: state.group_sector,
        scan: state.source.is_scan(),
        focus: state.focus.clone(),
        width,
        height,
    };
    {
        let mut cache = window.layout.borrow_mut();
        if cache.key.as_ref() != Some(&key) {
            cache.rebuild(data, key);
        }
    }
    let cache = window.layout.borrow();
    if cache.placed.is_empty() {
        paint::message(
            area,
            cr,
            width,
            height,
            "No companies in this sector",
            theme::rgb(Token::Muted),
        );
        return;
    }
    let painter = Painter::with_cache(area, window.text.clone());
    let mut paint_cache = window.paint.borrow_mut();
    let paints = paint_cache.get(data, state.revision, state.metric, state.scale);
    let mut labels = window.labels.borrow_mut();
    labels.clear();

    let zoom = window.zoom.get().max(0.01);
    let (pan_x, pan_y) = window.pan.get();
    let viewport = TreemapRect {
        x: 0.0,
        y: 0.0,
        width,
        height,
    };
    let to_screen = |rect: TreemapRect| TreemapRect {
        x: rect.x * zoom - pan_x,
        y: rect.y * zoom - pan_y,
        width: rect.width * zoom,
        height: rect.height * zoom,
    };
    let visible = |rect: TreemapRect| {
        rect.x + rect.width >= 0.0
            && rect.y + rect.height >= 0.0
            && rect.x <= viewport.width
            && rect.y <= viewport.height
    };

    // Fills live in virtual treemap space; labels and headers are painted
    // afterwards in screen space so their sizes can be capped and small tiles
    // reveal text and logos as the user zooms.
    cr.save().ok();
    cr.translate(-pan_x, -pan_y);
    cr.scale(zoom, zoom);
    for placed in &cache.placed {
        let Some(paint) = paints.get(placed.tile) else {
            continue;
        };
        let screen = to_screen(placed.rect);
        if !visible(screen) {
            continue;
        }
        paint::draw_tile_fill(cr, placed.rect, paint, zoom);
        labels.push((screen, placed.tile));
    }
    cr.restore().ok();

    for (rect, tile_index) in labels.iter() {
        let (Some(tile), Some(paint)) = (data.tiles.get(*tile_index), paints.get(*tile_index))
        else {
            continue;
        };
        paint::draw_tile_labels(
            window,
            &painter,
            cr,
            *rect,
            *tile_index,
            tile,
            paint,
            direct_logos,
        );
    }
    for header in &cache.headers {
        let rect = to_screen(header.rect);
        if visible(rect) {
            paint::draw_header(&painter, cr, rect, &header.label);
        }
    }

    if let Some(hover) = state.hover {
        if let Some(placed) = cache.placed.iter().find(|placed| placed.tile == hover) {
            let rect = to_screen(placed.rect);
            if visible(rect) {
                let line = 1.5;
                cr.set_source_rgb(1.0, 1.0, 1.0);
                cr.set_line_width(line);
                cr.rectangle(
                    rect.x + line / 2.0,
                    rect.y + line / 2.0,
                    (rect.width - line).max(0.5),
                    (rect.height - line).max(0.5),
                );
                cr.stroke().ok();
            }
        }
    }
}

pub(crate) fn draw_legend(
    window: &HeatmapWindow,
    area: &gtk4::DrawingArea,
    cr: &cairo::Context,
    width: f64,
    height: f64,
) {
    paint::draw_legend(window, area, cr, width, height);
}
