//! The Movers tab: anonymous daily gainers and losers.
//!
//! Display-only by construction: rows are rendered and may be activated into
//! the chart, but nothing here writes quotes, alerts, scores, or valuation.

use crate::gui::AppState;
use gtk4::Button;
use std::cell::RefCell;
use std::rc::Rc;

use super::movers;
use super::search::SearchActivation;
use alpa_domain::{format_amount, format_percent, format_price};
use chrono::Utc;
use gtk4::glib::BoxedAnyObject;
use gtk4::prelude::*;
use gtk4::{
    gio, ColumnView, ColumnViewColumn, Label, ListItem, Orientation, SignalListItemFactory,
};
use movers::{MoverRow, MoversSide};

fn side_index(side: MoversSide) -> u32 {
    match side {
        MoversSide::Rise => 0,
        MoversSide::Fall => 1,
    }
}

fn side_at(index: u32) -> MoversSide {
    match index {
        1 => MoversSide::Fall,
        _ => MoversSide::Rise,
    }
}

pub(crate) fn build_panel(
    state: &Rc<RefCell<AppState>>,
    activation: &SearchActivation,
    options: &alpa_client::ResolveOptions,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 9);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Movers"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    // The credit line follows the provider the rows came from: a surface that
    // shows provider data names it.
    let note = Label::new(Some(movers::source_now().note()));
    note.add_css_class("settings-row-detail");
    note.set_xalign(0.0);
    note.set_wrap(true);
    body.append(&note);

    let side_dd = crate::gui::widgets::custom_drop_down(&["Gainers", "Losers"]);
    side_dd.set_widget_name("movers-side");
    side_dd.set_selected(side_index(state.borrow().markets.movers.side));
    let refresh = Button::with_label("Refresh");
    let controls = gtk4::Box::new(Orientation::Horizontal, 8);
    controls.append(&side_dd);
    controls.append(&refresh);
    body.append(&controls);

    let status = Label::new(None);
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    status.set_hexpand(true);
    body.append(&status);

    let model = gio::ListStore::new::<BoxedAnyObject>();
    let view = ColumnView::new(Some(gtk4::NoSelection::new(Some(model.clone()))));
    view.add_css_class("screener-results");
    view.set_show_row_separators(true);
    view.set_single_click_activate(true);
    view.set_reorderable(false);
    view.connect_activate({
        let rows = model.clone();
        let activation = activation.clone();
        move |_, position| {
            if let Some(item) = rows.item(position).and_downcast::<BoxedAnyObject>() {
                let row = item.borrow::<MoverRow>().clone();
                match movers::instrument(&row) {
                    // The exact listing the ranking named, then the chart symbol.
                    Some(listing) => {
                        crate::gui::search_webull::remember(&listing);
                        activation.activate(&listing.symbol);
                    }
                    // A provider that ranks symbols only: open the symbol itself.
                    None => activation.activate(&row.symbol),
                }
            }
        }
    });
    let mut volume_column = None;
    for (title, spec) in [
        ("Symbol", Column::Symbol),
        ("Name", Column::Name),
        ("Price", Column::Price),
        ("Chg %", Column::Change),
        ("Volume", Column::Volume),
    ] {
        let column = ColumnViewColumn::new(Some(title), Some(factory(spec)));
        column.set_expand(matches!(spec, Column::Name));
        view.append_column(&column);
        if matches!(spec, Column::Volume) {
            volume_column = Some(column);
        }
    }
    // Alpaca's ranking carries no volume, so the column is hidden for it rather
    // than showing a dash on every row.
    let volume_column = volume_column.expect("volume column");

    let scroll = crate::gui::scroll_motion::scrolled_window();
    crate::gui::scroll_motion::probe(&scroll, "movers-results");
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&view));
    body.append(&scroll);

    let render: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let model = model.clone();
        let status = status.clone();
        let note = note.clone();
        let volume_column = volume_column.clone();
        move || {
            let (side, rows_side, source, rows, error, loading, updated, fetched) = {
                let st = &state.borrow().markets.movers;
                (
                    st.side,
                    st.rows_side,
                    st.source,
                    st.rows.clone(),
                    st.error.clone(),
                    st.loading,
                    st.updated_at,
                    st.fetched_at,
                )
            };
            while model.n_items() > 0 {
                model.remove(0);
            }
            let trade = rows.iter().filter_map(|row| row.trade_time).max();
            for row in rows {
                model.append(&BoxedAnyObject::new(row));
            }
            // The rows name their own side, so a failed switch cannot present
            // old rows as the ranking that was asked for.
            let label = rows_side.unwrap_or(side).label();
            // A provider switch is visible in the credit line and the status
            // line, never inferred from the numbers.
            let source = source.unwrap_or_else(movers::source_now);
            note.set_text(source.note());
            volume_column.set_visible(source.ranks_volume());
            let coverage = coverage_line(updated, trade, fetched);
            status.set_text(&match (loading, error) {
                (true, _) => "Loading…".to_string(),
                (false, Some(error)) if model.n_items() == 0 => error,
                (false, Some(error)) => format!("{error} · showing {label} · {coverage}"),
                (false, None) => {
                    format!(
                        "{} {label} · {} · {coverage}",
                        model.n_items(),
                        source.label()
                    )
                }
            });
        }
    });
    movers::set_refresh(Some(render.clone()));
    side_dd.connect_selected_notify({
        let state = state.clone();
        let options = options.clone();
        move |dropdown| movers::run(&state, &options, side_at(dropdown.selected()))
    });
    refresh.connect_clicked({
        let state = state.clone();
        let options = options.clone();
        move |_| {
            let side = state.borrow().markets.movers.side;
            movers::run(&state, &options, side);
        }
    });

    // A ranking older than the refresh interval is fetched again on open.
    let stale = {
        let st = &state.borrow().markets.movers;
        st.rows.is_empty()
            || st
                .fetched_at
                .map(|at| {
                    Utc::now()
                        .signed_duration_since(at)
                        .to_std()
                        .map_or(true, |age| age >= movers::REFRESH_INTERVAL)
                })
                .unwrap_or(true)
    };
    render();
    if stale {
        // The borrow ends before the fetch starts, which takes its own.
        let side = state.borrow().markets.movers.side;
        movers::run(state, options, side);
    }

    let page_scroll = crate::gui::scroll_window();
    page_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    page_scroll.set_hexpand(true);
    page_scroll.set_vexpand(true);
    page_scroll.set_child(Some(&body));
    let page = gtk4::Box::new(Orientation::Vertical, 0);
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.append(&page_scroll);
    page
}

/// When the ranking was stamped, which session its trades belong to, and when
/// this copy was read. The ranking can update after the last trade, so the two
/// stamps are never merged into one.
fn coverage_line(
    updated: Option<chrono::DateTime<Utc>>,
    trade: Option<chrono::DateTime<Utc>>,
    fetched: Option<chrono::DateTime<Utc>>,
) -> String {
    let mut parts = Vec::new();
    if let Some(updated) = updated {
        parts.push(format!(
            "values as of {} UTC",
            updated.format("%Y-%m-%d %H:%M")
        ));
    }
    if let Some(trade) = trade {
        parts.push(format!(
            "trades {} {}",
            alpa_chart::et_date(trade).format("%Y-%m-%d"),
            trade.format("%H:%M UTC")
        ));
    }
    if let Some(fetched) = fetched {
        parts.push(format!("fetched {} UTC", fetched.format("%Y-%m-%d %H:%M")));
    }
    if parts.is_empty() {
        "no values yet".to_string()
    } else {
        parts.join(" · ")
    }
}

pub(crate) fn close_panel() {
    movers::set_refresh(None);
}

#[derive(Clone, Copy)]
enum Column {
    Symbol,
    Name,
    Price,
    Change,
    Volume,
}

fn factory(spec: Column) -> SignalListItemFactory {
    let factory = SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let cell = Label::new(None);
        cell.add_css_class("screener-cell");
        cell.set_xalign(match spec {
            Column::Symbol => 0.0,
            Column::Name => 0.0,
            _ => 1.0,
        });
        cell.set_ellipsize(gtk4::pango::EllipsizeMode::End);
        item.set_child(Some(&cell));
    });
    factory.connect_bind(move |_, item| {
        let item = item.downcast_ref::<ListItem>().expect("list item");
        let Some(row) = item.item().and_downcast::<BoxedAnyObject>() else {
            return;
        };
        let row = row.borrow::<MoverRow>().clone();
        let Some(cell) = item.child().and_downcast::<Label>() else {
            return;
        };
        let text = match spec {
            Column::Symbol => row.symbol.clone(),
            Column::Name => row.name.clone(),
            Column::Price => format_price(row.price),
            Column::Change => format_percent(row.change_ratio.map(|ratio| ratio * 100.0)),
            Column::Volume => format_amount(row.volume),
        };
        cell.set_text(&text);
    });
    factory
}
