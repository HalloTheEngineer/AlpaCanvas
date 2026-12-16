//! Company logos for treemap tiles, cached as Cairo surfaces.

use super::paint::Painter;
use crate::gui::heatmap::HeatmapWindow;
use crate::gui::logos;
use gtk4::cairo;
use gtk4::gdk;
use gtk4::gdk::prelude::*;
use gtk4::prelude::*;
use std::collections::{HashMap, HashSet};
use std::f64::consts::TAU;
use std::rc::Rc;

#[derive(Clone)]
struct LogoAsset {
    surface: cairo::ImageSurface,
    /// The logo's own square background is opaque, so it fills the circle on
    /// its own and needs no backing disc.
    opaque: bool,
}

/// Logo surfaces keyed by ticker. `None` records a symbol the provider could
/// not resolve, so drawing does not retry it on every frame.
#[derive(Default)]
pub(crate) struct LogoCache {
    revision: u64,
    surfaces: HashMap<String, Option<LogoAsset>>,
    pending: HashSet<String>,
}

pub(crate) fn draw(
    window: &Rc<HeatmapWindow>,
    painter: &Painter,
    cr: &cairo::Context,
    ticker: &str,
    center_x: f64,
    top: f64,
    size: f64,
) {
    if size < 12.0 || ticker.is_empty() {
        return;
    }
    refresh_revision(window);
    let cached = window.logos.borrow().surfaces.get(ticker).cloned();
    match cached {
        Some(Some(asset)) => paint_logo(cr, &asset, center_x, top, size),
        Some(None) => paint_fallback(painter, cr, ticker, center_x, top, size),
        None => {
            request(window, ticker);
            paint_fallback(painter, cr, ticker, center_x, top, size);
        }
    }
}

fn refresh_revision(window: &HeatmapWindow) {
    let revision = logos::revision();
    let mut cache = window.logos.borrow_mut();
    if cache.revision == revision {
        return;
    }
    cache.revision = revision;
    cache.surfaces.clear();
    cache.pending.clear();
}

fn request(window: &Rc<HeatmapWindow>, ticker: &str) {
    if !window.logos.borrow_mut().pending.insert(ticker.to_string()) {
        return;
    }
    let revision = logos::revision();
    let symbol = ticker.to_string();
    let weak = Rc::downgrade(window);
    logos::texture_hd(ticker, move |texture| {
        let asset = texture.as_ref().and_then(to_asset);
        let Some(window) = weak.upgrade() else {
            return;
        };
        if logos::revision() != revision {
            return;
        }
        let mut cache = window.logos.borrow_mut();
        cache.pending.remove(&symbol);
        cache.surfaces.insert(symbol, asset);
        drop(cache);
        window.drawing.queue_draw();
    });
}

fn to_asset(texture: &gdk::Texture) -> Option<LogoAsset> {
    let width = texture.width();
    let height = texture.height();
    if width <= 0 || height <= 0 {
        return None;
    }
    let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    let stride = surface.stride() as usize;
    let opaque = {
        let mut data = surface.data().ok()?;
        texture.download(&mut data, stride);
        // Cairo's ARGB32 stores alpha last on little-endian targets. A corner
        // with alpha means the logo has transparency and needs a backing disc.
        let width = width as usize;
        let height = height as usize;
        [
            (0, 0),
            (width - 1, 0),
            (0, height - 1),
            (width - 1, height - 1),
        ]
        .iter()
        .all(|(x, y)| data[y * stride + x * 4 + 3] >= 250)
    };
    surface.mark_dirty();
    Some(LogoAsset { surface, opaque })
}

fn paint_logo(cr: &cairo::Context, asset: &LogoAsset, cx: f64, top: f64, size: f64) {
    let radius = size / 2.0;
    let cy = top + radius;
    cr.save().ok();
    if !asset.opaque {
        cr.arc(cx, cy, radius, 0.0, TAU);
        cr.set_source_rgba(1.0, 1.0, 1.0, 0.96);
        cr.fill().ok();
    }
    cr.arc(cx, cy, radius, 0.0, TAU);
    cr.clip();
    let surface = &asset.surface;
    let width = f64::from(surface.width());
    let height = f64::from(surface.height());
    let scale = (radius * 2.0) / width.max(height).max(1.0);
    let draw_width = width * scale;
    let draw_height = height * scale;
    cr.translate(cx - draw_width / 2.0, cy - draw_height / 2.0);
    cr.scale(scale, scale);
    cr.set_source_surface(surface, 0.0, 0.0).ok();
    cr.paint().ok();
    cr.restore().ok();
}

fn paint_fallback(
    painter: &Painter,
    cr: &cairo::Context,
    ticker: &str,
    cx: f64,
    top: f64,
    size: f64,
) {
    let radius = size / 2.0;
    let cy = top + radius;
    cr.arc(cx, cy, radius, 0.0, TAU);
    cr.set_source_rgba(0.0, 0.0, 0.0, 0.28);
    cr.fill().ok();
    let letter = ticker
        .chars()
        .next()
        .unwrap_or('?')
        .to_string()
        .to_uppercase();
    let font = (size * 0.46).clamp(9.0, 22.0);
    let (_, height) = painter.measure(&letter, font, true, size);
    painter.centered(
        cr,
        cx,
        cy - height / 2.0,
        size,
        &letter,
        font,
        true,
        (1.0, 1.0, 1.0),
        0.92,
    );
}
