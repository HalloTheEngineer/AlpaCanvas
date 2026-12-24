use super::widgets::{percent_label, text_label};
use crate::gui::{theme, ui_scale};
use alpa_finnhub::Recommendation;
use alpa_theme::Token;
use gtk4::prelude::*;
use gtk4::{Align, Box as GtkBox, DrawingArea, Label, Orientation};

const RATING_LABELS: [&str; 5] = ["Strong buy", "Buy", "Hold", "Sell", "Strong sell"];

pub(super) fn rating_counts(row: &Recommendation) -> [i64; 5] {
    [row.strong_buy, row.buy, row.hold, row.sell, row.strong_sell]
}

pub(super) fn rating_fractions(row: &Recommendation) -> [f64; 5] {
    let counts = rating_counts(row);
    let total = counts.iter().map(|count| (*count).max(0)).sum::<i64>();
    if total <= 0 {
        return [0.0; 5];
    }
    counts.map(|count| count.max(0) as f64 / total as f64)
}

fn rating_legend_markup(index: usize, count: i64, label: &str) -> String {
    format!(
        "<span foreground=\"{}\">●</span> {} {label}",
        theme::rating_colors()[index].hex(),
        count
    )
}

pub(super) fn analyst_bar(row: &Recommendation) -> GtkBox {
    let container = GtkBox::new(Orientation::Vertical, 10);
    container.set_hexpand(true);
    let counts = rating_counts(row);
    let fractions = rating_fractions(row);
    let area = DrawingArea::new();
    area.add_css_class("overview-ratings-bar");
    ui_scale::content_size(&area, 280, 14);
    area.set_hexpand(true);
    area.set_tooltip_text(Some("Analyst recommendation counts"));
    area.set_draw_func(move |_, cr, width, height| {
        let (width, height) = ui_scale::begin(cr, width, height, theme::ui_factor());
        cr.save().ok();
        let (red, green, blue, alpha) = theme::rgba(Token::ChartGrid);
        cr.set_source_rgba(red, green, blue, alpha * 0.45);
        cr.rectangle(0.0, 0.0, width, height);
        cr.fill().ok();
        let mut x = 0.0;
        for (fraction, color) in fractions.into_iter().zip(theme::rating_colors()) {
            let segment = width * fraction;
            if segment > 0.0 {
                let (red, green, blue, alpha) = color.rgba();
                cr.set_source_rgba(red, green, blue, alpha);
                cr.rectangle(x, 0.0, segment, height);
                cr.fill().ok();
            }
            x += segment;
        }
        cr.restore().ok();
    });
    container.append(&area);

    let legend = gtk4::FlowBox::new();
    legend.add_css_class("overview-rating-legend-grid");
    legend.set_selection_mode(gtk4::SelectionMode::None);
    legend.set_column_spacing(12);
    legend.set_row_spacing(5);
    legend.set_homogeneous(false);
    legend.set_min_children_per_line(1);
    legend.set_max_children_per_line(5);
    for (index, label) in RATING_LABELS.into_iter().enumerate() {
        let count = counts[index];
        let item = Label::new(None);
        item.add_css_class("overview-rating-legend");
        item.set_markup(&rating_legend_markup(index, count, label));
        // Pango markup colors do not follow CSS provider changes on their own.
        let weak_item = item.downgrade();
        theme::on_theme_change(&item, move || {
            if let Some(item) = weak_item.upgrade() {
                item.set_markup(&rating_legend_markup(index, count, label));
            }
        });
        legend.append(&item);
    }
    container.append(&legend);
    container
}

pub(super) fn range_fraction(price: f64, low: f64, high: f64) -> Option<f64> {
    if !price.is_finite() || !low.is_finite() || !high.is_finite() || high <= low {
        return None;
    }
    Some(((price - low) / (high - low)).clamp(0.0, 1.0))
}

pub(super) fn range_bar(price: f64, low: f64, high: f64) -> Option<DrawingArea> {
    range_fraction(price, low, high)?;
    let area = DrawingArea::new();
    area.add_css_class("overview-range-bar");
    ui_scale::content_size(&area, 320, 34);
    area.set_hexpand(true);
    area.set_tooltip_text(Some("Current price within the 52-week low/high range"));
    area.set_draw_func(move |_, cr, width, height| {
        let (width, height) = ui_scale::begin(cr, width, height, theme::ui_factor());
        let fraction = range_fraction(price, low, high).unwrap_or(0.0);
        let left = 8.0;
        let right = (width - 8.0).max(left);
        let span = right - left;
        let middle = height / 2.0;
        let marker = left + span * fraction;
        cr.save().ok();
        let (red, green, blue, alpha) = theme::rgba(Token::ChartGrid);
        cr.set_source_rgba(red, green, blue, alpha);
        cr.rectangle(left, middle - 2.0, span, 4.0);
        cr.fill().ok();
        let (red, green, blue, alpha) = theme::rgba(Token::Accent);
        cr.set_source_rgba(red, green, blue, alpha * 0.55);
        cr.rectangle(left, middle - 2.0, (marker - left).max(0.0), 4.0);
        cr.fill().ok();
        let (red, green, blue, alpha) = theme::rgba(Token::AccentBright);
        cr.set_source_rgba(red, green, blue, alpha);
        cr.rectangle(marker - 1.0, 4.0, 2.0, (height - 8.0).max(1.0));
        cr.fill().ok();
        cr.arc(marker, middle, 4.0, 0.0, std::f64::consts::TAU);
        cr.fill().ok();
        cr.restore().ok();
    });
    Some(area)
}

pub(super) fn return_tiles(rows: &[(&str, Option<f64>)]) -> gtk4::FlowBox {
    let flow = gtk4::FlowBox::new();
    flow.add_css_class("ui-flow");
    flow.add_css_class("overview-return-grid");
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_column_spacing(8);
    flow.set_row_spacing(8);
    flow.set_homogeneous(true);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(rows.len().clamp(1, 4) as u32);
    flow.set_hexpand(true);
    for (name, value) in rows {
        let tile = GtkBox::new(Orientation::Vertical, 3);
        tile.add_css_class("overview-return-tile");
        tile.set_size_request(104, -1);
        tile.set_hexpand(true);
        tile.set_halign(Align::Fill);
        tile.append(&text_label(name, "ui-metric-label"));
        let value_label = percent_label(*value);
        value_label.add_css_class("overview-return-value");
        tile.append(&value_label);
        flow.append(&tile);
    }
    flow
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rating_fractions_cover_the_total_and_handle_empty_rows() {
        let row = Recommendation {
            strong_buy: 10,
            buy: 20,
            hold: 30,
            sell: 20,
            strong_sell: 20,
            ..Recommendation::default()
        };
        let fractions = rating_fractions(&row);
        assert_eq!(fractions, [0.1, 0.2, 0.3, 0.2, 0.2]);
        assert!((fractions.iter().sum::<f64>() - 1.0).abs() < f64::EPSILON);
        assert_eq!(rating_fractions(&Recommendation::default()), [0.0; 5]);
        let negative = Recommendation {
            strong_buy: -4,
            buy: 2,
            hold: -1,
            sell: 3,
            strong_sell: -2,
            ..Recommendation::default()
        };
        assert_eq!(rating_fractions(&negative), [0.0, 0.4, 0.0, 0.6, 0.0]);
    }

    #[test]
    fn range_fraction_clamps_and_rejects_invalid_ranges() {
        assert_eq!(range_fraction(15.0, 10.0, 20.0), Some(0.5));
        assert_eq!(range_fraction(5.0, 10.0, 20.0), Some(0.0));
        assert_eq!(range_fraction(25.0, 10.0, 20.0), Some(1.0));
        assert_eq!(range_fraction(10.0, 10.0, 10.0), None);
        assert_eq!(range_fraction(f64::NAN, 10.0, 20.0), None);
    }
}
