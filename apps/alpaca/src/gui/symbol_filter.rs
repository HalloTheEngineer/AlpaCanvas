//! The symbol filter shared by the Screener and the U.S. earnings calendar.
//!
//! Two tables ask the same question of different rows: which symbols does this
//! text name? Keeping the matching here means the rules cannot drift — share
//! classes spelled `BRK.B`, `BRK B`, and `BRK-B` match each other, a symbol
//! matches on its prefix, and a company name matches anywhere.

use gtk4::prelude::*;
use gtk4::{Entry, Orientation};
use std::rc::Rc;

/// A typed query, parsed once and matched against many rows.
#[derive(Clone, Debug, Default)]
pub(crate) struct SymbolQuery {
    terms: Vec<String>,
}

impl SymbolQuery {
    pub(crate) fn parse(raw: &str) -> Self {
        Self {
            terms: raw
                .split([',', ' ', '\t'])
                .map(str::trim)
                .filter(|term| !term.is_empty())
                .map(str::to_ascii_lowercase)
                .collect(),
        }
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Whether one row answers every term: its ticker or its company name.
    pub(crate) fn matches(&self, symbol: &str, name: &str) -> bool {
        if self.terms.is_empty() {
            return true;
        }
        let ticker = share_class_key(symbol);
        let company = name.to_ascii_lowercase();
        self.terms.iter().all(|term| {
            let key = share_class_key(term);
            (!key.is_empty() && ticker.starts_with(&key)) || company.contains(term.as_str())
        })
    }
}

/// One ticker with the share-class separators removed, so the three spellings
/// of a class share a key and a prefix stays useful while typing.
fn share_class_key(value: &str) -> String {
    value
        .chars()
        .filter(|character| !matches!(character, '.' | '-' | ' ' | '/' | '^' | ':'))
        .flat_map(char::to_uppercase)
        .collect()
}

/// The entry and its clear button, plus the entry itself for callers that
/// need to re-apply the current text.
#[derive(Clone)]
pub(crate) struct FilterBar {
    pub(crate) widget: gtk4::Box,
    pub(crate) entry: Entry,
}

/// A filter bar. `on_change` receives the raw text on every keystroke.
pub(crate) fn bar(placeholder: &str, on_change: Rc<dyn Fn(String)>) -> FilterBar {
    let bar = gtk4::Box::new(Orientation::Horizontal, 4);
    bar.add_css_class("symbol-filter");
    let entry = Entry::new();
    entry.set_placeholder_text(Some(placeholder));
    entry.set_width_chars(16);
    entry.set_max_width_chars(28);
    entry.add_css_class("symbol-filter-entry");
    let clear = gtk4::Button::from_icon_name("edit-clear-symbolic");
    clear.add_css_class("flat");
    clear.set_tooltip_text(Some("Clear the filter"));
    clear.set_sensitive(false);
    {
        let on_change = on_change.clone();
        let clear = clear.clone();
        entry.connect_changed(move |entry| {
            let text = entry.text().to_string();
            clear.set_sensitive(!text.trim().is_empty());
            on_change(text);
        });
    }
    {
        let entry = entry.clone();
        clear.connect_clicked(move |_| entry.set_text(""));
    }
    bar.append(&entry);
    bar.append(&clear);
    FilterBar { widget: bar, entry }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_query_matches_everything() {
        let query = SymbolQuery::parse("   ");
        assert!(query.is_empty());
        assert!(query.matches("AAPL", "Apple Inc."));
    }

    #[test]
    fn a_symbol_matches_on_its_prefix() {
        let query = SymbolQuery::parse("aa");
        assert!(query.matches("AAPL", "Apple Inc."));
        assert!(query.matches("AAOI", "Applied Optoelectronics"));
        assert!(!query.matches("MSFT", "Microsoft Corporation"));
    }

    #[test]
    fn every_share_class_spelling_is_one_listing() {
        for typed in ["BRK.B", "BRK B", "brk-b"] {
            let query = SymbolQuery::parse(typed);
            assert!(query.matches("BRK B", "Berkshire Hathaway"), "{typed}");
            assert!(query.matches("BRK-B", "Berkshire Hathaway"), "{typed}");
        }
        assert!(SymbolQuery::parse("brkb").matches("BRK.B", "Berkshire Hathaway"));
        assert!(!SymbolQuery::parse("BRKA").matches("BRK.B", "Berkshire Hathaway"));
    }

    #[test]
    fn a_company_name_matches_anywhere() {
        let query = SymbolQuery::parse("opto");
        assert!(query.matches("AAOI", "Applied Optoelectronics"));
        assert!(!query.matches("AAPL", "Apple Inc."));
    }

    #[test]
    fn several_terms_all_have_to_match() {
        let query = SymbolQuery::parse("AAPL, apple");
        assert!(query.matches("AAPL", "Apple Inc."));
        assert!(!query.matches("AAPL", "Some Other Company"));
        assert!(!query.matches("MSFT", "Microsoft Corporation"));
    }
}
