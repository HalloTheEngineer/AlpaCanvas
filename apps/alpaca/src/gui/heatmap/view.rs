//! Cairo treemap rendering, labels, legend, and hit testing.

use super::*;
use alpa_domain::{color_intensity, squarify, HeatmapData, HeatmapMetric, TreemapRect};
use alpa_theme::Token;
use gtk4::cairo;
use gtk4::pango;
use gtk4::prelude::*;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
struct LayoutKey {
    revision: u64,
    metric: HeatmapMetric,
    size: HeatmapSize,
    group: bool,
    scan: bool,
    width: i32,
    height: i32,
}

pub(crate) struct PlacedTile {
    pub rect: TreemapRect,
    pub tile: usize,
}

pub(crate) struct SectorHeader {
    pub rect: TreemapRect,
    pub label: String,
}

#[derive(Default)]
pub(crate) struct LayoutCache {
    key: Option<LayoutKey>,
    pub placed: Vec<PlacedTile>,
    pub headers: Vec<SectorHeader>,
}

pub(crate) fn redraw(window: &HeatmapWindow) {
    window.drawing.queue_draw();
    window.legend.queue_draw();
}

pub(crate) fn hit_test(window: &HeatmapWindow, x: f64, y: f64) -> Option<usize> {
    window
        .layout
        .borrow()
        .placed
        .iter()
        .find(|placed| placed.rect.contains(x, y))
        .map(|placed| placed.tile)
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

pub(crate) fn draw(
    window: &HeatmapWindow,
    area: &gtk4::DrawingArea,
    cr: &cairo::Context,
    width: i32,
    height: i32,
) {
    if width <= 0 || height <= 0 {
        return;
    }
    let background = theme::rgb(Token::Bg);
    cr.set_source_rgb(background.0, background.1, background.2);
    cr.paint().ok();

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
        message(area, cr, width, height, &text, theme::rgb(Token::Muted));
        return;
    };
    if data.tiles.is_empty() {
        let text = if matches!(state.source, HeatmapSource::Portfolio) {
            "No open positions"
        } else {
            "No constituents returned"
        };
        message(area, cr, width, height, text, theme::rgb(Token::Muted));
        return;
    }

    let scan = state.source.is_scan();
    let key = LayoutKey {
        revision: state.revision,
        metric: state.metric,
        size: state.size_mode,
        group: state.group_sector,
        scan,
        width,
        height,
    };
    {
        let mut cache = window.layout.borrow_mut();
        if cache.key != Some(key) {
            cache.rebuild(data, key);
        }
    }
    let cache = window.layout.borrow();
    let painter = Painter::new(area);

    for placed in &cache.placed {
        let Some(tile) = data.tiles.get(placed.tile) else {
            continue;
        };
        let color = tile_color(state.metric.value(tile), state.color_limit);
        let rect = placed.rect;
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

        if rect.width >= 30.0 && rect.height >= 14.0 {
            let text = if luminance(color) > 0.55 {
                theme::rgb(Token::Bg)
            } else {
                theme::rgb(Token::Text)
            };
            let inner_width = (rect.width - 6.0).max(4.0);
            painter.text(
                cr,
                rect.x + 3.0,
                rect.y + 1.5,
                inner_width,
                &tile.ticker,
                10.5,
                true,
                text,
                1.0,
                Align::Left,
            );
            if rect.height >= 30.0 {
                let value = state
                    .metric
                    .value(tile)
                    .map_or_else(|| "—".to_string(), |value| format!("{value:+.2}%"));
                painter.text(
                    cr,
                    rect.x + 3.0,
                    rect.y + 15.5,
                    inner_width,
                    &value,
                    9.0,
                    false,
                    text,
                    0.9,
                    Align::Left,
                );
            }
            if rect.height >= 44.0 && rect.width >= 96.0 && !tile.name.is_empty() {
                painter.text(
                    cr,
                    rect.x + 3.0,
                    rect.y + 28.5,
                    inner_width,
                    &tile.name,
                    8.5,
                    false,
                    text,
                    0.72,
                    Align::Left,
                );
            }
        }
    }

    for header in &cache.headers {
        let rect = header.rect;
        let color = theme::rgb(Token::Panel);
        cr.set_source_rgb(color.0, color.1, color.2);
        cr.rectangle(rect.x, rect.y, rect.width.max(0.5), rect.height.max(0.5));
        cr.fill().ok();
        if rect.width >= 24.0 {
            painter.text(
                cr,
                rect.x + 3.0,
                rect.y + 0.5,
                (rect.width - 6.0).max(4.0),
                &header.label,
                8.5,
                true,
                theme::rgb(Token::Muted),
                1.0,
                Align::Left,
            );
        }
    }

    if let Some(hover) = state.hover {
        if let Some(placed) = cache.placed.iter().find(|placed| placed.tile == hover) {
            let rect = placed.rect;
            cr.set_source_rgb(
                theme::rgb(Token::Text).0,
                theme::rgb(Token::Text).1,
                theme::rgb(Token::Text).2,
            );
            cr.set_line_width(1.5);
            cr.rectangle(
                rect.x + 0.75,
                rect.y + 0.75,
                (rect.width - 1.5).max(0.5),
                (rect.height - 1.5).max(0.5),
            );
            cr.stroke().ok();
        }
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

    let base = theme::rgb(Token::PanelPressed);
    let down = theme::rgb(Token::Down);
    let up = theme::rgb(Token::Up);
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
        8.5,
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
        8.5,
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
        8.5,
        false,
        muted,
        1.0,
        Align::Right,
    );
}

impl LayoutCache {
    fn rebuild(&mut self, data: &HeatmapData, key: LayoutKey) {
        self.placed.clear();
        self.headers.clear();
        self.key = Some(key);
        let weights = data.weights(key.size == HeatmapSize::Equal);
        let width = f64::from(key.width);
        let height = f64::from(key.height);
        if key.group && key.scan {
            self.rebuild_grouped(data, &weights, width, height);
        } else {
            for (tile, rect) in squarify(&weights, width, height).into_iter().enumerate() {
                if let Some(rect) = rect {
                    self.placed.push(PlacedTile { rect, tile });
                }
            }
        }
    }

    fn rebuild_grouped(&mut self, data: &HeatmapData, weights: &[f64], width: f64, height: f64) {
        let mut grouped: HashMap<&str, Vec<usize>> = HashMap::new();
        for (index, tile) in data.tiles.iter().enumerate() {
            let label = if tile.sector.is_empty() {
                "Other"
            } else {
                short_sector(tile.sector.as_str())
            };
            grouped.entry(label).or_default().push(index);
        }
        let mut groups = grouped
            .into_iter()
            .map(|(label, members)| {
                let total = members
                    .iter()
                    .map(|index| weights.get(*index).copied().unwrap_or(0.0))
                    .sum::<f64>();
                (label, members, total)
            })
            .collect::<Vec<_>>();
        groups.sort_by(|left, right| {
            right
                .2
                .partial_cmp(&left.2)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| left.0.cmp(right.0))
        });
        if groups.is_empty() {
            return;
        }
        let group_weights = groups
            .iter()
            .map(|(_, _, total)| *total)
            .collect::<Vec<_>>();
        let show_headers = groups.len() > 1;
        for (group_index, rect) in squarify(&group_weights, width, height)
            .into_iter()
            .enumerate()
        {
            let Some(rect) = rect else {
                continue;
            };
            let (inner, header) = if show_headers && rect.width > 42.0 && rect.height > 32.0 {
                let header_height = 14.0_f64.min(rect.height * 0.22);
                (
                    TreemapRect {
                        x: rect.x,
                        y: rect.y + header_height,
                        width: rect.width,
                        height: (rect.height - header_height).max(0.0),
                    },
                    Some(SectorHeader {
                        rect: TreemapRect {
                            x: rect.x,
                            y: rect.y,
                            width: rect.width,
                            height: header_height,
                        },
                        label: groups[group_index].0.to_string(),
                    }),
                )
            } else {
                (rect, None)
            };
            if let Some(header) = header {
                self.headers.push(header);
            }
            let members = &groups[group_index].1;
            let member_weights = members
                .iter()
                .map(|index| weights.get(*index).copied().unwrap_or(0.0))
                .collect::<Vec<_>>();
            for (slot, placed) in squarify(&member_weights, inner.width, inner.height)
                .into_iter()
                .enumerate()
            {
                let Some(placed) = placed else {
                    continue;
                };
                self.placed.push(PlacedTile {
                    rect: TreemapRect {
                        x: inner.x + placed.x,
                        y: inner.y + placed.y,
                        width: placed.width,
                        height: placed.height,
                    },
                    tile: members[slot],
                });
            }
        }
    }
}

fn short_sector(sector: &str) -> &str {
    match sector {
        "Electronic Technology" => "Technology",
        "Technology Services" => "Tech Services",
        "Producer Manufacturing" => "Industrials",
        "Industrial Services" => "Industrials",
        "Consumer Durables" => "Consumer",
        "Consumer Non-Durables" => "Consumer",
        "Consumer Services" => "Consumer",
        "Health Technology" => "Healthcare",
        "Health Services" => "Healthcare",
        "Energy Minerals" => "Energy",
        "Non-Energy Minerals" => "Materials",
        "Process Industries" => "Materials",
        "Distribution Services" => "Distribution",
        "Commercial Services" => "Services",
        "Retail Trade" => "Retail",
        "Transportation" => "Transport",
        "Miscellaneous" => "Other",
        other => other,
    }
}

fn tile_color(value: Option<f64>, limit: f64) -> (f64, f64, f64) {
    let base = theme::rgb(Token::PanelPressed);
    let Some(intensity) = color_intensity(value, limit) else {
        return base;
    };
    let target = if intensity >= 0.0 {
        theme::rgb(Token::Up)
    } else {
        theme::rgb(Token::Down)
    };
    let strength = intensity.abs().powf(0.8);
    (
        base.0 + (target.0 - base.0) * strength,
        base.1 + (target.1 - base.1) * strength,
        base.2 + (target.2 - base.2) * strength,
    )
}

fn luminance(color: (f64, f64, f64)) -> f64 {
    0.2126 * color.0 + 0.7152 * color.1 + 0.0722 * color.2
}

fn message(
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

#[derive(Clone, Copy)]
enum Align {
    Left,
    Center,
    Right,
}

struct Painter {
    context: pango::Context,
}

impl Painter {
    fn new(area: &gtk4::DrawingArea) -> Self {
        Self {
            context: area.create_pango_context(),
        }
    }

    fn layout(&self, text: &str, size: f64, bold: bool) -> pango::Layout {
        let layout = pango::Layout::new(&self.context);
        let mut font = pango::FontDescription::new();
        font.set_family(fonts::numeric_family());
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

    #[allow(clippy::too_many_arguments)]
    fn text(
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
}
