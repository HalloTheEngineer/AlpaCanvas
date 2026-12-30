//! Watchlist sort controls, GTK list ordering, and developer test hooks.

use crate::gui::persist::persist;
use crate::gui::updates::{apply_watch_quote, flush_watch_quotes, WatchQuote};
use crate::gui::watchlist::WatchCtx;
use crate::gui::watchlist_motion;
use crate::gui::watchlist_order;
use crate::gui::watchlist_rows::watchlist_union;
use crate::gui::{AppState, WatchListUi};
use gtk4::pango;
use gtk4::prelude::*;
use gtk4::{DropDown, Label, ListBox, ListBoxRow, MenuButton, Orientation, ToggleButton};
use rust_decimal::Decimal;
use std::cell::{Cell as StdCell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use super::watch_sort::{compare, WatchSort, WatchSortField};
use super::watch_sort_data;
use chrono::Utc;

#[derive(Clone)]
pub(crate) struct WatchSortControls {
    pub(crate) button: MenuButton,
    field: DropDown,
    order: ToggleButton,
    status: Label,
    detail: Label,
    syncing: Rc<StdCell<bool>>,
}

type StatusCallback = Rc<dyn Fn() -> serde_json::Value>;
type SetCallback = Rc<dyn Fn(WatchSort)>;
type MoveCallback = Rc<dyn Fn(u64, &str, &str)>;
type QuoteCallback = Rc<dyn Fn(&str, Decimal, bool)>;
type PopoverCallback = Rc<dyn Fn(bool)>;
type SelectListCallback = Rc<dyn Fn(&str) -> bool>;

thread_local! {
    static DEV_STATUS: RefCell<Option<StatusCallback>> = const { RefCell::new(None) };
    static DEV_SET: RefCell<Option<SetCallback>> = const { RefCell::new(None) };
    static DEV_MOVE: RefCell<Option<MoveCallback>> = const { RefCell::new(None) };
    static DEV_QUOTE: RefCell<Option<QuoteCallback>> = const { RefCell::new(None) };
    static DEV_POPOVER: RefCell<Option<PopoverCallback>> = const { RefCell::new(None) };
    static DEV_SELECT_LIST: RefCell<Option<SelectListCallback>> = const { RefCell::new(None) };
}

pub(crate) fn build(state: &Rc<RefCell<AppState>>) -> WatchSortControls {
    let sort = state.borrow().watchlist.sort;
    let button = MenuButton::new();
    button.set_icon_name("emblem-system-symbolic");
    button.set_always_show_arrow(false);
    button.add_css_class("flat");
    button.add_css_class("watch-header-button");
    button.add_css_class("watch-sort-button");
    button.set_valign(gtk4::Align::Center);

    let labels = WatchSortField::ALL
        .iter()
        .map(|field| field.label())
        .collect::<Vec<_>>();
    let field = crate::gui::widgets::custom_drop_down(&labels);
    field.set_hexpand(true);
    field.set_valign(gtk4::Align::Center);
    field.set_tooltip_text(Some(
        "Sort every watchlist; manual symbol order is preserved",
    ));
    field.set_selected(
        WatchSortField::ALL
            .iter()
            .position(|candidate| *candidate == sort.field)
            .unwrap_or(0) as u32,
    );
    let order = crate::gui::widgets::direction_toggle(sort.descending);
    order.set_valign(gtk4::Align::Center);
    order.set_tooltip_text(Some("Toggle ASC/DESC; missing values always stay last"));
    order.set_sensitive(sort.field != WatchSortField::Manual);

    let title = Label::new(Some("Watchlist sorting"));
    title.add_css_class("watch-sort-title");
    title.set_xalign(0.0);
    let direction_label = Label::new(Some("Direction"));
    direction_label.add_css_class("watch-sort-label");
    direction_label.set_xalign(0.0);
    direction_label.set_hexpand(true);
    let direction_row = gtk4::Box::new(Orientation::Horizontal, 8);
    direction_row.append(&direction_label);
    direction_row.append(&order);

    let status = Label::new(None);
    status.add_css_class("watch-sort-status");
    status.set_xalign(0.0);
    status.set_valign(gtk4::Align::Start);
    crate::gui::ui_scale::size_request(&status, 14, -1);
    let detail = Label::new(None);
    detail.add_css_class("watch-sort-detail");
    detail.set_xalign(0.0);
    detail.set_hexpand(true);
    detail.set_wrap(true);
    detail.set_wrap_mode(pango::WrapMode::WordChar);
    detail.set_max_width_chars(34);
    let status_row = gtk4::Box::new(Orientation::Horizontal, 6);
    status_row.append(&status);
    status_row.append(&detail);

    let help = Label::new(Some(
        "Applies to every watchlist. Missing values always sort last.",
    ));
    help.add_css_class("watch-sort-help");
    help.set_xalign(0.0);
    help.set_wrap(true);
    help.set_wrap_mode(pango::WrapMode::WordChar);
    help.set_max_width_chars(38);

    let root = gtk4::Box::new(Orientation::Vertical, 8);
    root.add_css_class("watch-sort");
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    crate::gui::ui_scale::size_request(&root, 280, -1);
    root.append(&title);
    root.append(&field);
    root.append(&direction_row);
    root.append(&status_row);
    root.append(&help);

    let popover = gtk4::Popover::new();
    popover.add_css_class("watch-sort-popover");
    popover.set_position(gtk4::PositionType::Bottom);
    popover.set_halign(gtk4::Align::End);
    popover.set_child(Some(&root));
    button.set_popover(Some(&popover));

    let controls = WatchSortControls {
        button,
        field,
        order,
        status,
        detail,
        syncing: Rc::new(StdCell::new(false)),
    };
    controls.sync(&state.borrow());
    controls
}

impl WatchSortControls {
    pub(crate) fn sync(&self, state: &AppState) {
        if self.syncing.replace(true) {
            return;
        }
        let sort = state.watchlist.sort;
        self.field.set_selected(
            WatchSortField::ALL
                .iter()
                .position(|candidate| *candidate == sort.field)
                .unwrap_or(0) as u32,
        );
        crate::gui::widgets::set_direction_toggle(&self.order, sort.descending);
        self.order
            .set_sensitive(sort.field != WatchSortField::Manual);
        let (icon, summary, tooltip) = status_text(state);
        self.status.set_visible(sort.field.requires_metrics());
        self.status.set_text(icon);
        self.status.set_tooltip_text(Some(&tooltip));
        self.detail.set_text(&summary);
        self.detail.set_tooltip_text(Some(&tooltip));

        let mode = if sort.field == WatchSortField::Manual {
            sort.field.label().to_string()
        } else {
            let direction = if sort.descending { "DESC" } else { "ASC" };
            format!("{} · {direction}", sort.field.label())
        };
        self.button.set_tooltip_text(Some(&format!(
            "Watchlist sorting: {mode}
{summary}"
        )));
        if sort.field == WatchSortField::Manual {
            self.button.remove_css_class("watch-sort-active");
        } else {
            self.button.add_css_class("watch-sort-active");
        }
        self.syncing.set(false);
    }
}

fn status_text(state: &AppState) -> (&'static str, String, String) {
    let field = state.watchlist.sort.field;
    let label = field.label();
    if field == WatchSortField::Manual {
        return (
            "",
            "Saved order for each list".into(),
            "Manual order is saved independently for each watchlist. Drag a row to reorder.".into(),
        );
    }
    if field == WatchSortField::Symbol {
        return (
            "",
            "Symbol order across every list".into(),
            "Symbol sorting applies to every watchlist. Missing values always sort last.".into(),
        );
    }
    if field.uses_quotes() {
        return (
            "",
            "Live values shown in the rows".into(),
            format!(
                "{label} uses the same live quote and session values shown in the rows. Missing values sort last."
            ),
        );
    }
    let source = state.settings.market_data.as_str();
    if state.watchlist.metrics.loading {
        return (
            "…",
            format!("Loading {source} metrics…"),
            format!(
                "Loading {label} for {} watchlist symbols from {source}…",
                watchlist_union(&state.watchlist.lists).len()
            ),
        );
    }
    if let Some(error) = state.watchlist.metrics.error.as_deref() {
        return (
            "!",
            "Provider warning; available values are kept".into(),
            format!("{label}: {error}. Available values remain sorted; missing values stay last."),
        );
    }
    if let Some(updated) = state.watchlist.metrics.updated {
        let symbols = watchlist_union(&state.watchlist.lists);
        let available = symbols
            .iter()
            .filter(|symbol| {
                super::watch_sort::value(state, symbol, field, Utc::now())
                    .is_some_and(|value| value.is_finite())
            })
            .count();
        return (
            "✓",
            format!("{available} of {} values · {source}", symbols.len()),
            format!(
                "{label} updated {} UTC from {source}. {available} of {} symbols have values; missing values sort last.",
                updated.format("%H:%M:%S"),
                symbols.len()
            ),
        );
    }
    (
        "",
        "Metrics have not loaded yet".into(),
        format!("{label} metrics have not loaded yet."),
    )
}

pub(crate) fn wire(ctx: &WatchCtx) {
    {
        let ctx = ctx.clone();
        ctx.sort_controls
            .field
            .clone()
            .connect_selected_notify(move |_| {
                apply_controls(&ctx);
            });
    }
    {
        let ctx = ctx.clone();
        ctx.sort_controls.order.clone().connect_toggled(move |_| {
            apply_controls(&ctx);
        });
    }
    DEV_SET.with(|slot| {
        let ctx = ctx.clone();
        *slot.borrow_mut() = Some(Rc::new(move |sort| set_sort(&ctx, sort)));
    });
    DEV_SELECT_LIST.with(|slot| {
        let ctx = ctx.clone();
        *slot.borrow_mut() = Some(Rc::new(move |value| {
            let value = value.trim();
            let id = {
                let state = ctx.state.borrow();
                state
                    .watchlist
                    .lists
                    .iter()
                    .find(|list| list.name == value)
                    .map(|list| list.id)
                    .or_else(|| {
                        value
                            .parse::<usize>()
                            .ok()
                            .and_then(|index| state.watchlist.lists.get(index))
                            .map(|list| list.id)
                    })
            };
            if let Some(id) = id {
                ctx.select_list(id, true);
                true
            } else {
                false
            }
        }));
    });
    DEV_POPOVER.with(|slot| {
        let ctx = ctx.clone();
        *slot.borrow_mut() = Some(Rc::new(move |open| {
            if open {
                ctx.sort_controls.button.popup();
            } else {
                ctx.sort_controls.button.popdown();
            }
        }));
    });
    DEV_MOVE.with(|slot| {
        let ctx = ctx.clone();
        *slot.borrow_mut() = Some(Rc::new(move |id, from, to| ctx.move_row(id, from, to)));
    });
    DEV_QUOTE.with(|slot| {
        let ctx = ctx.clone();
        *slot.borrow_mut() = Some(Rc::new(move |symbol, price, flush| {
            apply_watch_quote(
                &ctx.state,
                symbol,
                WatchQuote {
                    price: Some(price),
                    extended: Some(price),
                    last_close: None,
                    prior_close: None,
                    last_close_date: None,
                    direct_change: None,
                },
            );
            if flush {
                flush_watch_quotes(&ctx.state, &ctx.rows, &ctx.watches);
            }
        }));
    });
    DEV_STATUS.with(|slot| {
        let ctx = ctx.clone();
        *slot.borrow_mut() = Some(Rc::new(move || status_json(&ctx)));
    });
}

fn apply_controls(ctx: &WatchCtx) {
    if ctx.sort_controls.syncing.get() {
        return;
    }
    let field = WatchSortField::ALL
        .get(ctx.sort_controls.field.selected() as usize)
        .copied()
        .unwrap_or_default();
    let sort = WatchSort {
        field,
        descending: ctx.sort_controls.order.is_active(),
    };
    set_sort(ctx, sort);
}

pub(crate) fn set_sort(ctx: &WatchCtx, sort: WatchSort) {
    set_sort_inner(ctx, sort, true);
}

pub(crate) fn set_sort_immediate(ctx: &WatchCtx, sort: WatchSort) {
    set_sort_inner(ctx, sort, false);
}

fn set_sort_inner(ctx: &WatchCtx, sort: WatchSort, animate: bool) {
    if ctx.state.borrow().watchlist.sort == sort {
        return;
    }
    let before = (animate && !ctx.dragging.get() && watchlist_motion::enabled(&ctx.state.borrow()))
        .then(|| watchlist_motion::capture(&ctx.watches));
    ctx.state.borrow_mut().watchlist.sort = sort;
    ctx.sort_controls.sync(&ctx.state.borrow());
    invalidate(&ctx.watches);
    persist(&ctx.options, &ctx.state);
    watch_sort_data::request(
        &ctx.state,
        &ctx.options,
        &ctx.watches,
        &ctx.sort_controls,
        false,
    );
    if let Some(before) = before {
        watchlist_motion::animate_sorted(&ctx.watches, before);
    }
}

pub(crate) fn install_sorter(list: &ListBox, state: &Rc<RefCell<AppState>>, list_id: u64) {
    let state = state.clone();
    list.set_sort_func(move |left, right| {
        let state = state.borrow();
        compare(
            &state,
            list_id,
            &left.widget_name(),
            &right.widget_name(),
            Utc::now(),
        )
        .into()
    });
}

pub(crate) fn invalidate(watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>) {
    for ui in watches.borrow().values() {
        watchlist_motion::cancel(&ui.list_box, &ui.motion);
        ui.list_box.invalidate_sort();
    }
}

pub(crate) fn dev_set(value: &str) -> bool {
    let (field, direction) = value
        .trim()
        .split_once(':')
        .map_or((value.trim(), ""), |(field, direction)| (field, direction));
    let Some(field) = WatchSortField::parse(field) else {
        return false;
    };
    let descending = match direction.trim().to_ascii_lowercase().as_str() {
        "" | "desc" | "descending" => true,
        "asc" | "ascending" => false,
        _ => return false,
    };
    let callback = DEV_SET.with(|slot| slot.borrow().clone());
    if let Some(callback) = callback {
        callback(WatchSort { field, descending });
        true
    } else {
        false
    }
}

pub(crate) fn dev_select_list(value: &str) -> bool {
    let callback = DEV_SELECT_LIST.with(|slot| slot.borrow().clone());
    callback.is_some_and(|callback| callback(value))
}

pub(crate) fn dev_popover(value: &str) -> bool {
    let open = match value.trim().to_ascii_lowercase().as_str() {
        "on" | "true" | "1" => true,
        "off" | "false" | "0" => false,
        _ => return false,
    };
    let callback = DEV_POPOVER.with(|slot| slot.borrow().clone());
    if let Some(callback) = callback {
        callback(open);
        true
    } else {
        false
    }
}

pub(crate) fn dev_move(value: &str) -> bool {
    let mut parts = value.trim().split('|');
    let (Some(id), Some(from), Some(to), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let Ok(id) = id.parse::<u64>() else {
        return false;
    };
    let callback = DEV_MOVE.with(|slot| slot.borrow().clone());
    if let Some(callback) = callback {
        callback(id, from, to);
        true
    } else {
        false
    }
}

pub(crate) fn dev_quote(value: &str) -> bool {
    let mut parts = value.trim().split('|');
    let (Some(symbol), Some(price)) = (parts.next(), parts.next()) else {
        return false;
    };
    let Ok(price) = price.trim().parse::<Decimal>() else {
        return false;
    };
    let flush = match parts.next() {
        None => false,
        Some("now") => true,
        _ => return false,
    };
    if parts.next().is_some() {
        return false;
    }
    let callback = DEV_QUOTE.with(|slot| slot.borrow().clone());
    if let Some(callback) = callback {
        callback(symbol.trim(), price, flush);
        true
    } else {
        false
    }
}

pub(crate) fn dev_status() -> serde_json::Value {
    DEV_STATUS.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|callback| callback())
            .unwrap_or_else(|| serde_json::json!({}))
    })
}

fn status_json(ctx: &WatchCtx) -> serde_json::Value {
    let state = ctx.state.borrow();
    let now = Utc::now();
    let symbols = watchlist_union(&state.watchlist.lists);
    let values = symbols
        .iter()
        .map(|symbol| {
            (
                symbol.clone(),
                super::watch_sort::value(&state, symbol, state.watchlist.sort.field, now),
            )
        })
        .collect::<HashMap<_, _>>();
    let mut lists = serde_json::Map::new();
    let watches = ctx.watches.borrow();
    for list in &state.watchlist.lists {
        let Some(ui) = watches.get(&list.id) else {
            continue;
        };
        let mut rows = Vec::new();
        let mut child = ui.list_box.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            if let Ok(row) = widget.downcast::<ListBoxRow>() {
                rows.push(row.widget_name().to_string());
            }
        }
        lists.insert(
            list.id.to_string(),
            serde_json::json!({
                "name": list.name,
                "manual": list.symbols,
                "rows": rows,
                "motion": watchlist_motion::status(&ui.list_box, &ui.motion),
                "selected": ui.list_box.selected_row().map(|row| row.widget_name().to_string()),
            }),
        );
    }
    serde_json::json!({
        "field": state.watchlist.sort.field.as_str(),
        "descending": state.watchlist.sort.descending,
        "popover_open": ctx
            .sort_controls
            .button
            .popover()
            .is_some_and(|popover| popover.is_visible()),
        "watch_picker_open": ctx
            .picker
            .popover()
            .is_some_and(|popover| popover.is_visible()),
        "loading": state.watchlist.metrics.loading,
        "error": state.watchlist.metrics.error,
        "updated": state.watchlist.metrics.updated,
        "metric_count": state.watchlist.metrics.rows.len(),
        "metric_generation": state.watchlist.metrics.generation,
        "metric_rows": state.watchlist.metrics.rows,
        "values": values,
        "selected_list": ctx.selected.get(),
        "dragging": ctx.dragging.get(),
        "animations_enabled": watchlist_motion::enabled(&state),
        "watchlist_animations_pref": state.settings.motion.watchlist_animations,
        "gtk_animations_enabled": gtk4::Settings::default()
            .is_some_and(|settings| settings.is_gtk_enable_animations()),
        "watch_transition_running": ctx.watch_body.is_transition_running(),
        "watch_order": watchlist_order::status_json(ctx),
        "watch_visible_list": ctx.watch_body.visible_child_name().map(|name| name.to_string()),
        "lists": lists,
    })
}
