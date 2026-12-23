use super::super::fetch::{CompanyData, Core, EarningsData};
use super::super::Ctx;
use super::widgets::{
    blank_card, card, card_grid, clear, detail_grid, metric_flow, note, notice, percent_label,
    quarter, split_grid, text_label, truncate, wrapped_label,
};
use crate::gui::logos;
use alpa_domain::{format_amount, format_number, format_price};
use alpa_finnhub::{EarningsSurprise, InsiderTransaction, NewsItem};
use gtk4::prelude::*;
use gtk4::{pango, Align, Box as GtkBox, Label, Orientation};

fn data_notes(container: &GtkBox, messages: &[String]) {
    if messages.is_empty() {
        return;
    }
    let (card, body) = card("DATA NOTES", Some("Provider and coverage messages"));
    for message in messages {
        note(&body, message, true);
    }
    container.append(&card);
}

fn profile_card(core: &Core) -> Option<GtkBox> {
    let snapshot = core.snapshot.as_ref()?;
    let profile = &snapshot.profile;
    let mut rows = Vec::new();
    for (label, value) in [
        ("Name", profile.name.as_deref()),
        ("Ticker", profile.ticker.as_deref()),
        ("Exchange", profile.exchange.as_deref()),
        ("Industry", profile.industry.as_deref()),
        ("Country", profile.country.as_deref()),
        ("Currency", profile.currency.as_deref()),
        ("IPO", profile.ipo.as_deref()),
        ("Phone", profile.phone.as_deref()),
    ] {
        if let Some(value) = value {
            rows.push((label, value.to_string()));
        }
    }
    if rows.is_empty() && profile.weburl.is_none() {
        return None;
    }
    let (card, body) = card("COMPANY PROFILE", Some("Finnhub company metadata"));
    if !rows.is_empty() {
        body.append(&metric_flow(&rows, 3));
    }
    if let Some(site) = profile.weburl.as_deref() {
        let link = gtk4::LinkButton::with_label(site, site);
        link.add_css_class("overview-website");
        link.set_halign(Align::Start);
        body.append(&link);
    }
    Some(card)
}

fn peers_card(ctx: &Ctx, data: &CompanyData) -> GtkBox {
    let (card, body) = card(
        "PEERS",
        Some("Select to rebind this overview; middle-click opens another"),
    );
    let flow = gtk4::FlowBox::new();
    flow.add_css_class("overview-peer-grid");
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_halign(Align::Start);
    flow.set_column_spacing(7);
    flow.set_row_spacing(7);
    flow.set_homogeneous(false);
    flow.set_min_children_per_line(1);
    flow.set_max_children_per_line(6);
    let own = ctx.symbol.clone();
    let mut added = 0;
    for peer in &data.peers {
        if peer.eq_ignore_ascii_case(&own) {
            continue;
        }
        let button = gtk4::Button::new();
        button.add_css_class("peer-chip");
        button.set_tooltip_text(Some(&format!(
            "Show {peer} in this overview\nMiddle-click opens its Overview tab"
        )));
        let content = GtkBox::new(Orientation::Horizontal, 6);
        content.append(&logos::widget(peer, 16));
        content.append(&Label::new(Some(peer)));
        button.set_child(Some(&content));
        let on_symbol = ctx.on_symbol.clone();
        let on_symbol_new = ctx.on_symbol_new.clone();
        let peer = peer.clone();
        let new_symbol = peer.clone();
        button.connect_clicked(move |_| {
            on_symbol(&peer);
        });
        crate::gui::widgets::on_middle_click(&button, move |_, _| {
            on_symbol_new(&new_symbol);
        });
        flow.append(&button);
        added += 1;
    }
    if added == 0 {
        note(&body, "No peers returned for this symbol.", false);
    } else {
        body.append(&flow);
    }
    card
}

pub(crate) fn company(ctx: &Ctx, container: &GtkBox, data: &CompanyData, core: &Core) {
    clear(container);
    if let Some(profile) = profile_card(core) {
        container.append(&profile);
    }
    container.append(&peers_card(ctx, data));

    let (insider_card, insider_body) = card(
        "INSIDER FILINGS",
        Some("Latest reported insider transactions"),
    );
    if data.insiders.is_empty() {
        note(
            &insider_body,
            "No insider filings returned for this symbol.",
            false,
        );
    } else {
        insider_body.append(&insider_table(&data.insiders));
    }
    container.append(&insider_card);
    data_notes(container, &data.notices);
}

pub(crate) fn news(container: &GtkBox, items: &[NewsItem]) {
    clear(container);
    if items.is_empty() {
        container.append(&notice("No company news in the last two weeks.", false));
        return;
    }
    let mut cards = Vec::new();
    for item in items {
        let (card, body) = blank_card();
        card.add_css_class("overview-news-card");
        card.set_size_request(320, -1);
        let head = gtk4::LinkButton::with_label(&item.url, &item.headline);
        head.set_halign(Align::Start);
        head.set_hexpand(true);
        head.add_css_class("overview-link");
        head.add_css_class("overview-news-headline");
        if let Some(label) = head
            .child()
            .and_then(|child| child.downcast::<Label>().ok())
        {
            label.set_xalign(0.0);
            label.set_wrap(true);
            label.set_max_width_chars(52);
            label.set_lines(3);
            label.set_ellipsize(pango::EllipsizeMode::End);
        }
        body.append(&head);
        let when = item
            .published()
            .map(|time| time.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "—".to_string());
        body.append(&text_label(
            &format!("{when} · {}", item.source),
            "overview-news-meta",
        ));
        if !item.summary.is_empty() {
            let summary = wrapped_label(&item.summary, "overview-news-summary");
            summary.set_max_width_chars(64);
            summary.set_lines(4);
            summary.set_ellipsize(pango::EllipsizeMode::End);
            body.append(&summary);
        }
        cards.push(card);
    }
    container.append(&card_grid(cards, 2));
}

pub(crate) fn earnings(container: &GtkBox, data: &EarningsData) {
    clear(container);
    let (upcoming_card, upcoming_body) = card(
        "UPCOMING",
        Some("Scheduled earnings within the next 180 days"),
    );
    if data.upcoming.is_empty() {
        note(
            &upcoming_body,
            "No scheduled earnings date in the next 180 days.",
            false,
        );
    } else {
        for entry in &data.upcoming {
            let entry_box = GtkBox::new(Orientation::Vertical, 8);
            entry_box.add_css_class("overview-earnings-entry");
            entry_box.append(&text_label(&quarter(entry), "overview-earnings-quarter"));
            entry_box.append(&detail_grid(&[
                ("Date", entry.date.clone()),
                ("EPS estimate", format_number(entry.eps_estimate)),
                ("Revenue estimate", format_amount(entry.revenue_estimate)),
            ]));
            upcoming_body.append(&entry_box);
        }
    }

    let (reported_card, reported_body) = card(
        "REPORTED",
        Some("Estimate, actual, and surprise by quarter"),
    );
    if data.surprises.is_empty() {
        note(&reported_body, "No reported quarters returned.", false);
    } else {
        reported_body.append(&surprise_table(&data.surprises));
    }
    container.append(&split_grid(upcoming_card, reported_card, 320, 560));
    data_notes(container, &data.notices);
}

fn table_label(text: &str, numeric: bool) -> Label {
    let label = text_label(text, "overview-table-cell");
    if numeric {
        label.add_css_class("overview-number");
        label.set_xalign(1.0);
        label.set_halign(Align::End);
    }
    label.set_selectable(true);
    label
}

fn insider_table(rows: &[InsiderTransaction]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.add_css_class("overview-table");
    grid.set_column_spacing(18);
    grid.set_row_spacing(10);
    grid.set_hexpand(true);
    for (column, title) in ["DATE", "INSIDER", "TYPE", "SHARES", "PRICE"]
        .iter()
        .enumerate()
    {
        let label = text_label(title, "overview-table-header");
        if column >= 3 {
            label.set_xalign(1.0);
            label.set_halign(Align::End);
        }
        grid.attach(&label, column as i32, 0, 1, 1);
    }
    for (index, row) in rows.iter().enumerate() {
        let kind = if row.is_sale() {
            "Sale".to_string()
        } else if row.transaction_code.is_empty() {
            "Other".to_string()
        } else {
            row.transaction_code.clone()
        };
        let shares = row
            .change
            .map(|change| format!("{change:+.0}"))
            .unwrap_or_else(|| "—".to_string());
        let name = table_label(&truncate(&row.name, 42), false);
        name.set_hexpand(true);
        name.set_ellipsize(pango::EllipsizeMode::End);
        name.set_tooltip_text(Some(&row.name));
        for (column, label) in [
            table_label(&row.transaction_date, false),
            name,
            table_label(&kind, false),
            table_label(&shares, true),
            table_label(&format_price(row.transaction_price), true),
        ]
        .into_iter()
        .enumerate()
        {
            grid.attach(&label, column as i32, index as i32 + 1, 1, 1);
        }
    }
    grid
}

fn surprise_table(rows: &[EarningsSurprise]) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.add_css_class("overview-table");
    grid.set_column_spacing(16);
    grid.set_row_spacing(10);
    grid.set_hexpand(true);
    for (column, title) in ["QUARTER", "PERIOD", "EPS EST.", "EPS ACTUAL", "SURPRISE"]
        .iter()
        .enumerate()
    {
        let label = text_label(title, "overview-table-header");
        if column >= 2 {
            label.set_xalign(1.0);
            label.set_halign(Align::End);
        }
        grid.attach(&label, column as i32, 0, 1, 1);
    }
    for (index, row) in rows.iter().enumerate() {
        let quarter = match (row.year, row.quarter) {
            (Some(year), Some(quarter)) => format!("{year} Q{quarter}"),
            _ => "—".to_string(),
        };
        let surprise = percent_label(row.surprise_percent);
        surprise.add_css_class("overview-table-cell");
        surprise.set_xalign(1.0);
        surprise.set_halign(Align::End);
        for (column, label) in [
            table_label(&quarter, false),
            table_label(&row.period, false),
            table_label(&format_number(row.estimate), true),
            table_label(&format_number(row.actual), true),
            surprise,
        ]
        .into_iter()
        .enumerate()
        {
            grid.attach(&label, column as i32, index as i32 + 1, 1, 1);
        }
    }
    grid
}
