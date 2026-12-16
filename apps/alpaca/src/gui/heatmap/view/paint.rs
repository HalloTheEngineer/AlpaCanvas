//! Tile, header, and legend painting for the treemap.

use super::layout::SectorHeader;
use super::logo;
use crate::gui::heatmap::HeatmapWindow;
use crate::gui::theme;
use alpa_domain::{color_intensity, HeatmapMetric, HeatmapTile, TreemapRect};
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::pango;
use gtk4::prelude::*;
use std::rc::Rc;

#[derive(Clone, Copy)]
pub(crate) enum Align {
    Left,
    Center,
    Right,
}

pub(crate) struct Painter {
    context: pango::Context,
}

impl Painter {
    pub(crate) fn new(area: &gtk4::DrawingArea) -> Self {
        Self {
            context: area.create_pango_context(),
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
        font.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        layout.set_text(text);
        layout
    }

    /// Largest size (down to `min_size`) at which the text fits.
    pub(crate) fn fit(
        &self,
        text: &str,
        mut size: f64,
        min_size: f64,
        bold: bool,
        max_width: f64,
    ) -> f64 {
        while size > min_size {
            let (width, _) = self.measure(text, size, bold, max_width);
            if width < max_width - 0.5 {
                break;
            }
            size -= 0.5;
        }
        size.max(min_size)
    }

    pub(crate) fn measure(&self, text: &str, size: f64, bold: bool, max_width: f64) -> (f64, f64) {
        let layout = self.layout(text, size, bold);
        layout.set_width((max_width.max(1.0) * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        let (width, height) = layout.pixel_size();
        (f64::from(width), f64::from(height))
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

    /// Draw centered, ellipsized text and return its height.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn centered(
        &self,
        cr: &cairo::Context,
        center_x: f64,
        y: f64,
        max_width: f64,
        text: &str,
        size: f64,
        bold: bool,
        color: (f64, f64, f64),
        alpha: f64,
    ) -> f64 {
        if max_width <= 2.0 {
            return 0.0;
        }
        let layout = self.layout(text, size, bold);
        layout.set_width((max_width * f64::from(pango::SCALE)) as i32);
        layout.set_ellipsize(pango::EllipsizeMode::End);
        layout.set_alignment(pango::Alignment::Center);
        let (_, height) = layout.pixel_size();
        cr.move_to(center_x - max_width / 2.0, y);
        cr.set_source_rgba(color.0, color.1, color.2, alpha);
        pangocairo::functions::show_layout(cr, &layout);
        f64::from(height)
    }
}

pub(crate) fn message(
    area: &gtk4::DrawingArea,
    cr: &cairo::Context,
    width: i32,
    height: i32,
    text: &str,
    color: (f64, f64, f64),
) {
    let painter = Painter::new(area);
    let layout = painter.layout(text, 13.0, false);
    layout.set_width((width - 80).max(80) * pango::SCALE);
    layout.set_wrap(pango::WrapMode::WordChar);
    layout.set_alignment(pango::Alignment::Center);
    let (text_width, text_height) = layout.pixel_size();
    cr.move_to(
        (f64::from(width) - f64::from(text_width)) / 2.0,
        (f64::from(height) - f64::from(text_height)) / 2.0,
    );
    cr.set_source_rgb(color.0, color.1, color.2);
    pangocairo::functions::show_layout(cr, &layout);
}

pub(crate) fn draw_tile(
    window: &Rc<HeatmapWindow>,
    painter: &Painter,
    cr: &cairo::Context,
    rect: TreemapRect,
    tile: &HeatmapTile,
    metric: HeatmapMetric,
    limit: f64,
) {
    let color = tile_color(metric.value(tile), limit);
    let gap = if rect.width > 3.0 && rect.height > 3.0 {
        0.75
    } else {
        0.0
    };
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.rectangle(
        rect.x + gap,
        rect.y + gap,
        (rect.width - gap * 2.0).max(0.5),
        (rect.height - gap * 2.0).max(0.5),
    );
    cr.fill().ok();

    if rect.width < 30.0 || rect.height < 14.0 {
        return;
    }
    let foreground = text_color(color);
    let inner_width = (rect.width - 8.0).max(4.0);
    let smallest = rect.width.min(rect.height).max(1.0);
    let ticker_size = (smallest * 0.17).clamp(12.0, 23.0);
    let value_size = (smallest * 0.13).clamp(11.0, 17.0);
    let value_text = metric
        .value(tile)
        .map_or_else(|| "—".to_string(), |value| format!("{value:+.2}%"));
    let ticker_size = painter.fit(&tile.ticker, ticker_size, 8.5, true, inner_width);
    let value_size = painter.fit(&value_text, value_size, 8.5, false, inner_width);
    let show_value = rect.height >= 34.0;
    let show_logo = rect.width >= 78.0 && rect.height >= 74.0;
    let logo_size = (smallest * 0.3).clamp(14.0, 52.0).min(rect.height * 0.42);
    let (_, ticker_height) = painter.measure(&tile.ticker, ticker_size, true, inner_width);
    let (_, value_height) = if show_value {
        painter.measure(&value_text, value_size, false, inner_width)
    } else {
        (0.0, 0.0)
    };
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
        logo::draw(window, painter, cr, &tile.ticker, center_x, y, logo_size);
        y += logo_size + row_gap;
    }
    painter.centered(
        cr,
        center_x,
        y,
        inner_width,
        &tile.ticker,
        ticker_size,
        true,
        foreground,
        1.0,
    );
    y += ticker_height;
    if show_value {
        y += row_gap * 0.35;
        painter.centered(
            cr,
            center_x,
            y,
            inner_width,
            &value_text,
            value_size,
            false,
            foreground,
            0.92,
        );
    }
}

pub(crate) fn draw_header(painter: &Painter, cr: &cairo::Context, header: &SectorHeader) {
    let rect = header.rect;
    let color = theme::rgb(Token::Panel2);
    cr.set_source_rgb(color.0, color.1, color.2);
    cr.rectangle(rect.x, rect.y, rect.width.max(0.5), rect.height.max(0.5));
    cr.fill().ok();
    if rect.width < 24.0 {
        return;
    }
    let muted = theme::rgb(Token::Muted);
    let label_width = (rect.width - 22.0).max(4.0);
    let label_size = painter.fit(&header.label, 10.5, 8.0, true, label_width);
    painter.text(
        cr,
        rect.x + 7.0,
        rect.y + 3.0,
        label_width,
        &header.label,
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
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let limit = window.state.borrow().color_limit;
    let background = theme::rgb(Token::Bg);
    cr.set_source_rgb(background.0, background.1, background.2);
    cr.paint().ok();

    let palette = palette();
    let base = palette.neutral;
    let down = palette.down_strong;
    let up = palette.up_strong;
    let bar_x = 46.0_f64;
    let bar_width = (f64::from(width) - 92.0).max(30.0);
    let bar_y = 2.0;
    let bar_height = 7.0;
    let gradient = cairo::LinearGradient::new(bar_x, 0.0, bar_x + bar_width, 0.0);
    gradient.add_color_stop_rgb(0.0, down.0, down.1, down.2);
    gradient.add_color_stop_rgb(0.5, base.0, base.1, base.2);
    gradient.add_color_stop_rgb(1.0, up.0, up.1, up.2);
    cr.set_source(&gradient).ok();
    cr.rectangle(bar_x, bar_y, bar_width, bar_height);
    cr.fill().ok();

    let painter = Painter::new(area);
    let muted = theme::rgb(Token::Muted);
    painter.text(
        cr,
        0.0,
        bar_y + bar_height + 1.0,
        44.0,
        &format!("−{limit:.0}%"),
        9.0,
        false,
        muted,
        1.0,
        Align::Left,
    );
    painter.text(
        cr,
        bar_x + bar_width / 2.0 - 12.0,
        bar_y + bar_height + 1.0,
        24.0,
        "0",
        9.0,
        false,
        muted,
        1.0,
        Align::Center,
    );
    painter.text(
        cr,
        f64::from(width) - 46.0,
        bar_y + bar_height + 1.0,
        46.0,
        &format!("+{limit:.0}%"),
        9.0,
        false,
        muted,
        1.0,
        Align::Right,
    );
}

#[derive(Clone, Copy)]
struct Palette {
    neutral: (f64, f64, f64),
    up_weak: (f64, f64, f64),
    up_mid: (f64, f64, f64),
    up_strong: (f64, f64, f64),
    down_weak: (f64, f64, f64),
    down_mid: (f64, f64, f64),
    down_strong: (f64, f64, f64),
}

const fn rgb(hex: u32) -> (f64, f64, f64) {
    (
        ((hex >> 16) & 0xff) as f64 / 255.0,
        ((hex >> 8) & 0xff) as f64 / 255.0,
        (hex & 0xff) as f64 / 255.0,
    )
}

/// TradingView's stock heatmap palette. Near-flat tiles are neutral, moderate
/// moves use a dark tint, and only large moves reach the saturated endpoint.
const DARK_PALETTE: Palette = Palette {
    neutral: rgb(0x1b1b1b),
    up_weak: rgb(0x12301f),
    up_mid: rgb(0x1a6b3c),
    up_strong: rgb(0x22944f),
    down_weak: rgb(0x3a191d),
    down_mid: rgb(0x992a34),
    down_strong: rgb(0xc03a44),
};

const LIGHT_PALETTE: Palette = Palette {
    neutral: rgb(0xe8ebe9),
    up_weak: rgb(0xcfe8d9),
    up_mid: rgb(0x5dbb7e),
    up_strong: rgb(0x1e8e4e),
    down_weak: rgb(0xf2d6d8),
    down_mid: rgb(0xd9737a),
    down_strong: rgb(0xc62828),
};

fn palette() -> Palette {
    if theme::active().is_dark() {
        DARK_PALETTE
    } else {
        LIGHT_PALETTE
    }
}

pub(crate) fn tile_color(value: Option<f64>, limit: f64) -> (f64, f64, f64) {
    let palette = palette();
    let Some(intensity) = color_intensity(value, limit) else {
        return palette.neutral;
    };
    let magnitude = ((intensity.abs() - 0.03) / 0.97).clamp(0.0, 1.0);
    let (weak, mid, strong) = if intensity >= 0.0 {
        (palette.up_weak, palette.up_mid, palette.up_strong)
    } else {
        (palette.down_weak, palette.down_mid, palette.down_strong)
    };
    if magnitude < 0.35 {
        blend(palette.neutral, weak, magnitude / 0.35)
    } else if magnitude < 0.7 {
        blend(weak, mid, (magnitude - 0.35) / 0.35)
    } else {
        blend(mid, strong, (magnitude - 0.7) / 0.3)
    }
}

fn text_color(background: (f64, f64, f64)) -> (f64, f64, f64) {
    if luminance(background) < 0.5 {
        (1.0, 1.0, 1.0)
    } else {
        (0.05, 0.06, 0.08)
    }
}

fn blend(base: (f64, f64, f64), target: (f64, f64, f64), amount: f64) -> (f64, f64, f64) {
    (
        base.0 + (target.0 - base.0) * amount,
        base.1 + (target.1 - base.1) * amount,
        base.2 + (target.2 - base.2) * amount,
    )
}

fn luminance(color: (f64, f64, f64)) -> f64 {
    0.2126 * color.0 + 0.7152 * color.1 + 0.0722 * color.2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neutral_values_keep_the_heatmap_neutral() {
        assert_eq!(tile_color(None, 3.0), DARK_PALETTE.neutral);
        assert_eq!(tile_color(Some(0.0), 3.0), DARK_PALETTE.neutral);
        assert_eq!(tile_color(Some(0.05), 3.0), DARK_PALETTE.neutral);
    }

    #[test]
    fn stronger_moves_reach_the_saturated_green() {
        let weak = tile_color(Some(0.6), 3.0);
        let strong = tile_color(Some(3.0), 3.0);
        assert_ne!(weak, strong);
        assert!((strong.0 - DARK_PALETTE.up_strong.0).abs() < 1e-9);
        assert!((strong.1 - DARK_PALETTE.up_strong.1).abs() < 1e-9);
        assert!((strong.2 - DARK_PALETTE.up_strong.2).abs() < 1e-9);
    }

    #[test]
    fn down_moves_reach_the_saturated_red() {
        let strong = tile_color(Some(-3.0), 3.0);
        assert!((strong.0 - DARK_PALETTE.down_strong.0).abs() < 1e-9);
        assert!((strong.1 - DARK_PALETTE.down_strong.1).abs() < 1e-9);
        assert!((strong.2 - DARK_PALETTE.down_strong.2).abs() < 1e-9);
        assert_ne!(tile_color(Some(-0.3), 3.0), strong);
    }

    #[test]
    fn text_contrast_flips_on_light_tiles() {
        assert_eq!(text_color((0.05, 0.05, 0.05)), (1.0, 1.0, 1.0));
        assert_eq!(text_color((0.95, 0.95, 0.95)), (0.05, 0.06, 0.08));
    }
}
