//! Stock screener dialog.

use crate::gui::persist::persist;
use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::theme;
use crate::gui::{screener_provider, screener_view, AppState};
use alpa_client::ResolveOptions;
use gtk4::{Button, Label, Orientation};
use std::cell::{Cell as StdCell, RefCell};
use std::rc::Rc;

use super::screener;
use super::screener_provider::is_fundamental_sort;
use super::screener_saved;
use super::screener_table::ScreenerTable;
use super::screener_view::{
    apply_bounds, field, parse_field, set_entry, SECTORS, SORT_FIELDS, TRENDS,
};
use super::search::SearchActivation;
use alpa_domain::{
    build_query, format_amount, FilterOp, ScreenField, ScreenFilter, ScreenInput, ScreenProvider,
    ScreenQuery, ScreenSort, ScreenValue, MAX_SCREEN_LIMIT,
};
use gtk4::prelude::*;
use gtk4::Entry;

const PAGE_SIZE: usize = 100;

fn greater_filter(field: ScreenField) -> ScreenFilter {
    ScreenFilter {
        field,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    }
}

pub(crate) fn build_panel(
    state: &Rc<RefCell<AppState>>,
    activation: &SearchActivation,
    options: &ResolveOptions,
) -> gtk4::Box {
    let body = gtk4::Box::new(Orientation::Vertical, 9);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("Stock screener"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let warning = Label::new(None);
    warning.set_xalign(0.0);
    warning.set_wrap(true);
    warning.set_markup(&format!(
        "<span foreground=\"{}\">Unofficial TradingView scanner. Data may be delayed and fields can change without notice.</span>",
        theme::warning_hex()
    ));
    body.append(&warning);

    // Webull stays opt-in: the entry only exists when the capability is on.
    let providers = {
        let mut providers = vec![ScreenProvider::TradingView, ScreenProvider::Local];
        if crate::research::webull_capability("screener") {
            providers.push(ScreenProvider::Webull);
        }
        providers
    };
    let providers = Rc::new(providers);
    // A provider whose capability is off cannot be active: fall back instead of
    // showing one picker entry while every scan runs against another.
    let mut current_provider = state.borrow().markets.screener.provider;
    if !providers.contains(&current_provider) {
        current_provider = providers[0];
        state.borrow_mut().markets.screener.provider = current_provider;
    }
    let provider_labels = providers
        .iter()
        .map(|provider| provider.label())
        .collect::<Vec<_>>();
    let provider_dd = crate::gui::widgets::custom_drop_down(&provider_labels);
    provider_dd.set_widget_name("screener-provider");
    provider_dd.set_valign(gtk4::Align::Center);
    provider_dd.set_selected(
        providers
            .iter()
            .position(|provider| *provider == current_provider)
            .unwrap_or(0) as u32,
    );
    let provider_note = Label::new(None);
    provider_note.add_css_class("settings-row-detail");
    provider_note.set_xalign(0.0);
    provider_note.set_wrap(true);
    provider_note.set_hexpand(true);
    let provider_row = gtk4::Box::new(Orientation::Horizontal, 8);
    let provider_label = Label::new(Some("Provider"));
    provider_label.add_css_class("settings-row-detail");
    provider_row.append(&provider_label);
    provider_row.append(&provider_dd);
    provider_row.append(&provider_note);
    body.append(&provider_row);

    let cap_min = Entry::new();
    cap_min.set_placeholder_text(Some("10B"));
    let cap_max = Entry::new();
    cap_max.set_placeholder_text(Some("Any"));
    let price_min = Entry::new();
    price_min.set_placeholder_text(Some("Any"));
    let price_max = Entry::new();
    price_max.set_placeholder_text(Some("Any"));
    let volume_min = Entry::new();
    volume_min.set_placeholder_text(Some("1M"));
    let change_min = Entry::new();
    change_min.set_placeholder_text(Some("Any %"));
    let change_max = Entry::new();
    change_max.set_placeholder_text(Some("Any %"));
    let pe_max = Entry::new();
    pe_max.set_placeholder_text(Some("Any"));
    let yield_min = Entry::new();
    yield_min.set_placeholder_text(Some("Any %"));
    let rsi_min = Entry::new();
    rsi_min.set_placeholder_text(Some("Any"));
    let rsi_max = Entry::new();
    rsi_max.set_placeholder_text(Some("Any"));

    let filters = gtk4::Box::new(Orientation::Vertical, 5);
    let row_one = gtk4::Box::new(Orientation::Horizontal, 14);
    row_one.append(&field("Mkt cap min", &cap_min));
    row_one.append(&field("max", &cap_max));
    row_one.append(&field("Price min", &price_min));
    row_one.append(&field("max", &price_max));
    row_one.append(&field("Volume min", &volume_min));
    filters.append(&row_one);

    let row_two = gtk4::Box::new(Orientation::Horizontal, 14);
    row_two.append(&field("Change min", &change_min));
    row_two.append(&field("max", &change_max));
    row_two.append(&field("P/E max", &pe_max));
    row_two.append(&field("Yield min", &yield_min));
    row_two.append(&field("RSI min", &rsi_min));
    row_two.append(&field("max", &rsi_max));
    filters.append(&row_two);
    let filter_scroll = scroll_window();
    crate::gui::scroll_motion::probe(&filter_scroll, "screener-filters");
    filter_scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Never);
    filter_scroll.set_min_content_width(0);
    filter_scroll.set_min_content_height(0);
    filter_scroll.set_child(Some(&filters));
    body.append(&filter_scroll);

    let sector_dd = crate::gui::widgets::custom_drop_down(&SECTORS);
    sector_dd.set_valign(gtk4::Align::Center);
    let sort_labels = SORT_FIELDS
        .iter()
        .map(|(_, label)| *label)
        .collect::<Vec<_>>();
    let sort_dd = crate::gui::widgets::custom_drop_down(&sort_labels);
    sort_dd.set_valign(gtk4::Align::Center);
    let order_toggle = crate::gui::widgets::direction_toggle(true);
    order_toggle.set_valign(gtk4::Align::Center);
    let trend_dd = crate::gui::widgets::custom_drop_down(&TRENDS);
    trend_dd.set_valign(gtk4::Align::Center);

    let controls = gtk4::Box::new(Orientation::Horizontal, 8);
    let sector_box = gtk4::Box::new(Orientation::Horizontal, 6);
    let sector_label = Label::new(Some("Sector"));
    sector_label.add_css_class("settings-row-detail");
    sector_box.append(&sector_label);
    sector_box.append(&sector_dd);
    controls.append(&sector_box);
    let trend_box = gtk4::Box::new(Orientation::Horizontal, 6);
    let trend_label = Label::new(Some("Trend"));
    trend_label.add_css_class("settings-row-detail");
    trend_box.append(&trend_label);
    trend_box.append(&trend_dd);
    controls.append(&trend_box);
    controls.append(&sort_dd);
    controls.append(&order_toggle);

    let screen_button = Button::with_label("Screen");
    screen_button.add_css_class("suggested-action");
    let reset_button = Button::with_label("Reset");
    controls.append(&screen_button);
    controls.append(&reset_button);
    let spacer = gtk4::Box::new(Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    controls.append(&spacer);
    body.append(&controls);

    let saved = screener_saved::build();
    body.append(&screener_saved::row(&saved));

    let status = Label::new(Some(
        "Filters are optional. Ranges can use 10B, 500M, or 1.5e9.",
    ));
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    let table = ScreenerTable::new(activation);
    body.append(table.widget());
    let paging = gtk4::Box::new(Orientation::Horizontal, 8);
    let prev_button = Button::with_label("Previous");
    let next_button = Button::with_label("Next");
    let page_label = Label::new(None);
    page_label.add_css_class("settings-row-detail");
    page_label.set_hexpand(true);
    page_label.set_xalign(0.0);
    // Webull has no page cursor, so a larger limit is its only way to load more.
    let limit_label = Label::new(Some("Rows"));
    limit_label.add_css_class("settings-row-detail");
    let limit_entry = Entry::new();
    limit_entry.set_width_chars(5);
    limit_entry.set_placeholder_text(Some("100"));
    paging.append(&prev_button);
    paging.append(&limit_label);
    paging.append(&limit_entry);
    paging.append(&page_label);
    paging.append(&next_button);
    body.append(&paging);

    // The histogram leaves its own filter out of its buckets, so the choice is
    // explicit.
    let (distribution_panel, distribution_dd, distribution) =
        screener_view::distribution_controls(state.borrow().markets.screener.distribution_filter);
    body.append(&distribution_panel);

    let page_offset = Rc::new(StdCell::new(0usize));

    let current_query: Rc<dyn Fn() -> Result<ScreenQuery, String>> = Rc::new({
        let cap_min = cap_min.clone();
        let cap_max = cap_max.clone();
        let price_min = price_min.clone();
        let price_max = price_max.clone();
        let volume_min = volume_min.clone();
        let change_min = change_min.clone();
        let change_max = change_max.clone();
        let pe_max = pe_max.clone();
        let yield_min = yield_min.clone();
        let rsi_min = rsi_min.clone();
        let rsi_max = rsi_max.clone();
        let state = state.clone();
        let sector_dd = sector_dd.clone();
        let sort_dd = sort_dd.clone();
        let order_toggle = order_toggle.clone();
        let trend_dd = trend_dd.clone();
        let page_offset = page_offset.clone();
        let limit_entry = limit_entry.clone();
        move || {
            let sector = SECTORS
                .get(sector_dd.selected() as usize)
                .copied()
                .unwrap_or("Any sector");
            let (sort_field, _) = SORT_FIELDS
                .get(sort_dd.selected() as usize)
                .copied()
                .unwrap_or(SORT_FIELDS[0]);
            let input = ScreenInput {
                min_cap: parse_field(&cap_min, "Market cap min")?,
                max_cap: parse_field(&cap_max, "Market cap max")?,
                min_price: parse_field(&price_min, "Price min")?,
                max_price: parse_field(&price_max, "Price max")?,
                min_volume: parse_field(&volume_min, "Volume min")?,
                min_change: parse_field(&change_min, "Change min")?,
                max_change: parse_field(&change_max, "Change max")?,
                max_pe: parse_field(&pe_max, "P/E max")?,
                min_yield: parse_field(&yield_min, "Yield min")?,
                min_rsi: parse_field(&rsi_min, "RSI min")?,
                max_rsi: parse_field(&rsi_max, "RSI max")?,
                sector: Some(sector.to_string()),
                sort: ScreenSort {
                    field: sort_field,
                    descending: order_toggle.is_active(),
                },
                limit: {
                    let provider = state.borrow().markets.screener.provider;
                    let text = limit_entry.text();
                    let trimmed = text.trim();
                    if provider != ScreenProvider::Webull || trimmed.is_empty() {
                        // Other providers page in fixed windows; Webull's empty
                        // field means its default.
                        PAGE_SIZE
                    } else {
                        trimmed
                            .parse::<usize>()
                            .ok()
                            .filter(|limit| (1..=MAX_SCREEN_LIMIT).contains(limit))
                            .ok_or_else(|| {
                                format!("Rows must be a number between 1 and {MAX_SCREEN_LIMIT}")
                            })?
                    }
                },
                offset: page_offset.get(),
            };
            let mut query = build_query(&input);
            if state.borrow().markets.screener.provider == ScreenProvider::Local {
                match trend_dd.selected() {
                    1 => query
                        .filters
                        .push(greater_filter(ScreenField::PriceVsSma50)),
                    2 => query
                        .filters
                        .push(greater_filter(ScreenField::PriceVsSma200)),
                    3 => query.filters.extend([
                        greater_filter(ScreenField::PriceVsSma50),
                        greater_filter(ScreenField::PriceVsSma200),
                    ]),
                    4 => query
                        .filters
                        .push(greater_filter(ScreenField::MacdHistogram)),
                    5 => query
                        .filters
                        .push(greater_filter(ScreenField::Sma50VsSma200)),
                    6 => query.filters.push(greater_filter(ScreenField::MacdCrossUp)),
                    _ => {}
                }
            }
            Ok(query)
        }
    });

    let populate: Rc<dyn Fn(&ScreenQuery)> = Rc::new({
        let cap_min = cap_min.clone();
        let cap_max = cap_max.clone();
        let price_min = price_min.clone();
        let price_max = price_max.clone();
        let volume_min = volume_min.clone();
        let change_min = change_min.clone();
        let change_max = change_max.clone();
        let pe_max = pe_max.clone();
        let yield_min = yield_min.clone();
        let rsi_min = rsi_min.clone();
        let rsi_max = rsi_max.clone();
        let sector_dd = sector_dd.clone();
        let sort_dd = sort_dd.clone();
        let order_toggle = order_toggle.clone();
        let trend_dd = trend_dd.clone();
        let page_offset = page_offset.clone();
        let limit_entry = limit_entry.clone();
        move |query: &ScreenQuery| {
            trend_dd.set_selected(0);
            for entry in [
                &cap_min,
                &cap_max,
                &price_min,
                &price_max,
                &volume_min,
                &change_min,
                &change_max,
                &pe_max,
                &yield_min,
                &rsi_min,
                &rsi_max,
            ] {
                entry.set_text("");
            }
            let mut above50 = false;
            let mut above200 = false;
            let mut macd_positive = false;
            for filter in &query.filters {
                if filter.op == FilterOp::Greater {
                    if let ScreenValue::Number(value) = &filter.value {
                        if value.abs() < f64::EPSILON {
                            match filter.field {
                                ScreenField::PriceVsSma50 => above50 = true,
                                ScreenField::PriceVsSma200 => above200 = true,
                                ScreenField::MacdHistogram => macd_positive = true,
                                _ => {}
                            }
                        }
                    }
                }
                let number = match &filter.value {
                    ScreenValue::Number(value) => Some(*value),
                    ScreenValue::Range([low, high]) => {
                        apply_bounds(
                            filter.field,
                            *low,
                            *high,
                            &cap_min,
                            &cap_max,
                            &price_min,
                            &price_max,
                            &change_min,
                            &change_max,
                            &rsi_min,
                            &rsi_max,
                        );
                        None
                    }
                    ScreenValue::Text(_) => None,
                };
                if let Some(value) = number {
                    match (filter.field, filter.op) {
                        (ScreenField::MarketCap, FilterOp::Greater) => {
                            set_entry(&cap_min, format_amount(Some(value)))
                        }
                        (ScreenField::MarketCap, FilterOp::Less) => {
                            set_entry(&cap_max, format_amount(Some(value)))
                        }
                        (ScreenField::Price, FilterOp::Greater) => {
                            set_entry(&price_min, format!("{value}"))
                        }
                        (ScreenField::Price, FilterOp::Less) => {
                            set_entry(&price_max, format!("{value}"))
                        }
                        (ScreenField::Change, FilterOp::Greater) => {
                            set_entry(&change_min, format!("{value}"))
                        }
                        (ScreenField::Change, FilterOp::Less) => {
                            set_entry(&change_max, format!("{value}"))
                        }
                        (ScreenField::Volume, FilterOp::Greater) => {
                            set_entry(&volume_min, format_amount(Some(value)))
                        }
                        (ScreenField::Pe, FilterOp::Less) => set_entry(&pe_max, format!("{value}")),
                        (ScreenField::DividendYield, FilterOp::Greater) => {
                            set_entry(&yield_min, format!("{value}"))
                        }
                        (ScreenField::Rsi, FilterOp::Greater) => {
                            set_entry(&rsi_min, format!("{value}"))
                        }
                        (ScreenField::Rsi, FilterOp::Less) => {
                            set_entry(&rsi_max, format!("{value}"))
                        }
                        _ => {}
                    }
                }
                if filter.field == ScreenField::Sector {
                    if let ScreenValue::Text(value) = &filter.value {
                        if let Some(index) = SECTORS
                            .iter()
                            .position(|sector| sector.eq_ignore_ascii_case(value))
                        {
                            sector_dd.set_selected(index as u32);
                        }
                    }
                }
            }
            let trend = if above50 && above200 {
                3
            } else if above50 {
                1
            } else if above200 {
                2
            } else if macd_positive {
                4
            } else {
                0
            };
            trend_dd.set_selected(trend);
            if let Some(index) = SORT_FIELDS
                .iter()
                .position(|(field, _)| *field == query.sort.field)
            {
                sort_dd.set_selected(index as u32);
            }
            crate::gui::widgets::set_direction_toggle(&order_toggle, query.sort.descending);
            // A saved Webull screen keeps its row limit; other providers use the
            // fixed page size and leave the field empty.
            if query.limit == PAGE_SIZE {
                limit_entry.set_text("");
            } else {
                set_entry(&limit_entry, format!("{}", query.limit));
            }
            page_offset.set(query.offset);
        }
    });

    let apply_provider: Rc<dyn Fn(ScreenProvider)> = Rc::new({
        let state = state.clone();
        let cap_min = cap_min.clone();
        let cap_max = cap_max.clone();
        let pe_max = pe_max.clone();
        let yield_min = yield_min.clone();
        let sector_dd = sector_dd.clone();
        let sort_dd = sort_dd.clone();
        let trend_dd = trend_dd.clone();
        let provider_note = provider_note.clone();
        let warning = warning.clone();
        let order_toggle = order_toggle.clone();
        let limit_entry = limit_entry.clone();
        let distribution_panel = distribution_panel.clone();
        let distribution_dd = distribution_dd.clone();
        move |provider| {
            screener_provider::apply(
                &state,
                provider,
                &cap_min,
                &cap_max,
                &pe_max,
                &yield_min,
                &sector_dd,
                &sort_dd,
                &trend_dd,
                &order_toggle,
                &limit_entry,
                &distribution_panel,
                &distribution_dd,
                &provider_note,
                &warning,
            );
        }
    });

    let run_screen: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let options = options.clone();
        let current_query = current_query.clone();
        let status = status.clone();
        move || match current_query() {
            Ok(query) => {
                status.set_text("Scanning…");
                screener::run(&state, &options, query);
            }
            Err(error) => status.set_text(&error),
        }
    });

    {
        let state = state.clone();
        distribution_dd.connect_selected_notify(move |dropdown| {
            let filter = match dropdown.selected() {
                0 => alpa_webull::ScreenerFilter::Price,
                2 => alpa_webull::ScreenerFilter::Volume,
                _ => alpa_webull::ScreenerFilter::MarketValue,
            };
            let query = {
                let screener = &state.borrow().markets.screener;
                if screener.distribution_filter == filter
                    || screener.provider != ScreenProvider::Webull
                {
                    return;
                }
                screener.query.clone()
            };
            state.borrow_mut().markets.screener.distribution_filter = filter;
            // Only the buckets change, so the rows on screen stay and one small
            // request replaces the histogram.
            screener::run_distribution(&state, query, filter);
        });
    }

    let render: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let apply_provider = apply_provider.clone();
        let table = table.clone();
        let status = status.clone();
        let page_label = page_label.clone();
        let prev_button = prev_button.clone();
        let next_button = next_button.clone();
        let page_offset = page_offset.clone();
        move || {
            let (provider, fundamentals_on) = {
                let state = state.borrow();
                (
                    state.markets.screener.provider,
                    state.settings.local_fundamentals.is_enabled(),
                )
            };
            apply_provider(provider);
            let (result, loading, error, updated, universe, notice, distribution_view) = {
                let screener = &state.borrow().markets.screener;
                (
                    screener.result.clone(),
                    screener.loading,
                    screener.error.clone(),
                    screener.updated,
                    screener.universe,
                    screener.notice.clone(),
                    screener.distribution.clone(),
                )
            };
            distribution.set_text(
                &distribution_view
                    .as_ref()
                    .map(crate::gui::screener_view::distribution_text)
                    .unwrap_or_default(),
            );
            let total = result.as_ref().map(|result| result.total).unwrap_or(0);
            let row_provider = result
                .as_ref()
                .map(|result| result.provider)
                .unwrap_or(provider);
            let offset = page_offset.get();
            if loading {
                status.set_text("Scanning…");
            } else if let Some(error) = error {
                status.set_text(&format!("Scan failed: {error}"));
            } else if let Some(updated) = updated {
                let mut text = format!(
                    "Updated {} ET · {}",
                    updated
                        .with_timezone(&chrono_tz::America::New_York)
                        .format("%H:%M"),
                    provider.label()
                );
                match (provider, universe) {
                    (ScreenProvider::Local, Some(universe)) => {
                        text.push_str(&format!(" · {universe} symbols"));
                    }
                    // Webull's number is the provider's match count, not the
                    // rows loaded.
                    (ScreenProvider::Webull, Some(total)) => {
                        text.push_str(&format!(" · {total} matches"));
                    }
                    _ => {}
                }
                if let Some(notice) = notice {
                    text.push_str(&format!(" · {notice}"));
                }
                status.set_text(&text);
            } else {
                status.set_text("No scan yet.");
            }
            // The guest route has no page cursor: there is no next page, and
            // a larger limit is the only way to load more rows.
            let paged = provider != ScreenProvider::Webull;
            prev_button.set_sensitive(paged && !loading && offset > 0);
            next_button.set_sensitive(paged && !loading && offset + PAGE_SIZE < total);
            let rows = result.map(|result| result.rows).unwrap_or_default();
            page_label.set_text(&if rows.is_empty() {
                String::new()
            } else if provider == ScreenProvider::Webull {
                format!("{}–{} of {total} · top rows, no paging", 1, rows.len())
            } else {
                format!("{}–{} of {total}", offset + 1, offset + rows.len())
            });
            let empty = if loading {
                "Scanning the market…"
            } else {
                "No companies match these filters yet."
            };
            table.set_results(row_provider, fundamentals_on, rows, empty);
        }
    });

    screener::set_refresh(Some(render.clone()));

    {
        let page_offset = page_offset.clone();
        let run_screen = run_screen.clone();
        screen_button.connect_clicked(move |_| {
            page_offset.set(0);
            run_screen();
        });
    }
    {
        let state = state.clone();
        let cap_min = cap_min.clone();
        let cap_max = cap_max.clone();
        let price_min = price_min.clone();
        let price_max = price_max.clone();
        let volume_min = volume_min.clone();
        let change_min = change_min.clone();
        let change_max = change_max.clone();
        let pe_max = pe_max.clone();
        let yield_min = yield_min.clone();
        let rsi_min = rsi_min.clone();
        let rsi_max = rsi_max.clone();
        let sector_dd = sector_dd.clone();
        let sort_dd = sort_dd.clone();
        let order_toggle = order_toggle.clone();
        let trend_dd = trend_dd.clone();
        let page_offset = page_offset.clone();
        let run_screen = run_screen.clone();
        reset_button.connect_clicked(move |_| {
            for entry in [
                &cap_min,
                &cap_max,
                &price_min,
                &price_max,
                &volume_min,
                &change_min,
                &change_max,
                &pe_max,
                &yield_min,
                &rsi_min,
                &rsi_max,
            ] {
                entry.set_text("");
            }
            sector_dd.set_selected(0);
            trend_dd.set_selected(0);
            let sort_index = if state.borrow().markets.screener.provider == ScreenProvider::Local {
                SORT_FIELDS
                    .iter()
                    .position(|(field, _)| *field == ScreenField::Volume)
                    .unwrap_or(0)
            } else {
                0
            };
            sort_dd.set_selected(sort_index as u32);
            crate::gui::widgets::set_direction_toggle(&order_toggle, true);
            page_offset.set(0);
            run_screen();
        });
    }
    {
        let page_offset = page_offset.clone();
        let run_screen = run_screen.clone();
        prev_button.connect_clicked(move |_| {
            page_offset.set(page_offset.get().saturating_sub(PAGE_SIZE));
            run_screen();
        });
    }
    {
        let page_offset = page_offset.clone();
        let run_screen = run_screen.clone();
        next_button.connect_clicked(move |_| {
            page_offset.set(page_offset.get() + PAGE_SIZE);
            run_screen();
        });
    }

    screener_saved::wire(
        saved,
        state,
        options,
        &provider_dd,
        current_query.clone(),
        &status,
        apply_provider.clone(),
        populate.clone(),
        providers.clone(),
    );
    {
        let state = state.clone();
        let options = options.clone();
        let status = status.clone();
        let apply_provider = apply_provider.clone();
        let run_screen = run_screen.clone();
        provider_dd.connect_selected_notify(move |dropdown| {
            let Some(provider) = providers.get(dropdown.selected() as usize).copied() else {
                return;
            };
            if state.borrow().markets.screener.provider == provider {
                return;
            }
            state.borrow_mut().markets.screener.provider = provider;
            apply_provider(provider);
            persist(&options, &state);
            status.set_text(&format!("Switched to {}.", provider.label()));
            run_screen();
        });
    }
    {
        let state = state.clone();
        let status = status.clone();
        let sort_for_reset = sort_dd.clone();
        sort_dd.connect_selected_notify(move |dropdown| {
            if state.borrow().markets.screener.provider != ScreenProvider::Local {
                return;
            }
            let Some((field, _)) = SORT_FIELDS.get(dropdown.selected() as usize) else {
                return;
            };
            if is_fundamental_sort(*field)
                && !state.borrow().settings.local_fundamentals.is_enabled()
            {
                if let Some(index) = SORT_FIELDS
                    .iter()
                    .position(|(candidate, _)| *candidate == ScreenField::Volume)
                {
                    status.set_text("Local scans cannot sort by fundamentals; using volume.");
                    sort_for_reset.set_selected(index as u32);
                }
            }
        });
    }

    // The controls start in the state the current provider allows.
    apply_provider(state.borrow().markets.screener.provider);
    render();
    let has_result = state.borrow().markets.screener.result.is_some();
    if !has_result {
        run_screen();
    }
    let page_scroll = scroll_window();
    crate::gui::scroll_motion::probe(&page_scroll, "screener-page");
    page_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    page_scroll.set_min_content_width(0);
    page_scroll.set_min_content_height(0);
    page_scroll.set_hexpand(true);
    page_scroll.set_vexpand(true);
    page_scroll.set_child(Some(&body));
    let page = gtk4::Box::new(Orientation::Vertical, 0);
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.append(&page_scroll);
    page
}
