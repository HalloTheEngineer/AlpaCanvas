//! Provider-specific control state for the screener panel.

use crate::gui::AppState;
use std::cell::RefCell;
use std::rc::Rc;

use super::screener_view::{self, SORT_FIELDS};
use alpa_domain::{ScreenField, ScreenProvider};
use gtk4::prelude::*;
use gtk4::{DropDown, Entry, Label, ToggleButton};

/// Fields a local scan can only answer with an opt-in fundamentals source.
pub(super) fn is_fundamental_sort(field: ScreenField) -> bool {
    matches!(
        field,
        ScreenField::MarketCap | ScreenField::Pe | ScreenField::DividendYield | ScreenField::Sector
    )
}

/// Apply a provider choice to the panel controls in place: which entries
/// accept a value, which sort the provider can serve, and the note shown
/// beside the picker.
#[allow(clippy::too_many_arguments)]
pub(super) fn apply(
    state: &Rc<RefCell<AppState>>,
    provider: ScreenProvider,
    cap_min: &Entry,
    cap_max: &Entry,
    pe_max: &Entry,
    yield_min: &Entry,
    sector_dd: &DropDown,
    sort_dd: &DropDown,
    trend_dd: &DropDown,
    order_toggle: &ToggleButton,
    limit_entry: &Entry,
    distribution_panel: &gtk4::Box,
    distribution_dd: &DropDown,
    provider_note: &Label,
    warning: &Label,
) {
    if state
        .borrow()
        .markets
        .screener
        .result
        .as_ref()
        .is_some_and(|result| result.provider != provider)
    {
        state.borrow_mut().markets.screener.result = None;
    }
    let local = provider == ScreenProvider::Local;
    let webull = provider == ScreenProvider::Webull;
    // Only the TradingView provider is unofficial in the sense the
    // warning describes; Webull has its own note.
    warning.set_visible(provider == ScreenProvider::TradingView);
    let fundamentals_source = state.borrow().settings.local_fundamentals;
    let local_fundamentals = fundamentals_source.is_enabled();
    // TradingView supplies fundamentals itself; the local engine needs
    // the opt-in source, and Webull has none of these fields.
    let fundamentals = match provider {
        ScreenProvider::TradingView => true,
        ScreenProvider::Local => local_fundamentals,
        ScreenProvider::Webull => false,
    };
    // Market cap is a Webull rule even though it needs fundamentals
    // locally; P/E, yield, and sector are not.
    let cap = fundamentals || webull;
    trend_dd.set_sensitive(local);
    if !local {
        trend_dd.set_selected(0);
    }
    for entry in [&cap_min, &cap_max] {
        entry.set_sensitive(cap);
        if !cap {
            entry.set_text("");
        }
    }
    for entry in [&pe_max, &yield_min] {
        entry.set_sensitive(fundamentals);
        if !fundamentals {
            entry.set_text("");
        }
    }
    sector_dd.set_sensitive(fundamentals);
    if !fundamentals {
        sector_dd.set_selected(0);
    }
    let sort_field = SORT_FIELDS
        .get(sort_dd.selected() as usize)
        .map(|(field, _)| *field);
    let unsupported = sort_field.is_some_and(|field| match provider {
        ScreenProvider::Webull => field != ScreenField::MarketCap,
        ScreenProvider::Local => !fundamentals && is_fundamental_sort(field),
        ScreenProvider::TradingView => field.is_local_only(),
    });
    if unsupported {
        let fallback = if webull {
            ScreenField::MarketCap
        } else {
            ScreenField::Volume
        };
        if let Some(index) = SORT_FIELDS.iter().position(|(field, _)| *field == fallback) {
            sort_dd.set_selected(index as u32);
        }
    }
    if webull {
        // The guest route only answers highest-first market cap.
        order_toggle.set_active(true);
    }
    limit_entry.set_sensitive(webull);
    if !webull {
        limit_entry.set_text("");
    }
    // Only Webull has a histogram; another provider's panel is hidden rather
    // than left looking active.
    distribution_panel.set_visible(webull);
    distribution_dd.set_sensitive(webull);
    provider_note.set_text(match provider {
        ScreenProvider::Webull => screener_view::WEBULL_NOTE,
        ScreenProvider::Local
            if fundamentals_source == alpa_domain::FundamentalsSource::Finnhub =>
        {
            screener_view::FINNHUB_NOTE
        }
        ScreenProvider::Local if fundamentals_source.is_enabled() => {
            screener_view::LOCAL_FUNDAMENTALS_NOTE
        }
        ScreenProvider::Local => screener_view::LOCAL_NOTE,
        ScreenProvider::TradingView => screener_view::TRADINGVIEW_NOTE,
    });
}
