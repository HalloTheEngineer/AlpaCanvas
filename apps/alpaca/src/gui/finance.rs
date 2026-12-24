//! Finance-specific presentation: signed values, asset identity, and ratings.
//!
//! Generic structure lives in `gui::components`; this module owns what a number
//! or rating means in market context, so colours stay semantic.

use alpa_research::Rating;
use gtk4::prelude::*;
use gtk4::{glib, pango, Box as GtkBox, Label, Orientation};
use std::cell::Cell;
use std::rc::Rc;

/// Direction conveyed by a signed value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ValueTone {
    Up,
    Down,
    Flat,
}

impl ValueTone {
    pub(crate) fn for_value(value: f64) -> Self {
        if value > 0.0 {
            Self::Up
        } else if value < 0.0 {
            Self::Down
        } else {
            Self::Flat
        }
    }

    fn hex(self) -> String {
        match self {
            Self::Up => crate::gui::theme::up_hex(),
            Self::Down => crate::gui::theme::down_hex(),
            Self::Flat => crate::gui::theme::muted_hex(),
        }
    }
}

/// Markup for a signed value using the theme's up/down/muted colours.
pub(crate) fn signed_markup(value: f64, text: &str) -> String {
    format!(
        "<span foreground=\"{}\">{}</span>",
        ValueTone::for_value(value).hex(),
        glib::markup_escape_text(text)
    )
}

/// Replace a label's contents with signed markup.
pub(crate) fn set_signed(label: &Label, value: f64, text: &str) {
    label.set_markup(&signed_markup(value, text));
}

/// Logo plus ticker/name block used by asset result rows.
pub(crate) struct AssetIdentity {
    pub root: GtkBox,
    /// Row holding the ticker, so callers can append a category badge.
    pub symbol_row: GtkBox,
}

pub(crate) fn asset_identity(
    logo_symbol: &str,
    ticker: &str,
    name: &str,
    logo_size: i32,
) -> AssetIdentity {
    let root = GtkBox::new(Orientation::Horizontal, 12);
    root.add_css_class("ui-asset-identity");
    root.set_valign(gtk4::Align::Center);
    root.append(&crate::gui::logos::cached_widget(logo_symbol, logo_size));

    let text = GtkBox::new(Orientation::Vertical, 3);
    text.set_hexpand(true);
    text.set_valign(gtk4::Align::Center);

    let symbol_row = GtkBox::new(Orientation::Horizontal, 8);
    let symbol = Label::new(Some(ticker));
    symbol.add_css_class("ui-asset-symbol");
    symbol.set_xalign(0.0);
    symbol.set_ellipsize(pango::EllipsizeMode::End);
    symbol_row.append(&symbol);

    let name = Label::new(Some(name));
    name.add_css_class("ui-asset-name");
    name.set_xalign(0.0);
    name.set_ellipsize(pango::EllipsizeMode::End);
    name.set_max_width_chars(64);

    text.append(&symbol_row);
    text.append(&name);
    root.append(&text);
    AssetIdentity { root, symbol_row }
}

/// Position of a rating in the theme's semantic rating palette.
pub(crate) fn rating_index(rating: Rating) -> usize {
    match rating {
        Rating::StrongBuy => 0,
        Rating::Buy => 1,
        Rating::Neutral | Rating::InsufficientData => 2,
        Rating::Sell => 3,
        Rating::StrongSell => 4,
    }
}

/// Refresh a rating label from the current value and theme.
pub(crate) fn refresh_rating(label: &Label, value: &Rc<Cell<Option<Rating>>>) {
    let Some(rating) = value.get() else {
        label.set_text("No rating selected");
        return;
    };
    let colors = crate::gui::theme::rating_colors();
    let color = colors[rating_index(rating)].hex();
    label.set_markup(&format!(
        "<span foreground=\"{color}\"><b>{}</b></span>",
        rating.label()
    ));
}

/// Rating label that follows theme changes.
pub(crate) fn rating_badge(rating: Rating, class: &str) -> Label {
    let label = crate::gui::components::label("", class);
    label.set_width_chars(12);
    let value = Rc::new(Cell::new(Some(rating)));
    refresh_rating(&label, &value);
    watch_rating(&label, &value);
    label
}

/// Keep a rating label in sync with theme changes.
pub(crate) fn watch_rating(label: &Label, value: &Rc<Cell<Option<Rating>>>) {
    let weak = label.downgrade();
    let value = value.clone();
    crate::gui::theme::on_theme_change(label, move || {
        if let Some(label) = weak.upgrade() {
            refresh_rating(&label, &value);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_tones_follow_sign() {
        assert_eq!(ValueTone::for_value(1.5), ValueTone::Up);
        assert_eq!(ValueTone::for_value(-0.1), ValueTone::Down);
        assert_eq!(ValueTone::for_value(0.0), ValueTone::Flat);
    }

    #[test]
    fn rating_index_matches_semantic_palette() {
        assert_eq!(rating_index(Rating::StrongBuy), 0);
        assert_eq!(rating_index(Rating::Buy), 1);
        assert_eq!(rating_index(Rating::Neutral), 2);
        assert_eq!(rating_index(Rating::Sell), 3);
        assert_eq!(rating_index(Rating::StrongSell), 4);
        assert_eq!(rating_index(Rating::InsufficientData), 2);
    }

    #[test]
    fn signed_markup_escapes_text() {
        let markup = signed_markup(-1.0, "-1.00% <x>");
        assert!(markup.contains("-1.00% &lt;x&gt;"));
        assert!(markup.contains("foreground="));
    }
}
