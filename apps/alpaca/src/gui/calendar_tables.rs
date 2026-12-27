//! Cell factories for the Calendar tab's U.S. tables.
//!
//! Each table shows its own facts — an earnings window, a split ratio, a cash
//! amount — so the cell formatting lives here rather than in the panel that
//! wires the tables up.

use super::calendar_rows::{DividendRow, SplitRow, UsRow};
use gtk4::glib::BoxedAnyObject;
use gtk4::prelude::*;
use gtk4::{Label, ListItem, SignalListItemFactory};

/// Column titles and specs, in display order.
pub(crate) const US_COLUMNS: [(&str, UsColumn); 5] = [
    ("Symbol", UsColumn::Symbol),
    ("Name", UsColumn::Name),
    ("Date", UsColumn::Date),
    ("Quarter", UsColumn::Quarter),
    ("EPS est", UsColumn::Estimate),
];

pub(crate) const SPLIT_COLUMNS: [(&str, SplitColumn); 4] = [
    ("Symbol", SplitColumn::Symbol),
    ("Name", SplitColumn::Name),
    ("Effective", SplitColumn::Date),
    ("Ratio", SplitColumn::Ratio),
];

pub(crate) const DIVIDEND_COLUMNS: [(&str, DividendColumn); 5] = [
    ("Symbol", DividendColumn::Symbol),
    ("Name", DividendColumn::Name),
    ("Ex-date", DividendColumn::ExDate),
    ("Amount", DividendColumn::Amount),
    ("Pays", DividendColumn::Pay),
];

impl UsColumn {
    pub(crate) const fn expand(self) -> bool {
        matches!(self, Self::Name)
    }
}

impl SplitColumn {
    pub(crate) const fn expand(self) -> bool {
        // The ratio carries its direction ("4:1 · reverse split"), so it needs
        // the room instead of being truncated to the number.
        matches!(self, Self::Name | Self::Ratio)
    }
}

impl DividendColumn {
    pub(crate) const fn expand(self) -> bool {
        matches!(self, Self::Name)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DividendColumn {
    Symbol,
    Name,
    ExDate,
    Amount,
    Pay,
}

pub(crate) fn dividend_factory(spec: DividendColumn) -> SignalListItemFactory {
    let factory = SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let cell = Label::new(None);
        cell.add_css_class("screener-cell");
        cell.set_xalign(match spec {
            DividendColumn::Amount => 1.0,
            _ => 0.0,
        });
        cell.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        item.set_child(Some(&cell));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let Some(row) = item.item().and_downcast::<BoxedAnyObject>() else {
            return;
        };
        let row = row.borrow::<DividendRow>().clone();
        let Some(cell) = item.child().and_downcast::<Label>() else {
            return;
        };
        let text = match spec {
            DividendColumn::Symbol => {
                if row.exchange.is_empty() {
                    row.symbol.clone()
                } else {
                    format!("{} · {}", row.symbol, row.exchange)
                }
            }
            DividendColumn::Name => row.name.clone(),
            DividendColumn::ExDate => row.ex_date.format("%a %d %b").to_string(),
            DividendColumn::Amount => row.amount_label(),
            DividendColumn::Pay => row.pay_label(),
        };
        cell.set_text(&text);
    });
    factory
}

#[derive(Clone, Copy)]
pub(crate) enum SplitColumn {
    Symbol,
    Name,
    Date,
    Ratio,
}

pub(crate) fn split_factory(spec: SplitColumn) -> SignalListItemFactory {
    let factory = SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let cell = Label::new(None);
        cell.add_css_class("screener-cell");
        cell.set_xalign(match spec {
            SplitColumn::Ratio => 1.0,
            _ => 0.0,
        });
        cell.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        item.set_child(Some(&cell));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let Some(row) = item.item().and_downcast::<BoxedAnyObject>() else {
            return;
        };
        let row = row.borrow::<SplitRow>().clone();
        let Some(cell) = item.child().and_downcast::<Label>() else {
            return;
        };
        let text = match spec {
            SplitColumn::Symbol => {
                if row.exchange.is_empty() {
                    row.symbol.clone()
                } else {
                    format!("{} · {}", row.symbol, row.exchange)
                }
            }
            SplitColumn::Name => row.name.clone(),
            SplitColumn::Date => row.effective_date.format("%a %d %b").to_string(),
            SplitColumn::Ratio => row.ratio_label(),
        };
        cell.set_text(&text);
    });
    factory
}

#[derive(Clone, Copy)]
pub(crate) enum UsColumn {
    Symbol,
    Name,
    Date,
    Quarter,
    Estimate,
}

pub(crate) fn us_factory(spec: UsColumn) -> SignalListItemFactory {
    let factory = SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let cell = Label::new(None);
        cell.add_css_class("screener-cell");
        cell.set_xalign(match spec {
            // Dates and quarters read left to right like the watchlist rows;
            // only the estimate is a number to compare down a column.
            UsColumn::Estimate => 1.0,
            _ => 0.0,
        });
        cell.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        item.set_child(Some(&cell));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let Some(row) = item.item().and_downcast::<BoxedAnyObject>() else {
            return;
        };
        let row = row.borrow::<UsRow>().clone();
        let Some(cell) = item.child().and_downcast::<Label>() else {
            return;
        };
        let text = match spec {
            UsColumn::Symbol => {
                if row.exchange.is_empty() {
                    row.symbol.clone()
                } else {
                    format!("{} · {}", row.symbol, row.exchange)
                }
            }
            UsColumn::Name => row.name.clone(),
            // A provider window is shown as a range, never as one confirmed day.
            UsColumn::Date => row.date_label(),
            UsColumn::Quarter => row.label(),
            UsColumn::Estimate => match row.eps_estimate {
                Some(value) => format!("{value:.2}"),
                None => "—".to_string(),
            },
        };
        cell.set_text(&text);
    });
    factory
}
