//! New-tab launcher: symbol field, view cards, and recent symbols.

use super::{
    open_account, open_calendar, open_chart, open_heatmap, open_movers, open_news, open_overview,
    open_research, open_screener,
};
use crate::gui::scroll_window;
use crate::gui::watchlist::WatchCtx;
use gtk4::prelude::*;
use gtk4::{Box as GtkBox, Button, Entry, Image, Label, Orientation};

pub(crate) struct Launcher {
    pub(crate) root: GtkBox,
    pub(crate) entry: Entry,
}

struct CardSpec {
    title: &'static str,
    detail: &'static str,
    icon: &'static str,
    class: &'static str,
}

const CARDS: [CardSpec; 9] = [
    CardSpec {
        title: "Chart",
        detail: "Candles, indicators, drawings, and the watchlist",
        icon: "applications-graphics-symbolic",
        class: "launcher-chart",
    },
    CardSpec {
        title: "Account",
        detail: "Equity curve, performance, positions, and orders",
        icon: "avatar-default-symbolic",
        class: "launcher-account",
    },
    CardSpec {
        title: "Heatmap",
        detail: "S&P 500, world indices, custom lists, and your positions",
        icon: "view-app-grid-symbolic",
        class: "launcher-heatmap",
    },
    CardSpec {
        title: "Screener",
        detail: "Filter the market by fundamentals and technicals",
        icon: "view-list-symbolic",
        class: "launcher-screener",
    },
    CardSpec {
        title: "Movers",
        detail: "Daily gainers and losers from the anonymous Webull ranking",
        icon: "view-sort-descending-symbolic",
        class: "launcher-movers",
    },
    CardSpec {
        title: "Calendar",
        detail: "Watchlist earnings and ex-dividend dates in one order",
        icon: "x-office-calendar-symbolic",
        class: "launcher-calendar",
    },
    CardSpec {
        title: "News",
        detail: "Alpaca, TradingView, and RSS headlines with the reader",
        icon: "x-office-document-symbolic",
        class: "launcher-news",
    },
    CardSpec {
        title: "Research",
        detail: "Evidence-backed agent thesis, rating, and local run history",
        icon: "system-search-symbolic",
        class: "launcher-research",
    },
    CardSpec {
        title: "Overview",
        detail: "Fundamentals, technicals, company, news, and earnings",
        icon: "dialog-information-symbolic",
        class: "launcher-overview",
    },
];

pub(crate) fn build(ctx: &WatchCtx, recents: &[String]) -> Launcher {
    let root = GtkBox::new(Orientation::Vertical, 18);
    root.add_css_class("tab-launcher");
    root.set_hexpand(true);
    root.set_vexpand(true);
    root.set_halign(gtk4::Align::Fill);
    root.set_valign(gtk4::Align::Fill);

    let content = GtkBox::new(Orientation::Vertical, 16);
    content.add_css_class("launcher-content");
    content.set_halign(gtk4::Align::Fill);
    content.set_valign(gtk4::Align::Start);
    content.set_hexpand(true);
    content.set_vexpand(true);

    let heading = Label::new(Some("Open a view"));
    heading.add_css_class("launcher-heading");
    heading.set_xalign(0.0);
    content.append(&heading);

    let subtitle = Label::new(Some(
        "Search a symbol, or choose the workspace you want beside the chart.",
    ));
    subtitle.add_css_class("launcher-subtitle");
    subtitle.set_xalign(0.0);
    subtitle.set_wrap(true);
    content.append(&subtitle);

    let entry = Entry::new();
    entry.add_css_class("launcher-search");
    entry.set_placeholder_text(Some("Search a symbol  ·  AAPL, XETR:SAP, BTC/USD"));
    entry.set_icon_from_icon_name(
        gtk4::EntryIconPosition::Primary,
        Some("system-search-symbolic"),
    );
    entry.set_hexpand(true);
    {
        let state = ctx.state.clone();
        let entry_for_cb = entry.clone();
        entry.connect_activate(move |entry| {
            let text = entry.text().to_string();
            if text.trim().is_empty() {
                entry_for_cb.grab_focus();
                return;
            }
            let _ = &state;
            open_chart(&text);
        });
    }
    content.append(&entry);

    let grid = gtk4::FlowBox::new();
    grid.add_css_class("launcher-grid");
    grid.set_selection_mode(gtk4::SelectionMode::None);
    grid.set_column_spacing(12);
    grid.set_row_spacing(12);
    grid.set_homogeneous(true);
    grid.set_min_children_per_line(1);
    grid.set_max_children_per_line(3);
    let selected = ctx.state.borrow().selection.symbol.clone();
    for card in &CARDS {
        grid.append(&card_button(card, &selected));
    }
    content.append(&grid);

    let recent_box = GtkBox::new(Orientation::Vertical, 6);
    recent_box.add_css_class("launcher-recents");
    let recent_label = Label::new(Some("RECENT AND WATCHLIST"));
    recent_label.add_css_class("settings-section");
    recent_label.set_xalign(0.0);
    recent_box.append(&recent_label);
    let chips = gtk4::FlowBox::new();
    chips.add_css_class("launcher-chips");
    chips.set_selection_mode(gtk4::SelectionMode::None);
    chips.set_column_spacing(6);
    chips.set_row_spacing(6);
    chips.set_min_children_per_line(1);
    chips.set_max_children_per_line(8);
    let symbols = recent_symbols(ctx, recents);
    if symbols.is_empty() {
        let hint = Label::new(Some("Your watchlists will appear here."));
        hint.add_css_class("settings-row-detail");
        hint.set_xalign(0.0);
        chips.append(&hint);
    } else {
        for symbol in symbols {
            let chip = Button::with_label(&symbol);
            chip.add_css_class("launcher-chip");
            chip.set_tooltip_text(Some(&format!("Open {symbol} in a new tab")));
            let primary_symbol = symbol.clone();
            chip.connect_clicked(move |_| {
                open_chart(&primary_symbol);
            });
            crate::gui::widgets::on_middle_click(&chip, move |_, _| {
                open_chart(&symbol);
            });
            chips.append(&chip);
        }
    }
    recent_box.append(&chips);
    content.append(&recent_box);

    let scroll = scroll_window();
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    scroll.set_min_content_width(0);
    scroll.set_min_content_height(0);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&content));
    root.append(&scroll);
    entry.grab_focus();
    Launcher { root, entry }
}

fn recent_symbols(ctx: &WatchCtx, recents: &[String]) -> Vec<String> {
    let mut symbols = recents.to_vec();
    if symbols.len() < 6 {
        let state = ctx.state.borrow();
        for list in &state.watchlist.lists {
            for symbol in list.symbols.iter().take(8) {
                if !symbols
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(symbol))
                {
                    symbols.push(symbol.clone());
                }
                if symbols.len() >= 8 {
                    break;
                }
            }
            if symbols.len() >= 8 {
                break;
            }
        }
    }
    symbols.truncate(8);
    symbols
}

fn card_button(spec: &CardSpec, selected: &str) -> Button {
    let button = Button::new();
    button.add_css_class("launcher-card");
    button.add_css_class(spec.class);
    button.set_hexpand(true);
    button.set_vexpand(false);

    let content = GtkBox::new(Orientation::Horizontal, 12);
    let icon = Image::from_icon_name(spec.icon);
    icon.add_css_class("launcher-card-icon");
    crate::gui::ui_scale::pixel_size(&icon, 28);
    icon.set_valign(gtk4::Align::Start);
    content.append(&icon);
    let text = GtkBox::new(Orientation::Vertical, 3);
    text.set_hexpand(true);
    let title = Label::new(Some(spec.title));
    title.add_css_class("launcher-card-title");
    title.set_xalign(0.0);
    text.append(&title);
    let detail = Label::new(Some(spec.detail));
    detail.add_css_class("launcher-card-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    detail.set_max_width_chars(34);
    text.append(&detail);
    content.append(&text);
    button.set_child(Some(&content));

    let title = spec.title;
    let symbol = selected.to_string();
    button.connect_clicked(move |_| match title {
        "Chart" => {
            open_chart(&symbol);
        }
        "Account" => open_account(),
        "Heatmap" => open_heatmap(),
        "Screener" => open_screener(),
        "Movers" => open_movers(),
        "Calendar" => open_calendar(),
        "News" => open_news(),
        "Research" => open_research(),
        "Overview" => open_overview(&symbol),
        _ => {}
    });
    button
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_cover_the_core_views() {
        let titles = CARDS.iter().map(|card| card.title).collect::<Vec<_>>();
        assert_eq!(
            titles,
            vec![
                "Chart", "Account", "Heatmap", "Screener", "Movers", "Calendar", "News",
                "Research", "Overview"
            ]
        );
        assert_eq!(CARDS.len(), 9);
    }
}
