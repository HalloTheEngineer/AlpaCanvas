//! Symbol search popup and activation wiring.

use super::*;

#[allow(clippy::too_many_arguments)]
pub(crate) fn build_search_ui(
    overlay: &gtk4::Overlay,
    search: &gtk4::Entry,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    chart: &DrawingArea,
    symbol_label: &Label,
    ensure_chart: &Rc<dyn Fn()>,
    watches: &Rc<RefCell<HashMap<u64, WatchListUi>>>,
    rows: &WatchRows,
    window: &ApplicationWindow,
    focus_watch: &Rc<dyn Fn()>,
) -> Rc<dyn Fn()> {
    crate::gui::dev_actions::register_search(search);
    let search_menu = gtk4::Box::new(Orientation::Vertical, 0);
    search_menu.add_css_class("search-menu");
    search_menu.set_halign(gtk4::Align::Start);
    search_menu.set_valign(gtk4::Align::Start);
    search_menu.set_margin_start(640);
    search_menu.set_margin_top(4);
    search_menu.set_visible(false);
    let search_results = ListBox::new();
    search_results.set_selection_mode(gtk4::SelectionMode::Single);
    search_results.set_activate_on_single_click(true);
    search_results.set_can_focus(false);
    search_results.set_focus_on_click(false);
    search_results.add_css_class("search-results");
    let search_scroll = gtk4::ScrolledWindow::new();
    search_scroll.set_can_focus(false);
    search_scroll.set_focus_on_click(false);
    search_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    crate::gui::ui_scale::max_content_height(&search_scroll, 320);
    search_scroll.set_propagate_natural_height(true);
    search_scroll.set_child(Some(&search_results));
    search_menu.append(&search_scroll);
    overlay.add_overlay(&search_menu);
    let search_hits: Rc<RefCell<Vec<SearchHit>>> = Rc::new(RefCell::new(Vec::new()));
    let search_index = Rc::new(StdCell::new(0usize));

    let tv_search = Rc::new(crate::gui::search_tv::TvSearchState::default());
    let refresh_search: Rc<dyn Fn()> = Rc::new({
        let entry = search.clone();
        let menu = search_menu.clone();
        let overlay = overlay.clone();
        let list = search_results.clone();
        let hits = search_hits.clone();
        let index = search_index.clone();
        let tv_search = tv_search.clone();
        let st = state.clone();
        move || {
            let state = st.borrow();
            if state.market_data == ui_state::MarketDataSource::TradingView {
                crate::gui::search_tv::schedule(
                    tv_search.clone(),
                    entry.clone(),
                    menu.clone(),
                    overlay.clone(),
                    list.clone(),
                    hits.clone(),
                    index.clone(),
                    state.network.clone(),
                );
            } else {
                refresh_search_results(
                    &entry,
                    &menu,
                    &overlay,
                    &list,
                    &hits,
                    &index,
                    &state.assets,
                    &state.watchlists,
                );
            }
        }
    });
    {
        let refresh_search = refresh_search.clone();
        search.connect_changed(move |_| refresh_search());
    }

    {
        let activation = SearchActivation {
            state: state.clone(),
            symbol_label: symbol_label.clone(),
            chart: chart.clone(),
            ensure_chart: ensure_chart.clone(),
            watches: watches.clone(),
            rows: rows.clone(),
            options: options.clone(),
        };
        let entry = search.clone();
        let menu = search_menu.clone();
        search_results.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            menu.set_visible(false);
            entry.set_text("");
            activation.activate(&symbol);
        });

        let activation = SearchActivation {
            state: state.clone(),
            symbol_label: symbol_label.clone(),
            chart: chart.clone(),
            ensure_chart: ensure_chart.clone(),
            watches: watches.clone(),
            rows: rows.clone(),
            options: options.clone(),
        };
        let menu = search_menu.clone();
        let list = search_results.clone();
        let hits = search_hits.clone();
        search.connect_activate(move |entry| {
            let picked = if menu.is_visible() {
                list.selected_row()
                    .map(|row| row.widget_name().to_string())
                    .or_else(|| hits.borrow().first().map(|hit| hit.symbol.clone()))
            } else {
                None
            };
            let symbol = picked.unwrap_or_else(|| {
                entry
                    .text()
                    .trim()
                    .to_ascii_uppercase()
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_string()
            });
            tracing::debug!(%symbol, text = %entry.text(), "search activate");
            if symbol.is_empty() {
                return;
            }
            menu.set_visible(false);
            entry.set_text("");
            activation.activate(&symbol);
        });

        let entry = search.clone();
        let menu = search_menu.clone();
        let list = search_results.clone();
        let hits = search_hits.clone();
        let index = search_index.clone();
        let focus_watch = focus_watch.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, _| match key {
            gtk4::gdk::Key::Escape => {
                entry.set_text("");
                menu.set_visible(false);
                focus_watch();
                glib::Propagation::Stop
            }
            gtk4::gdk::Key::Down => {
                step_search_selection(&list, &hits, &index, 1);
                glib::Propagation::Stop
            }
            gtk4::gdk::Key::Up => {
                step_search_selection(&list, &hits, &index, -1);
                glib::Propagation::Stop
            }
            _ => glib::Propagation::Proceed,
        });
        search.add_controller(keys);
    }

    {
        let menu = search_menu.clone();
        let entry = search.clone();
        let window_for_focus = window.clone();
        let focus = gtk4::EventControllerFocus::new();
        focus.connect_leave(move |_| {
            let menu = menu.clone();
            let entry = entry.clone();
            let window = window_for_focus.clone();
            glib::timeout_add_local_once(std::time::Duration::from_millis(120), move || {
                let entry_widget = entry.clone().upcast::<gtk4::Widget>();
                let keep = gtk4::prelude::GtkWindowExt::focus(&window).is_some_and(|focused| {
                    focused == entry_widget || widget_has_ancestor(&focused, &entry_widget)
                });
                if !keep {
                    menu.set_visible(false);
                }
            });
        });
        search.add_controller(focus);
    }
    {
        let menu = search_menu.clone();
        window.connect_is_active_notify(move |window| {
            if !window.is_active() {
                menu.set_visible(false);
            }
        });
    }

    {
        let entry = search.clone();
        let menu = search_menu.clone();
        let window_for_click = window.clone();
        let click = gtk4::GestureClick::new();
        click.set_propagation_phase(gtk4::PropagationPhase::Capture);
        click.connect_pressed(move |_, _, x, y| {
            if !menu.is_visible() {
                return;
            }
            let inside = |widget: &gtk4::Widget| {
                widget
                    .compute_bounds(&window_for_click)
                    .map(|bounds| {
                        x >= f64::from(bounds.x())
                            && x <= f64::from(bounds.x() + bounds.width())
                            && y >= f64::from(bounds.y())
                            && y <= f64::from(bounds.y() + bounds.height())
                    })
                    .unwrap_or(true)
            };
            let entry = entry.clone().upcast::<gtk4::Widget>();
            let menu = menu.clone().upcast::<gtk4::Widget>();
            if !inside(&entry) && !inside(&menu) {
                menu.set_visible(false);
            }
        });
        window.add_controller(click);
    }
    refresh_search
}
