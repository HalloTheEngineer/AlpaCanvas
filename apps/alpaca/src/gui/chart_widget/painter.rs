//! Pango text painter shared by the chart layers.
//!
//! It keeps one Pango context for the chart area and draws labels in the
//! numeric font, with tabular figures so prices do not jitter.

use super::{set_color, Align};
use crate::gui::theme;
use gtk4::cairo;
use gtk4::prelude::*;
use gtk4::{pango, DrawingArea};

pub(crate) struct Painter {
    context: pango::Context,
}

impl Painter {
    pub(crate) fn new(area: &DrawingArea) -> Self {
        Self {
            context: area.create_pango_context(),
        }
    }

    pub(crate) fn layout(&self, text: &str, size: i32) -> pango::Layout {
        let layout = pango::Layout::new(&self.context);
        let mut font = pango::FontDescription::from_string(crate::gui::fonts::numeric_family());
        let size = f64::from(size) * theme::text_factor();
        font.set_absolute_size(size * f64::from(pango::SCALE));
        layout.set_font_description(Some(&font));
        let attrs = pango::AttrList::new();
        attrs.insert(pango::AttrFontFeatures::new("tnum"));
        layout.set_attributes(Some(&attrs));
        layout.set_text(text);
        layout
    }

    pub(crate) fn measure(&self, text: &str, size: i32) -> (i32, i32) {
        self.layout(text, size).pixel_size()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn text(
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

    /// A short label centred on the glyph itself rather than on its line box.
    ///
    /// Pango's height includes ascent and descent, so centring a capital on
    /// that box sits it high in a circular badge. The ink extents are what the
    /// eye centres on.
    pub(crate) fn text_ink_centered(
        &self,
        cr: &cairo::Context,
        x: f64,
        y: f64,
        text: &str,
        color: (f64, f64, f64),
        size: i32,
    ) {
        let layout = self.layout(text, size);
        let (ink, _) = layout.pixel_extents();
        cr.move_to(
            x - (f64::from(ink.x()) + f64::from(ink.width()) / 2.0),
            y - (f64::from(ink.y()) + f64::from(ink.height()) / 2.0),
        );
        set_color(cr, color);
        pangocairo::functions::show_layout(cr, &layout);
    }
}
