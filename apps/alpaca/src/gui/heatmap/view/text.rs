//! Screen-space text layouts cached by tile slot.

use gtk4::{cairo, pango};
use std::{borrow::Cow, collections::HashMap};

#[derive(Clone)]
pub(crate) struct CenteredText {
    layout: pango::Layout,
    height: f64,
}

impl CenteredText {
    pub(crate) fn new(layout: pango::Layout, height: f64) -> Self {
        Self { layout, height }
    }

    pub(crate) fn height(&self) -> f64 {
        self.height
    }

    pub(crate) fn draw(
        &self,
        cr: &cairo::Context,
        center_x: f64,
        y: f64,
        max_width: f64,
        color: (f64, f64, f64),
        alpha: f64,
    ) {
        cr.move_to(center_x - max_width / 2.0, y);
        cr.set_source_rgba(color.0, color.1, color.2, alpha);
        pangocairo::functions::show_layout(cr, &self.layout);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TextSlot {
    Ticker(usize),
    Value(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct FitKey<'a> {
    text: Cow<'a, str>,
    size: u64,
    min_size: u64,
    max_width: u64,
    bold: bool,
    family: &'static str,
    text_scale: u64,
    ui_scale: u64,
}

impl<'a> FitKey<'a> {
    pub(crate) fn new(text: &'a str, size: f64, min_size: f64, bold: bool, max_width: f64) -> Self {
        Self {
            text: Cow::Borrowed(text),
            size: size.to_bits(),
            min_size: min_size.to_bits(),
            max_width: max_width.to_bits(),
            bold,
            family: crate::gui::fonts::numeric_family(),
            text_scale: crate::gui::theme::text_factor().to_bits(),
            ui_scale: crate::gui::theme::ui_factor().to_bits(),
        }
    }

    fn matches(&self, other: &FitKey<'_>) -> bool {
        self.text.as_ref() == other.text.as_ref()
            && self.size == other.size
            && self.min_size == other.min_size
            && self.max_width == other.max_width
            && self.bold == other.bold
            && self.family == other.family
            && self.text_scale == other.text_scale
            && self.ui_scale == other.ui_scale
    }

    fn into_owned(self) -> FitKey<'static> {
        FitKey {
            text: Cow::Owned(self.text.into_owned()),
            size: self.size,
            min_size: self.min_size,
            max_width: self.max_width,
            bold: self.bold,
            family: self.family,
            text_scale: self.text_scale,
            ui_scale: self.ui_scale,
        }
    }
}

/// One latest layout per tile slot keeps memory proportional to the map, not
/// to the number of zoom frames. A changed key replaces the previous layout.
pub(crate) struct SlotCache<V> {
    entries: HashMap<TextSlot, (FitKey<'static>, V)>,
}

impl<V> Default for SlotCache<V> {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
        }
    }
}

impl<V: Clone> SlotCache<V> {
    pub(crate) fn get(&self, slot: TextSlot, key: &FitKey<'_>) -> Option<V> {
        self.entries
            .get(&slot)
            .and_then(|(cached, value)| cached.matches(key).then(|| value.clone()))
    }
}

impl<V> SlotCache<V> {
    pub(crate) fn insert(&mut self, slot: TextSlot, key: FitKey<'_>, value: V) {
        self.entries.insert(slot, (key.into_owned(), value));
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }
}

pub(crate) type TextCache = SlotCache<CenteredText>;

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> FitKey<'_> {
        FitKey::new(text, 12.0, 8.5, false, 100.0)
    }

    #[test]
    fn cache_reuses_only_the_same_slot_and_key() {
        let mut cache = SlotCache::default();
        cache.insert(TextSlot::Ticker(1), key("AAPL"), "layout");
        assert_eq!(cache.get(TextSlot::Ticker(1), &key("AAPL")), Some("layout"));
        assert_eq!(cache.get(TextSlot::Value(1), &key("AAPL")), None);
        assert_eq!(cache.get(TextSlot::Ticker(1), &key("MSFT")), None);

        cache.insert(TextSlot::Ticker(1), key("MSFT"), "new layout");
        assert_eq!(cache.len(), 1);
        assert_eq!(cache.get(TextSlot::Ticker(1), &key("AAPL")), None);
        assert_eq!(
            cache.get(TextSlot::Ticker(1), &key("MSFT")),
            Some("new layout")
        );
    }

    #[test]
    fn fit_key_covers_every_layout_input() {
        let base = key("AAPL");
        let mut changed = base.clone();
        changed.size ^= 1;
        assert!(!base.matches(&changed));

        let mut changed = base.clone();
        changed.max_width ^= 1;
        assert!(!base.matches(&changed));

        let mut changed = base.clone();
        changed.text_scale ^= 1;
        assert!(!base.matches(&changed));

        let mut changed = base.clone();
        changed.ui_scale ^= 1;
        assert!(!base.matches(&changed));
    }

    #[test]
    fn memory_is_bounded_by_tile_slots() {
        let mut cache = SlotCache::default();
        for index in 0..512 {
            cache.insert(TextSlot::Ticker(index), key("AAPL"), index);
            cache.insert(TextSlot::Value(index), key("+1.00%"), index);
        }
        assert_eq!(cache.len(), 1024);
        cache.insert(TextSlot::Ticker(0), key("MSFT"), 1);
        assert_eq!(cache.len(), 1024);
    }
}
