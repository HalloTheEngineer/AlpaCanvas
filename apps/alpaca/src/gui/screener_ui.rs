//! Stock screener dialog.

use super::screener;
use super::search::SearchActivation;
use super::tables::{table_grid, table_page, Cell};
use super::*;
use alpa_domain::{
    build_query, format_amount, format_number, format_percent, format_price, parse_amount,
    FilterOp, ScreenField, ScreenInput, ScreenQuery, ScreenSort, ScreenValue,
};
use gtk4::prelude::*;
use gtk4::{Entry, Expression, StringList};

const PAGE_SIZE: usize = 100;

thread_local! {
    static OPEN: RefCell<Option<gtk4::Window>> = const { RefCell::new(None) };
}

const SECTORS: [&str; 21] = [
    "Any sector",
    "Commercial Services",
    "Communications",
    "Consumer Durables",
    "Consumer Non-Durables",
    "Consumer Services",
    "Distribution Services",
    "Electronic Technology",
    "Energy Minerals",
    "Finance",
    "Health Services",
    "Health Technology",
    "Industrial Services",
    "Miscellaneous",
    "Non-Energy Minerals",
    "Process Industries",
    "Producer Manufacturing",
    "Retail Trade",
    "Technology Services",
    "Transportation",
    "Utilities",
];

const SORT_FIELDS: [(ScreenField, &str); 8] = [
    (ScreenField::MarketCap, "Market cap"),
    (ScreenField::Price, "Price"),
    (ScreenField::Change, "Change %"),
    (ScreenField::Volume, "Volume"),
    (ScreenField::Pe, "P/E"),
    (ScreenField::Rsi, "RSI"),
    (ScreenField::DividendYield, "Dividend yield"),
    (ScreenField::Symbol, "Symbol"),
];

fn field(label: &str, entry: &Entry) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 5);
    let name = Label::new(Some(label));
    name.add_css_class("settings-row-detail");
    name.set_xalign(0.0);
    name.set_width_chars(10);
    entry.set_width_chars(7);
    entry.set_max_width_chars(9);
    row.append(&name);
    row.append(entry);
    row
}

fn parse_field(entry: &Entry, label: &str) -> Result<Option<f64>, String> {
    parse_amount(&entry.text()).map_err(|error| format!("{label}: {error}"))
}

fn header_cells() -> Vec<Cell> {
    vec![
        Cell::new("SYMBOL", 92, false),
        Cell::new("NAME", 180, false),
        Cell::new("PRICE", 76, true),
        Cell::new("CHG%", 70, true),
        Cell::new("VOLUME", 84, true),
        Cell::new("MKT CAP", 84, true),
        Cell::new("P/E", 56, true),
        Cell::new("RSI", 52, true),
        Cell::new("SECTOR", 148, false),
    ]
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
    let frame = chrome::dialog(parent, "Stock screener", 1060, 720, true, true, true);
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

    let controls = gtk4::Box::new(Orientation::Horizontal, 8);
    let sector_box = gtk4::Box::new(Orientation::Horizontal, 6);
    let sector_label = Label::new(Some("Sector"));
    sector_label.add_css_class("settings-row-detail");
    sector_box.append(&sector_label);
    sector_box.append(&sector_dd);
    controls.append(&sector_box);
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

    let saved_row = gtk4::Box::new(Orientation::Horizontal, 8);
    let saved_model = StringList::new(&["Saved screens"]);
    let saved_dd = DropDown::new(Some(saved_model.clone()), None::<Expression>);
    saved_dd.set_valign(gtk4::Align::Center);
    saved_dd.set_hexpand(true);
    let name_entry = Entry::new();
    name_entry.set_placeholder_text(Some("Screen name"));
    name_entry.set_width_chars(18);
    let save_button = Button::with_label("Save");
    let delete_button = Button::with_label("Delete");
    saved_row.append(&saved_dd);
    saved_row.append(&name_entry);
    saved_row.append(&save_button);
    saved_row.append(&delete_button);
    body.append(&saved_row);

    let status = Label::new(Some(
        "Filters are optional. Ranges can use 10B, 500M, or 1.5e9.",
    ));
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    let (page, list, _container) = table_page(&header_cells());
    body.append(&page);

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
        let sector_dd = sector_dd.clone();
        let sort_dd = sort_dd.clone();
        let order_dd = order_dd.clone();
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
            Ok(build_query(&input))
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
        let page_offset = page_offset.clone();
        move |query: &ScreenQuery| {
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
            for filter in &query.filters {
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

    let run_screen: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let current_query = current_query.clone();
        let status = status.clone();
        move || match current_query() {
            Ok(query) => {
                status.set_text("Scanning…");
                screener::run(&state, query);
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
            let (result, loading, error, updated) = {
                let screener = &state.borrow().screener;
                (
                    screener.result.clone(),
                    screener.loading,
                    screener.error.clone(),
                    screener.updated,
                )
            };
            let total = result.as_ref().map(|result| result.total).unwrap_or(0);
            let offset = page_offset.get();
            if loading {
                status.set_text("Scanning…");
            } else if let Some(error) = error {
                status.set_text(&format!("Scan failed: {error}"));
            } else if let Some(updated) = updated {
                status.set_text(&format!(
                    "Updated {} ET · unofficial TradingView scanner",
                    updated
                        .with_timezone(&chrono_tz::America::New_York)
                        .format("%H:%M")
                ));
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
                let color = if row.change.unwrap_or(0.0) >= 0.0 {
                    theme::up_hex()
                } else {
                    theme::down_hex()
                };
                let cells = vec![
                    Cell::symbol(row.plain_symbol(), 92),
                    Cell::new(
                        if row.name.is_empty() {
                            "—".to_string()
                        } else {
                            row.name.clone()
                        },
                        180,
                        false,
                    ),
                    Cell::new(format_price(row.price), 76, true),
                    Cell::colored(format_percent(row.change), 70, true, color),
                    Cell::new(format_amount(row.volume), 84, true),
                    Cell::new(format_amount(row.market_cap), 84, true),
                    Cell::new(format_number(row.pe), 56, true),
                    Cell::new(format_number(row.rsi), 52, true),
                    Cell::new(
                        if row.sector.is_empty() {
                            "—".to_string()
                        } else {
                            row.sector.clone()
                        },
                        148,
                        false,
                    ),
                ];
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
            sort_dd.set_selected(0);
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

    let rebuild_saved: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let model = saved_model.clone();
        let dropdown = saved_dd.clone();
        move || {
            while model.n_items() > 0 {
                model.remove(0);
            }
            model.append("Saved screens");
            for screen in &state.borrow().screens {
                model.append(&screen.name);
            }
            dropdown.set_selected(0);
        }
    });

    {
        let state = state.clone();
        let options = options.clone();
        let current_query = current_query.clone();
        let rebuild_saved = rebuild_saved.clone();
        let status = status.clone();
        let name_entry = name_entry.clone();
        save_button.connect_clicked(move |_| {
            let mut query = match current_query() {
                Ok(query) => query,
                Err(error) => {
                    status.set_text(&error);
                    return;
                }
            };
            query.offset = 0;
            match screener::save_screen(&state, &name_entry.text(), query) {
                Ok(()) => {
                    persist(&options, &state);
                    name_entry.set_text("");
                    rebuild_saved();
                    status.set_text("Screen saved.");
                }
                Err(error) => status.set_text(&error),
            }
        });
    }
    {
        let state = state.clone();
        let options = options.clone();
        let dropdown = saved_dd.clone();
        let rebuild_saved = rebuild_saved.clone();
        let status = status.clone();
        delete_button.connect_clicked(move |_| {
            let index = dropdown.selected() as usize;
            if index == 0 {
                return;
            }
            let name = state
                .borrow()
                .screens
                .get(index - 1)
                .map(|screen| screen.name.clone());
            if let Some(name) = name {
                screener::delete_screen(&state, &name);
                persist(&options, &state);
                rebuild_saved();
                status.set_text("Screen deleted.");
            }
        });
    }
    {
        let state = state.clone();
        let status = status.clone();
        let populate = populate.clone();
        saved_dd.connect_selected_notify(move |dropdown| {
            let index = dropdown.selected() as usize;
            if index == 0 {
                return;
            }
            let query = state
                .borrow()
                .screens
                .get(index - 1)
                .map(|screen| screen.query.clone());
            if let Some(query) = query {
                populate(&query);
                status.set_text("Loaded saved screen.");
                screener::run(&state, query);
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
    rebuild_saved();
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

fn set_entry(entry: &Entry, text: String) {
    entry.set_text(&text);
}

#[allow(clippy::too_many_arguments)]
fn apply_bounds(
    field: ScreenField,
    low: f64,
    high: f64,
    cap_min: &Entry,
    cap_max: &Entry,
    price_min: &Entry,
    price_max: &Entry,
    change_min: &Entry,
    change_max: &Entry,
    rsi_min: &Entry,
    rsi_max: &Entry,
) {
    let (min_entry, max_entry, is_amount) = match field {
        ScreenField::MarketCap => (cap_min, cap_max, true),
        ScreenField::Price => (price_min, price_max, false),
        ScreenField::Change => (change_min, change_max, false),
        ScreenField::Rsi => (rsi_min, rsi_max, false),
        _ => return,
    };
    if is_amount {
        set_entry(min_entry, format_amount(Some(low)));
        set_entry(max_entry, format_amount(Some(high)));
    } else {
        set_entry(min_entry, format!("{low}"));
        set_entry(max_entry, format!("{high}"));
    }
}
