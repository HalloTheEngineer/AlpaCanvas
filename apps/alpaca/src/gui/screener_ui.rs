//! Stock screener dialog.

use super::screener;
use super::screener_saved;
use super::screener_view::{
    self, apply_bounds, field, header_cells, parse_field, set_entry, SECTORS, SORT_FIELDS, TRENDS,
};
use super::search::SearchActivation;
use super::tables::{table_grid, table_page};
use super::*;
use alpa_domain::{
    build_query, format_amount, FilterOp, ScreenField, ScreenFilter, ScreenInput, ScreenProvider,
    ScreenQuery, ScreenSort, ScreenValue,
};
use gtk4::prelude::*;
use gtk4::Entry;

const PAGE_SIZE: usize = 100;

/// Fields a local scan can only answer with an opt-in fundamentals source.
fn is_fundamental_sort(field: ScreenField) -> bool {
    matches!(
        field,
        ScreenField::MarketCap | ScreenField::Pe | ScreenField::DividendYield | ScreenField::Sector
    )
}

fn greater_filter(field: ScreenField) -> ScreenFilter {
    ScreenFilter {
        field,
        op: FilterOp::Greater,
        value: ScreenValue::number(0.0),
    }
}

thread_local! {
    static OPEN: RefCell<Option<gtk4::Window>> = const { RefCell::new(None) };
}

pub(crate) fn open(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    activation: &SearchActivation,
    options: &ResolveOptions,
) {
    let existing = OPEN.with(|slot| slot.borrow().clone());
    if let Some(window) = existing {
        window.present();
        return;
    }
    // The local table has up to 20 columns, so give it more room than the
    // other dialogs; it still scrolls horizontally on narrow screens.
    let frame = chrome::dialog(parent, "Stock screener", 1380, 780, true, true, true);
    let dialog = frame.window.clone();
    OPEN.with(|slot| *slot.borrow_mut() = Some(dialog.clone().upcast::<gtk4::Window>()));

    let body = gtk4::Box::new(Orientation::Vertical, 9);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    frame.content.append(&body);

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

    let provider_dd = DropDown::from_strings(&[
        ScreenProvider::TradingView.label(),
        ScreenProvider::Local.label(),
    ]);
    provider_dd.set_valign(gtk4::Align::Center);
    provider_dd.set_selected(
        if state.borrow().screener.provider == ScreenProvider::Local {
            1
        } else {
            0
        },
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
    body.append(&filters);

    let sector_dd = DropDown::from_strings(&SECTORS);
    sector_dd.set_valign(gtk4::Align::Center);
    let sort_labels = SORT_FIELDS
        .iter()
        .map(|(_, label)| *label)
        .collect::<Vec<_>>();
    let sort_dd = DropDown::from_strings(&sort_labels);
    sort_dd.set_valign(gtk4::Align::Center);
    let order_dd = DropDown::from_strings(&["Descending", "Ascending"]);
    order_dd.set_valign(gtk4::Align::Center);
    let trend_dd = DropDown::from_strings(&TRENDS);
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
    controls.append(&order_dd);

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
    let saved_row = gtk4::Box::new(Orientation::Horizontal, 8);
    saved_row.append(&saved.dropdown);
    saved_row.append(&saved.name);
    saved_row.append(&saved.save);
    saved_row.append(&saved.delete);
    body.append(&saved_row);

    let status = Label::new(Some(
        "Filters are optional. Ranges can use 10B, 500M, or 1.5e9.",
    ));
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    let (page, list, container) = table_page(&header_cells(
        state.borrow().screener.provider,
        state.borrow().local_fundamentals.is_enabled(),
    ));
    body.append(&page);
    let set_header: Rc<dyn Fn(ScreenProvider)> = Rc::new({
        let container = container.clone();
        let state = state.clone();
        move |provider| {
            if let Some(header) = container.first_child() {
                container.remove(&header);
            }
            let fundamentals = state.borrow().local_fundamentals.is_enabled();
            let header = table_grid(&header_cells(provider, fundamentals), true);
            header.add_css_class("table-header");
            container.prepend(&header);
        }
    });

    let paging = gtk4::Box::new(Orientation::Horizontal, 8);
    let prev_button = Button::with_label("Previous");
    let next_button = Button::with_label("Next");
    let page_label = Label::new(None);
    page_label.add_css_class("settings-row-detail");
    page_label.set_hexpand(true);
    page_label.set_xalign(0.0);
    paging.append(&prev_button);
    paging.append(&page_label);
    paging.append(&next_button);
    body.append(&paging);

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
        let order_dd = order_dd.clone();
        let trend_dd = trend_dd.clone();
        let page_offset = page_offset.clone();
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
                    descending: order_dd.selected() == 0,
                },
                limit: PAGE_SIZE,
                offset: page_offset.get(),
            };
            let mut query = build_query(&input);
            if state.borrow().screener.provider == ScreenProvider::Local {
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
        let order_dd = order_dd.clone();
        let trend_dd = trend_dd.clone();
        let page_offset = page_offset.clone();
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
            order_dd.set_selected(if query.sort.descending { 0 } else { 1 });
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
        let set_header = set_header.clone();
        move |provider: ScreenProvider| {
            if state
                .borrow()
                .screener
                .result
                .as_ref()
                .is_some_and(|result| result.provider != provider)
            {
                state.borrow_mut().screener.result = None;
            }
            set_header(provider);
            let local = provider == ScreenProvider::Local;
            let fundamentals_source = state.borrow().local_fundamentals;
            let local_fundamentals = fundamentals_source.is_enabled();
            let fundamentals = !local || local_fundamentals;
            trend_dd.set_sensitive(local);
            if !local {
                trend_dd.set_selected(0);
            }
            for entry in [&cap_min, &cap_max, &pe_max, &yield_min] {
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
            let unsupported = sort_field.is_some_and(|field| {
                if !local {
                    field.is_local_only()
                } else {
                    !fundamentals && is_fundamental_sort(field)
                }
            });
            if unsupported {
                if let Some(index) = SORT_FIELDS
                    .iter()
                    .position(|(field, _)| *field == ScreenField::Volume)
                {
                    sort_dd.set_selected(index as u32);
                }
            }
            provider_note.set_text(match (local, fundamentals_source) {
                (true, alpa_domain::FundamentalsSource::Finnhub) => screener_view::FINNHUB_NOTE,
                (true, source) if source.is_enabled() => screener_view::LOCAL_FUNDAMENTALS_NOTE,
                (true, _) => screener_view::LOCAL_NOTE,
                (false, _) => screener_view::TRADINGVIEW_NOTE,
            });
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

    let render: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let list = list.clone();
        let status = status.clone();
        let page_label = page_label.clone();
        let prev_button = prev_button.clone();
        let next_button = next_button.clone();
        let page_offset = page_offset.clone();
        move || {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let fundamentals_on = state.borrow().local_fundamentals.is_enabled();
            let (result, loading, error, updated, provider, universe, notice) = {
                let screener = &state.borrow().screener;
                (
                    screener.result.clone(),
                    screener.loading,
                    screener.error.clone(),
                    screener.updated,
                    screener.provider,
                    screener.universe,
                    screener.notice.clone(),
                )
            };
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
                if provider == ScreenProvider::Local {
                    if let Some(universe) = universe {
                        text.push_str(&format!(" · {universe} symbols"));
                    }
                }
                if let Some(notice) = notice {
                    text.push_str(&format!(" · {notice}"));
                }
                status.set_text(&text);
            } else {
                status.set_text("No scan yet.");
            }
            prev_button.set_sensitive(!loading && offset > 0);
            next_button.set_sensitive(!loading && offset + PAGE_SIZE < total);
            let rows = result.map(|result| result.rows).unwrap_or_default();
            page_label.set_text(&if rows.is_empty() {
                String::new()
            } else {
                format!("{}–{} of {total}", offset + 1, offset + rows.len())
            });
            if rows.is_empty() {
                add_empty_row(
                    &list,
                    if loading {
                        "Scanning the market…"
                    } else {
                        "No companies match these filters yet."
                    },
                );
                return;
            }
            for (index, row) in rows.into_iter().enumerate() {
                let chartable = row.chartable();
                let cells = screener_view::row_cells(&row, row_provider, fundamentals_on);
                let list_row = ListBoxRow::new();
                list_row.set_widget_name(&row.symbol);
                list_row.set_activatable(chartable);
                list_row.add_css_class("data-row");
                list_row.add_css_class(if index % 2 == 0 {
                    "data-row-even"
                } else {
                    "data-row-odd"
                });
                list_row.set_child(Some(&table_grid(&cells, false)));
                list.append(&list_row);
            }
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
        let order_dd = order_dd.clone();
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
            let sort_index = if state.borrow().screener.provider == ScreenProvider::Local {
                SORT_FIELDS
                    .iter()
                    .position(|(field, _)| *field == ScreenField::Volume)
                    .unwrap_or(0)
            } else {
                0
            };
            sort_dd.set_selected(sort_index as u32);
            order_dd.set_selected(0);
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
    );
    {
        let state = state.clone();
        let options = options.clone();
        let status = status.clone();
        let apply_provider = apply_provider.clone();
        let run_screen = run_screen.clone();
        provider_dd.connect_selected_notify(move |dropdown| {
            let provider = if dropdown.selected() == 1 {
                ScreenProvider::Local
            } else {
                ScreenProvider::TradingView
            };
            if state.borrow().screener.provider == provider {
                return;
            }
            state.borrow_mut().screener.provider = provider;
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
            if state.borrow().screener.provider != ScreenProvider::Local {
                return;
            }
            let Some((field, _)) = SORT_FIELDS.get(dropdown.selected() as usize) else {
                return;
            };
            if is_fundamental_sort(*field) && !state.borrow().local_fundamentals.is_enabled() {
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
    {
        let activation = activation.clone();
        let dialog = dialog.clone();
        list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            let plain = symbol.rsplit(':').next().unwrap_or(&symbol).to_string();
            if plain.is_empty() {
                return;
            }
            activation.activate(&plain);
            dialog.close();
        });
    }

    dialog.connect_destroy(|_| {
        screener::set_refresh(None);
        OPEN.with(|slot| *slot.borrow_mut() = None);
    });
    apply_provider(state.borrow().screener.provider);
    render();
    let has_result = state.borrow().screener.result.is_some();
    if !has_result {
        run_screen();
    }
    dialog.present();
}

/// Attach the top-bar screener button to the shared chart activation.
pub(crate) fn wire(button: &Button, ctx: &WatchCtx) {
    let activation = SearchActivation {
        state: ctx.state.clone(),
        symbol_label: ctx.symbol_label.clone(),
        chart: ctx.chart.clone(),
        ensure_chart: ctx.ensure_chart.clone(),
        watches: ctx.watches.clone(),
        rows: ctx.rows.clone(),
        options: ctx.options.clone(),
    };
    dev_actions::register_screener(activation.clone());
    let state = ctx.state.clone();
    let options = ctx.options.clone();
    let window = ctx.window.clone();
    let button = button.clone();
    button.connect_clicked(move |_| {
        open(&window, &state, &activation, &options);
    });
}
