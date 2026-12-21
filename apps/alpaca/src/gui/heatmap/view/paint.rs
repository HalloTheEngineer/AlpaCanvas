//! Tile, header, and legend painting for the treemap.

use super::logo;
use super::text::{CenteredText, FitKey, TextCache, TextSlot};
use crate::gui::heatmap::HeatmapWindow;
use crate::gui::theme;
use alpa_domain::{HeatmapMetric, HeatmapScale, HeatmapTile, TreemapRect};
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::pango;
use gtk4::prelude::*;
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

pub(crate) struct Painter {
    context: pango::Context,
    cache: Option<Rc<RefCell<TextCache>>>,
}

/// Find the first fitting half-pixel size without walking every smaller size.
fn fit_size(size: f64, min_size: f64, mut fits: impl FnMut(f64) -> bool) -> f64 {
    if !size.is_finite() || !min_size.is_finite() || size <= min_size {
        return size.max(min_size);
    }
    if fits(size) {
        return size;
    }
    if !fits(min_size) {
        return min_size;
    }
    let steps = ((size - min_size) / 0.5).ceil() as u32;
    let candidate = |step: u32| (size - f64::from(step) * 0.5).max(min_size);
    let mut low = 1;
    let mut high = steps;
    while low < high {
        let mid = low + (high - low) / 2;
        if fits(candidate(mid)) {
            high = mid;
        } else {
            low = mid + 1;
        }
    }
    candidate(low)
}

impl Painter {
    pub(crate) fn new(area: &gtk4::DrawingArea) -> Self {
        Self {
            context: area.create_pango_context(),
            cache: None,
        }
    }

    pub(crate) fn with_cache(area: &gtk4::DrawingArea, cache: Rc<RefCell<TextCache>>) -> Self {
        Self {
            context: area.create_pango_context(),
            cache: Some(cache),
        }
    }

    fn layout(&self, text: &str, size: f64, bold: bool) -> pango::Layout {
        let layout = pango::Layout::new(&self.context);
        let mut font = pango::FontDescription::new();
        font.set_family(crate::gui::fonts::numeric_family());
        font.set_weight(if bold {
            pango::Weight::Bold
        } else {
            pango::Weight::Normal
        });
        font.set_absolute_size(size * theme::text_factor() * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_text(text);
        layout
    }

    /// Largest size (down to `min_size`) at which the text fits.
    pub(crate) fn fit(
        &self,
        text: &str,
        size: f64,
        min_size: f64,
        bold: bool,
        max_width: f64,
    ) -> f64 {
        fit_size(size, min_size, |size| {
            let (width, _) = self.measure(text, size, bold, max_width);
            width < max_width - 0.5
        })
    }

    fn measure_layout(
        &self,
        text: &str,
        size: f64,
        bold: bool,
        max_width: f64,
    ) -> (pango::Layout, f64, f64) {
        let layout = self.layout(text, size, bold);
        layout.set_width((max_width.max(1.0) * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        let (width, height) = layout.pixel_size();
        (layout, f64::from(width), f64::from(height))
    }

    fn measure(&self, text: &str, size: f64, bold: bool, max_width: f64) -> (f64, f64) {
        let (_, width, height) = self.measure_layout(text, size, bold, max_width);
        (width, height)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(
        &self,
        cr: &cairo::Context,
        x: f64,
        y: f64,
        width: f64,
        text: &str,
        size: f64,
        bold: bool,
        color: (f64, f64, f64),
        alpha: f64,
        align: Align,
    ) {
        if width <= 2.0 {
            return;
        }
        let layout = self.layout(text, size, bold);
        layout.set_width((width * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        let (text_width, _) = layout.pixel_size();
        let x = match align {
            Align::Left => x,
            Align::Center => x + (width - f64::from(text_width)) / 2.0,
            Align::Right => x + width - f64::from(text_width),
        };
        cr.move_to(x.max(0.0), y);
        cr.set_source_rgba(color.0, color.1, color.2, alpha);
        pangocairo::functions::show_layout(cr, &layout);
    }

    fn centered_layout(&self, text: &str, size: f64, bold: bool, max_width: f64) -> CenteredText {
        let layout = self.layout(text, size, bold);
        layout.set_width((max_width * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        layout.set_alignment(pango::Alignment::Center);
        let (_, height) = layout.pixel_size();
        CenteredText::new(layout, f64::from(height))
    }

    /// Fit and shape centered text once, reusing the measured layout for drawing.
    pub(crate) fn fit_centered(
        &self,
        text: &str,
        size: f64,
        min_size: f64,
        bold: bool,
        max_width: f64,
    ) -> CenteredText {
        let target_width = max_width - 0.5;
        let mut measured = Vec::new();
        let size = fit_size(size, min_size, |candidate| {
            let (layout, width, height) = self.measure_layout(text, candidate, bold, max_width);
            let fits = width < target_width;
            measured.push((candidate, layout, height));
            fits
        });
        if let Some((_, layout, height)) = measured
            .into_iter()
            .find(|(candidate, _, _)| candidate.to_bits() == size.to_bits())
        {
            layout.set_alignment(pango::Alignment::Center);
            return CenteredText::new(layout, height);
        }
        self.centered_layout(text, size, bold, max_width)
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn fit_centered_cached(
        &self,
        slot: TextSlot,
        text: &str,
        size: f64,
        min_size: f64,
        bold: bool,
        max_width: f64,
    ) -> CenteredText {
        let Some(cache) = &self.cache else {
            return self.fit_centered(text, size, min_size, bold, max_width);
        };
        let key = FitKey::new(text, size, min_size, bold, max_width);
        let cached = cache.borrow().get(slot, &key);
        if let Some(cached) = cached {
            return cached;
        }
        let centered = self.fit_centered(text, size, min_size, bold, max_width);
        cache.borrow_mut().insert(slot, key, centered.clone());
        centered
    }
}

pub(crate) fn message(
    area: &gtk4::DrawingArea,
    cr: &cairo::Context,
    width: f64,
    height: f64,
    text: &str,
    color: (f64, f64, f64),
) {
    let painter = Painter::new(area);
    let layout = painter.layout(text, 13.0, false);
    layout.set_width(((width - 80.0).max(80.0) * f64::from(pango::SCALE)) as i32);
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.set_alignment(pango::Alignment::Center);
    let (text_width, text_height) = layout.pixel_size();
    cr.move_to(
        (width - f64::from(text_width)) / 2.0,
        (height - f64::from(text_height)) / 2.0,
    );
    cr.set_source_rgb(color.0, color.1, color.2);
    pangocairo::functions::show_layout(cr, &layout);
}

#[derive(PartialEq)]
struct PaintKey {
    revision: u64,
    metric: HeatmapMetric,
    scale: HeatmapScale,
    dark: bool,
}

pub(crate) struct TilePaint {
    color: Rgb,
    foreground: Rgb,
    value_text: String,
}

#[derive(Default)]
pub(crate) struct PaintCache {
    key: Option<PaintKey>,
    tiles: Vec<TilePaint>,
    #[cfg(test)]
    rebuilds: usize,
}

impl PaintCache {
    pub(super) fn get(
        &mut self,
        data: &alpa_domain::HeatmapData,
        revision: u64,
        metric: HeatmapMetric,
        scale: HeatmapScale,
    ) -> &[TilePaint] {
        let key = PaintKey {
            revision,
            metric,
            scale,
            dark: theme::active().is_dark(),
        };
        if self.key.as_ref() != Some(&key) {
            self.tiles = data
                .tiles
                .iter()
                .map(|tile| {
                    let value = metric.value(tile);
                    let color = tile_color(value, scale);
                    TilePaint {
                        color,
                        foreground: text_color(color),
                        value_text: value
                            .map_or_else(|| "—".to_string(), |value| metric.format_value(value)),
                    }
                })
                .collect();
            self.key = Some(key);
            #[cfg(test)]
            {
                self.rebuilds += 1;
            }
        }
        &self.tiles
    }
}

/// Paint the tile rectangle. Text and logos are drawn later, in screen space,
/// so they stay crisp and keep a fixed size ceiling at deep zoom.
pub(crate) fn draw_tile_fill(cr: &cairo::Context, rect: TreemapRect, paint: &TilePaint, zoom: f64) {
    let zoom = zoom.max(0.01);
    let gap = if rect.width * zoom > 3.0 && rect.height * zoom > 3.0 {
        0.75 / zoom
    } else {
        0.0
    };
    let color = paint.color;
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.rectangle(
        rect.x + gap,
        rect.y + gap,
        (rect.width - gap * 2.0).max(0.5),
        (rect.height - gap * 2.0).max(0.5),
    );
    cr.fill().ok();
}

/// Draw ticker, value, and logo for one tile. `rect` is already in screen
/// space, so a tile that was too small at 1x reveals its labels as it grows.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_tile_labels(
    window: &Rc<HeatmapWindow>,
    painter: &Painter,
    cr: &cairo::Context,
    rect: TreemapRect,
    tile_index: usize,
    tile: &HeatmapTile,
    paint: &TilePaint,
    direct_logos: bool,
) {
    if rect.width < 30.0 || rect.height < 14.0 {
        return;
    }
    let inner_width = (rect.width - 8.0).max(4.0);
    let smallest = rect.width.min(rect.height).max(1.0);
    let ticker_size = (smallest * 0.17).clamp(12.0, 30.0);
    let value_size = (smallest * 0.13).clamp(11.0, 20.0);
    let show_value = rect.height >= 34.0;
    let ticker = painter.fit_centered_cached(
        TextSlot::Ticker(tile_index),
        &tile.ticker,
        ticker_size,
        8.5,
        true,
        inner_width,
    );
    let value = show_value.then(|| {
        painter.fit_centered_cached(
            TextSlot::Value(tile_index),
            &paint.value_text,
            value_size,
            8.5,
            false,
            inner_width,
        )
    });
    let show_logo = rect.width >= 78.0 && rect.height >= 74.0;
    let logo_size = (smallest * 0.3).clamp(14.0, 64.0).min(rect.height * 0.42);
    let ticker_height = ticker.height();
    let value_height = value.as_ref().map_or(0.0, CenteredText::height);
    let row_gap = (smallest * 0.05).clamp(2.0, 6.0);
    let logo_block = if show_logo { logo_size + row_gap } else { 0.0 };
    let value_block = if show_value {
        row_gap * 0.35 + value_height
    } else {
        0.0
    };
    let total = logo_block + ticker_height + value_block;
    let mut y = rect.y + ((rect.height - total) / 2.0).max(1.0);
    let center_x = rect.x + rect.width / 2.0;

    if show_logo {
        logo::draw(
            window,
            painter,
            cr,
            &tile.ticker,
            center_x,
            y,
            logo_size,
            direct_logos,
        );
        y += logo_size + row_gap;
    }
    ticker.draw(cr, center_x, y, inner_width, paint.foreground, 1.0);
    y += ticker_height;
    if let Some(value) = value {
        y += row_gap * 0.35;
        value.draw(cr, center_x, y, inner_width, paint.foreground, 0.92);
    }
}

/// Sector headers are painted in screen space too. The strip keeps the usual
/// 20px height at any zoom; the reserved band below it blends into the map
/// background instead of becoming a huge solid block.
pub(crate) fn draw_header(painter: &Painter, cr: &cairo::Context, rect: TreemapRect, label: &str) {
    let bar = rect.height.min(20.0);
    let color = theme::rgb(Token::Panel2);
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.rectangle(rect.x, rect.y, rect.width.max(0.5), bar.max(0.5));
    cr.fill().ok();
    if rect.width < 24.0 {
        return;
    }
    let muted = theme::rgb(Token::Muted);
    let label_width = (rect.width - 22.0).max(4.0);
    let label_size = painter.fit(label, 10.5, 8.0, true, label_width);
    painter.text(
        cr,
        rect.x + 7.0,
        rect.y + 3.0,
        label_width,
        label,
        label_size,
        true,
        muted,
        1.0,
        Align::Left,
    );
    if rect.width > 70.0 {
        painter.text(
            cr,
            rect.x,
            rect.y + 3.0,
            rect.width - 7.0,
            "›",
            12.0,
            true,
            muted,
            0.85,
            Align::Right,
        );
    }
}

pub(crate) fn draw_legend(
    window: &HeatmapWindow,
    area: &gtk4::DrawingArea,
    cr: &cairo::Context,
    width: f64,
    height: f64,
) {
    if width <= 0.0 || height <= 0.0 {
        return;
    }
    let scale = window.state.borrow().scale;
    let background = theme::rgb(Token::Bg);
    cr.set_source_rgb(background.0, background.1, background.2);
    cr.paint().ok();

    let painter = Painter::new(area);
    let muted = theme::rgb(Token::Muted);
    let colors = palette();
    let centers = scale.centers();
    let labels = [
        format!("−{}%", format_scale(centers[2])),
        format!("−{}%", format_scale(centers[1])),
        format!("−{}%", format_scale(centers[0])),
        "0%".to_string(),
        format!("{}%", format_scale(centers[0])),
        format!("{}%", format_scale(centers[1])),
        format!("{}%", format_scale(centers[2])),
    ];
    let margin = 4.0_f64;
    let gap = 2.0_f64;
    let bar_y = 2.0_f64;
    let bar_height = 7.0_f64;
    let available = (width - margin * 2.0 - gap * 6.0).max(7.0);
    let swatch = (available / 7.0).max(6.0);
    for (index, color) in colors.iter().enumerate() {
        let x = margin + index as f64 * (swatch + gap);
        cr.set_source_rgb(color.0, color.1, color.2);
        cr.rectangle(x, bar_y, swatch, bar_height);
        cr.fill().ok();
        painter.text(
            cr,
            x,
            bar_y + bar_height + 2.0,
            swatch,
            &labels[index],
            9.0,
            false,
            muted,
            1.0,
            Align::Center,
        );
    }
}

/// Legend labels keep one decimal at most and drop trailing zeros.
fn format_scale(value: f64) -> String {
    let rounded = (value * 10.0).round() / 10.0;
    if rounded.fract().abs() < 1e-9 {
        format!("{rounded:.0}")
    } else {
        format!("{rounded:.1}")
    }
}

type Rgb = (f64, f64, f64);

const fn rgb(hex: u32) -> Rgb {
    (
        ((hex >> 16) & 0xff) as f64 / 255.0,
        ((hex >> 8) & 0xff) as f64 / 255.0,
        (hex & 0xff) as f64 / 255.0,
    )
}

/// TradingView's seven heatmap colours for the default green/red scheme,
/// ordered strongest loss first, neutral fourth, strongest gain last.
const DARK_PALETTE: [Rgb; 7] = [
    rgb(0xF23645),
    rgb(0xB22833),
    rgb(0x801922),
    rgb(0x303030),
    rgb(0x1A3326),
    rgb(0x056636),
    rgb(0x089950),
];

const LIGHT_PALETTE: [Rgb; 7] = [
    rgb(0x991F29),
    rgb(0xF23645),
    rgb(0xF77C80),
    rgb(0xC9C9C9),
    rgb(0x42BD7F),
    rgb(0x089950),
    rgb(0x056636),
];

fn palette() -> &'static [Rgb; 7] {
    if theme::active().is_dark() {
        &DARK_PALETTE
    } else {
        &LIGHT_PALETTE
    }
}

pub(crate) fn tile_color(value: Option<f64>, scale: HeatmapScale) -> Rgb {
    let index = value.map_or(3, |value| scale.index(value));
    palette()[index]
}

fn text_color(background: (f64, f64, f64)) -> (f64, f64, f64) {
    if luminance(background) < 0.5 {
        (1.0, 1.0, 1.0)
    } else {
        (0.05, 0.06, 0.08)
    }
}

fn luminance(color: (f64, f64, f64)) -> f64 {
    0.2126 * color.0 + 0.7152 * color.1 + 0.0722 * color.2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn linear_fit_for_test(mut size: f64, min_size: f64, fits: &dyn Fn(f64) -> bool) -> f64 {
        while size > min_size {
            if fits(size) {
                break;
            }
            size -= 0.5;
        }
        size.max(min_size)
    }

    #[test]
    fn binary_fit_matches_the_linear_half_pixel_search() {
        for (size, min_size) in [(30.0, 8.5), (27.3, 8.5), (12.0, 11.0)] {
            for step in 0..20 {
                let threshold = min_size + f64::from(step) * 0.5;
                let fits = |candidate: f64| candidate <= threshold;
                let expected = linear_fit_for_test(size, min_size, &fits);
                let actual = fit_size(size, min_size, fits);
                assert!(
                    (actual - expected).abs() < 1e-9,
                    "size={size}, min={min_size}, threshold={threshold}: {actual} != {expected}"
                );
            }
            assert_eq!(fit_size(size, min_size, |_| false), min_size);
            assert_eq!(fit_size(size, min_size, |_| true), size);
        }
    }

    #[test]
    fn fit_fast_paths_limit_text_measurements() {
        let mut calls = 0;
        let actual = fit_size(30.0, 8.5, |size| {
            calls += 1;
            size < 40.0
        });
        assert_eq!(actual, 30.0);
        assert_eq!(calls, 1);

        let mut calls = 0;
        let actual = fit_size(30.0, 8.5, |size| {
            calls += 1;
            size < 5.0
        });
        assert_eq!(actual, 8.5);
        assert_eq!(calls, 2);
    }

    #[test]
    fn paint_cache_reuses_data_until_its_key_changes() {
        let data = alpa_domain::HeatmapData {
            tiles: vec![HeatmapTile {
                ticker: "AAPL".to_string(),
                change: Some(1.234),
                ..HeatmapTile::default()
            }],
            ..alpa_domain::HeatmapData::default()
        };
        let scale = HeatmapScale::fixed(3.0);
        let mut cache = PaintCache::default();
        assert_eq!(
            cache.get(&data, 1, HeatmapMetric::Day, scale)[0].value_text,
            "+1.23%"
        );
        assert_eq!(cache.rebuilds, 1);
        cache.get(&data, 1, HeatmapMetric::Day, scale);
        assert_eq!(cache.rebuilds, 1);
        cache.get(&data, 2, HeatmapMetric::Day, scale);
        assert_eq!(cache.rebuilds, 2);
        cache.get(&data, 2, HeatmapMetric::Week, scale);
        assert_eq!(cache.rebuilds, 3);
    }

    #[test]
    fn neutral_values_keep_the_heatmap_neutral() {
        let scale = HeatmapScale::fixed(3.0);
        assert_eq!(tile_color(None, scale), DARK_PALETTE[3]);
        assert_eq!(tile_color(Some(0.0), scale), DARK_PALETTE[3]);
        assert_eq!(tile_color(Some(0.05), scale), DARK_PALETTE[3]);
        assert_eq!(tile_color(Some(-0.5), scale), DARK_PALETTE[3]);
    }

    #[test]
    fn buckets_use_tradingsview_colors() {
        let scale = HeatmapScale::fixed(3.0);
        assert_eq!(tile_color(Some(1.0), scale), DARK_PALETTE[4]);
        assert_eq!(tile_color(Some(-1.0), scale), DARK_PALETTE[2]);
        assert_eq!(tile_color(Some(1.5), scale), DARK_PALETTE[5]);
        assert_eq!(tile_color(Some(-1.6), scale), DARK_PALETTE[1]);
        assert_eq!(tile_color(Some(2.5), scale), DARK_PALETTE[6]);
        assert_eq!(tile_color(Some(-2.6), scale), DARK_PALETTE[0]);
    }

    #[test]
    fn legend_labels_round_to_one_decimal() {
        assert_eq!(format_scale(1.5), "1.5");
        assert_eq!(format_scale(13.0), "13");
        assert_eq!(format_scale(0.916_666), "0.9");
        assert_eq!(format_scale(2.333_3), "2.3");
    }

    #[test]
    fn text_contrast_flips_on_light_tiles() {
        assert_eq!(text_color((0.05, 0.05, 0.05)), (1.0, 1.0, 1.0));
        assert_eq!(text_color((0.95, 0.95, 0.95)), (0.05, 0.06, 0.08));
    }
}
