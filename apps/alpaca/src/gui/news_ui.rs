//! News dialog: provider filters, read state, and story links.

use super::news::{self, NewsProviderFilter, NewsScope};
use super::*;
use gtk4::{Entry, ListBox, ListBoxRow, ScrolledWindow};
use std::collections::HashMap;

thread_local! {
    static REFRESH: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
    static DEV: RefCell<Option<DevNews>> = const { RefCell::new(None) };
}

/// Handles the developer D-Bus actions use to inspect and drive the panel.
struct DevNews {
    select: Rc<dyn Fn(&str) -> bool>,
    filter: Rc<dyn Fn(&str)>,
    scope: Rc<dyn Fn(&str)>,
    provider: Rc<dyn Fn(&str)>,
    refresh: Rc<dyn Fn()>,
    status: Rc<dyn Fn() -> serde_json::Value>,
}

/// Re-render the open news dialog after an engine update.
pub(crate) fn refresh_open() {
    let refresh = REFRESH.with(|slot| slot.borrow().clone());
    if let Some(refresh) = refresh {
        refresh();
    }
}

pub(crate) fn build_panel(ctx: &WatchCtx) -> gtk4::Box {
    let state = &ctx.state;
    let options = &ctx.options;
    let parent = &ctx.window;
    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let title = Label::new(Some("News"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    body.append(&title);

    let detail = Label::new(Some(
        "Headlines from Alpaca, TradingView, and your RSS feeds. Articles open in a native reader; pages that cannot be extracted fall back to the embedded browser. TradingView is unofficial and may be delayed.",
    ));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_wrap(true);
    body.append(&detail);

    let controls = gtk4::Box::new(Orientation::Horizontal, 8);
    let scope = crate::gui::widgets::custom_drop_down(&[
        NewsScope::Selected.label(),
        NewsScope::Watchlist.label(),
    ]);
    scope.set_widget_name("news-scope");
    scope.set_valign(gtk4::Align::Center);
    let provider = crate::gui::widgets::custom_drop_down(&[
        NewsProviderFilter::All.label(),
        NewsProviderFilter::Alpaca.label(),
        NewsProviderFilter::TradingView.label(),
        NewsProviderFilter::Rss.label(),
    ]);
    provider.set_valign(gtk4::Align::Center);
    let keyword = Entry::new();
    keyword.set_placeholder_text(Some("Filter headlines or symbols"));
    keyword.set_hexpand(true);
    let refresh = Button::with_label("Refresh");
    let mark_all = Button::with_label("Mark all read");
    let settings_button = Button::from_icon_name("preferences-system-symbolic");
    settings_button.set_tooltip_text(Some("Feeds and notifications"));
    controls.append(&scope);
    controls.append(&provider);
    controls.append(&keyword);
    controls.append(&refresh);
    controls.append(&mark_all);
    controls.append(&settings_button);
    body.append(&controls);
    {
        let parent = parent.clone();
        let st = state.clone();
        let opts = options.clone();
        settings_button.connect_clicked(move |_| {
            super::news_settings::open(&parent, &st, &opts);
        });
    }

    let status = Label::new(None);
    status.add_css_class("settings-row-detail");
    status.set_xalign(0.0);
    status.set_wrap(true);
    body.append(&status);

    let list = ListBox::new();
    list.add_css_class("news-list");
    list.set_hexpand(true);
    list.set_selection_mode(gtk4::SelectionMode::Single);
    let scroll = ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_min_content_width(0);
    scroll.set_min_content_height(0);
    scroll.set_child(Some(&list));
    scroll.set_vexpand(true);

    let reader = Rc::new(super::news_reader::NewsReader::new(
        parent.upcast_ref::<gtk4::Window>(),
    ));
    let articles: Rc<RefCell<HashMap<String, alpa_domain::NewsArticle>>> =
        Rc::new(RefCell::new(HashMap::new()));
    let dots: Rc<RefCell<HashMap<String, Label>>> = Rc::new(RefCell::new(HashMap::new()));
    let selected_id: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
    let rebuilding = Rc::new(StdCell::new(false));

    let paned = gtk4::Paned::new(Orientation::Horizontal);
    paned.set_start_child(Some(&scroll));
    paned.set_end_child(Some(reader.widget()));
    // Divider positions are physical; unlike content minimums, they must not
    // feed back into the window's size when the UI scale changes.
    paned.set_position(crate::gui::theme::scaled_px(400));
    paned.set_wide_handle(true);
    // Keep both panes at readable widths instead of letting the list eat the
    // reader down to a clipped headline.
    paned.set_shrink_start_child(true);
    paned.set_shrink_end_child(true);
    paned.set_vexpand(true);
    body.append(&paned);

    {
        let articles = articles.clone();
        let dots = dots.clone();
        let selected_id = selected_id.clone();
        let reader = reader.clone();
        let state = state.clone();
        let options = options.clone();
        let rebuilding = rebuilding.clone();
        list.connect_row_selected(move |_, row| {
            if rebuilding.get() {
                return;
            }
            let Some(row) = row else {
                return;
            };
            let id = row.widget_name().to_string();
            let Some(article) = articles.borrow().get(&id).cloned() else {
                return;
            };
            selected_id.replace(Some(id.clone()));
            {
                let mut state = state.borrow_mut();
                state.news_read.mark(&article.id);
                state.news_read.save(&options);
            }
            if let Some(dot) = dots.borrow().get(&id) {
                dot.set_text(" ");
                dot.remove_css_class("news-unread");
                dot.add_css_class("news-read");
            }
            reader.show_article(&article);
        });
    }

    let render: Rc<dyn Fn()> = Rc::new({
        let list = list.clone();
        let state = state.clone();
        let status = status.clone();
        let scope = scope.clone();
        let provider = provider.clone();
        let keyword = keyword.clone();
        let articles = articles.clone();
        let dots = dots.clone();
        let selected_id = selected_id.clone();
        let reader = reader.clone();
        let rebuilding = rebuilding.clone();
        move || {
            rebuilding.set(true);
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            articles.borrow_mut().clear();
            dots.borrow_mut().clear();
            let scope_value = if scope.selected() == 1 {
                NewsScope::Watchlist
            } else {
                NewsScope::Selected
            };
            let provider_value = match provider.selected() {
                1 => NewsProviderFilter::Alpaca,
                2 => NewsProviderFilter::TradingView,
                3 => NewsProviderFilter::Rss,
                _ => NewsProviderFilter::All,
            };
            let needle = keyword.text().to_string();
            let (rows, loading, updated, errors) = {
                let state = state.borrow();
                let rows = state
                    .news
                    .iter()
                    .filter(|article| news::matches_filter(article, provider_value, &needle))
                    .map(|article| (article.clone(), state.news_read.is_read(&article.id)))
                    .collect::<Vec<_>>();
                (
                    rows,
                    state.news_loading,
                    state.news_updated,
                    state.news_errors.clone(),
                )
            };
            let unread = rows.iter().filter(|(_, read)| !read).count();
            let summary = if loading {
                "Loading headlines…".to_string()
            } else if let Some(updated) = updated {
                format!(
                    "Updated {} ET · {} stories · {} unread · scope: {}",
                    updated
                        .with_timezone(&chrono_tz::America::New_York)
                        .format("%b %d %H:%M"),
                    rows.len(),
                    unread,
                    scope_value.label()
                )
            } else {
                "No headlines loaded yet.".to_string()
            };
            if errors.is_empty() {
                status.set_text(&summary);
                status.set_tooltip_text(None);
            } else {
                status.set_text(&format!("{summary} · {}", errors[0]));
                status.set_tooltip_text(Some(&errors.join(
                    "
",
                )));
            }

            if rows.is_empty() {
                let empty = ListBoxRow::new();
                empty.set_activatable(false);
                let label = Label::new(Some(if loading {
                    "Fetching headlines…"
                } else {
                    "No stories match these filters yet."
                }));
                label.add_css_class("settings-row-detail");
                label.set_xalign(0.0);
                label.set_margin_top(12);
                label.set_margin_bottom(12);
                label.set_margin_start(8);
                label.set_margin_end(8);
                empty.set_child(Some(&label));
                list.append(&empty);
                selected_id.replace(None);
                reader.show_empty();
                rebuilding.set(false);
                return;
            }

            for (article, read) in rows {
                let row = ListBoxRow::new();
                row.set_widget_name(&article.id);
                row.add_css_class("news-row");
                row.set_activatable(true);
                articles
                    .borrow_mut()
                    .insert(article.id.clone(), article.clone());
                let content = gtk4::Box::new(Orientation::Vertical, 4);
                content.set_hexpand(true);
                content.set_margin_top(10);
                content.set_margin_bottom(10);
                content.set_margin_start(12);
                content.set_margin_end(12);

                let top = gtk4::Box::new(Orientation::Horizontal, 7);
                top.set_hexpand(true);
                let dot = Label::new(Some(if read { " " } else { "●" }));
                dot.add_css_class(if read { "news-read" } else { "news-unread" });
                dot.set_valign(gtk4::Align::Start);
                dots.borrow_mut().insert(article.id.clone(), dot.clone());
                let headline = Label::new(Some(&article.headline));
                headline.add_css_class("news-headline");
                headline.set_xalign(0.0);
                headline.set_hexpand(true);
                headline.set_wrap(true);
                headline.set_width_chars(12);
                headline.set_max_width_chars(48);
                top.append(&dot);
                top.append(&headline);
                content.append(&top);

                let mut meta = format!(
                    "{} · {} · {}",
                    article.publisher,
                    article.source.label(),
                    article
                        .published_at
                        .with_timezone(&chrono_tz::America::New_York)
                        .format("%b %d %H:%M ET")
                );
                if !article.symbols.is_empty() {
                    meta.push_str(" · ");
                    meta.push_str(
                        &article
                            .symbols
                            .iter()
                            .take(4)
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(" "),
                    );
                    if article.symbols.len() > 4 {
                        meta.push_str(&format!(" +{}", article.symbols.len() - 4));
                    }
                }
                if article.premium {
                    meta.push_str(" · PRO");
                }
                if article.urgent {
                    meta.push_str(" · URGENT");
                }
                let meta_label = Label::new(Some(&meta));
                meta_label.add_css_class("news-meta");
                meta_label.set_xalign(0.0);
                meta_label.set_wrap(true);
                meta_label.set_width_chars(12);
                meta_label.set_max_width_chars(64);
                meta_label.set_hexpand(true);
                content.append(&meta_label);

                row.set_child(Some(&content));
                list.append(&row);
            }

            let selected_now = selected_id.borrow().clone();
            if let Some(id) = selected_now {
                let mut found = None;
                let mut child = list.first_child();
                while let Some(widget) = child {
                    if let Some(row) = widget.downcast_ref::<ListBoxRow>() {
                        if row.widget_name() == id {
                            found = Some(row.clone());
                            break;
                        }
                    }
                    child = widget.next_sibling();
                }
                if let Some(row) = found {
                    list.select_row(Some(&row));
                } else {
                    selected_id.replace(None);
                    reader.show_empty();
                }
            }
            rebuilding.set(false);
        }
    });
    REFRESH.with(|slot| *slot.borrow_mut() = Some(render.clone()));

    let fetch: Rc<dyn Fn()> = Rc::new({
        let state = state.clone();
        let scope = scope.clone();
        let status = status.clone();
        move || {
            let scope_value = if scope.selected() == 1 {
                NewsScope::Watchlist
            } else {
                NewsScope::Selected
            };
            let symbols = news::scope_symbols(&state.borrow(), scope_value);
            let generation = {
                let mut state = state.borrow_mut();
                state.news_generation = state.news_generation.wrapping_add(1);
                state.news_loading = true;
                state.news_generation
            };
            status.set_text("Loading headlines…");
            let sent = state.borrow().commands.try_send(Command::RefreshNews {
                symbols,
                generation,
            });
            if sent.is_err() {
                state.borrow_mut().news_loading = false;
            }
            refresh_open();
        }
    });

    {
        let fetch = fetch.clone();
        scope.connect_selected_notify(move |_| fetch());
    }
    {
        let render = render.clone();
        provider.connect_selected_notify(move |_| render());
    }
    {
        let render = render.clone();
        keyword.connect_changed(move |_| render());
    }
    {
        let fetch = fetch.clone();
        refresh.connect_clicked(move |_| fetch());
    }
    {
        let state = state.clone();
        let options = options.clone();
        let provider = provider.clone();
        let keyword = keyword.clone();
        mark_all.connect_clicked(move |_| {
            let needle = keyword.text().to_string();
            let filter = match provider.selected() {
                1 => NewsProviderFilter::Alpaca,
                2 => NewsProviderFilter::TradingView,
                3 => NewsProviderFilter::Rss,
                _ => NewsProviderFilter::All,
            };
            {
                let mut state = state.borrow_mut();
                let ids = state
                    .news
                    .iter()
                    .filter(|article| news::matches_filter(article, filter, &needle))
                    .map(|article| article.id.clone())
                    .collect::<Vec<_>>();
                state.news_read.mark_all(ids.iter().map(String::as_str));
                state.news_read.save(&options);
            }
            refresh_open();
        });
    }

    install_dev(
        &list,
        &articles,
        &selected_id,
        &scope,
        &provider,
        &keyword,
        &fetch,
        &reader,
        state,
    );
    render();
    fetch();
    // News is a workspace page, not a fixed-width dialog. Let it use the
    // allocated width so a scaled pane never gets clipped by a centered wrapper.
    let page = gtk4::Box::new(Orientation::Vertical, 0);
    page.set_hexpand(true);
    page.set_vexpand(true);
    body.set_hexpand(true);
    body.set_vexpand(true);
    page.append(&body);
    page
}

#[allow(clippy::too_many_arguments)]
fn install_dev(
    list: &ListBox,
    articles: &Rc<RefCell<HashMap<String, alpa_domain::NewsArticle>>>,
    selected_id: &Rc<RefCell<Option<String>>>,
    scope: &DropDown,
    provider: &DropDown,
    keyword: &Entry,
    fetch: &Rc<dyn Fn()>,
    reader: &Rc<super::news_reader::NewsReader>,
    state: &Rc<RefCell<AppState>>,
) {
    let select = {
        let list = list.clone();
        let articles = articles.clone();
        Rc::new(move |query: &str| {
            let query = query.trim();
            if query.is_empty() {
                return false;
            }
            let needle = query.to_lowercase();
            let target = articles.borrow().iter().find_map(|(id, article)| {
                (id == query || article.headline.to_lowercase().contains(&needle))
                    .then(|| id.clone())
            });
            let Some(id) = target else {
                return false;
            };
            let mut child = list.first_child();
            while let Some(widget) = child {
                if let Some(row) = widget.downcast_ref::<ListBoxRow>() {
                    if row.widget_name() == id {
                        list.select_row(Some(row));
                        row.grab_focus();
                        return true;
                    }
                }
                child = widget.next_sibling();
            }
            false
        })
    };
    let filter = {
        let keyword = keyword.clone();
        Rc::new(move |value: &str| keyword.set_text(value))
    };
    let set_scope = {
        let scope = scope.clone();
        Rc::new(move |value: &str| match value.trim() {
            "selected" => scope.set_selected(0),
            "watchlist" => scope.set_selected(1),
            other => tracing::warn!(%other, "dev-news-scope expects selected or watchlist"),
        })
    };
    let set_provider = {
        let provider = provider.clone();
        Rc::new(move |value: &str| {
            let index = match value.trim() {
                "all" => 0,
                "alpaca" => 1,
                "tradingview" | "tv" => 2,
                "rss" => 3,
                other => {
                    tracing::warn!(%other, "dev-news-provider expects all, alpaca, tradingview, or rss");
                    return;
                }
            };
            provider.set_selected(index);
        })
    };
    let refresh = fetch.clone();
    let status = {
        let articles = articles.clone();
        let selected_id = selected_id.clone();
        let scope = scope.clone();
        let provider = provider.clone();
        let keyword = keyword.clone();
        let reader = reader.clone();
        let state = state.clone();
        Rc::new(move || {
            let scope_label = if scope.selected() == 1 {
                "watchlist"
            } else {
                "selected"
            };
            let provider_label = match provider.selected() {
                1 => "alpaca",
                2 => "tradingview",
                3 => "rss",
                _ => "all",
            };
            let rows = articles
                .borrow()
                .values()
                .map(|article| {
                    serde_json::json!({
                        "id": article.id,
                        "headline": article.headline,
                        "publisher": article.publisher,
                        "source": article.source.label(),
                        "url": article.url,
                        "reader_url": article.reader_url,
                    })
                })
                .collect::<Vec<_>>();
            let selected = selected_id
                .borrow()
                .clone()
                .and_then(|id| articles.borrow().get(&id).cloned())
                .map(|article| {
                    serde_json::json!({
                        "id": article.id,
                        "headline": article.headline,
                        "publisher": article.publisher,
                        "source": article.source.label(),
                        "url": article.url,
                        "reader_url": article.reader_url,
                    })
                });
            let (mode, status, url) = reader.dev_status();
            serde_json::json!({
                "present": true,
                "scope": scope_label,
                "provider": provider_label,
                "filter": keyword.text().to_string(),
                "loading": state.borrow().news_loading,
                "generation": state.borrow().news_generation,
                "count": rows.len(),
                "rows": rows,
                "selected": selected,
                "reader": { "mode": mode, "status": status, "url": url },
            })
        })
    };
    DEV.with(|slot| {
        *slot.borrow_mut() = Some(DevNews {
            select,
            filter,
            scope: set_scope,
            provider: set_provider,
            refresh,
            status,
        });
    });
}

pub(crate) fn dev_select(query: &str) -> bool {
    DEV.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|dev| (dev.select)(query))
            .unwrap_or(false)
    })
}

pub(crate) fn dev_filter(value: &str) {
    DEV.with(|slot| {
        if let Some(dev) = slot.borrow().as_ref() {
            (dev.filter)(value);
        }
    });
}

pub(crate) fn dev_scope(value: &str) {
    DEV.with(|slot| {
        if let Some(dev) = slot.borrow().as_ref() {
            (dev.scope)(value);
        }
    });
}

pub(crate) fn dev_provider(value: &str) {
    DEV.with(|slot| {
        if let Some(dev) = slot.borrow().as_ref() {
            (dev.provider)(value);
        }
    });
}

pub(crate) fn dev_refresh() {
    DEV.with(|slot| {
        if let Some(dev) = slot.borrow().as_ref() {
            (dev.refresh)();
        }
    });
}

pub(crate) fn dev_status() -> serde_json::Value {
    DEV.with(|slot| {
        slot.borrow()
            .as_ref()
            .map(|dev| (dev.status)())
            .unwrap_or_else(|| serde_json::json!({ "present": false }))
    })
}

pub(crate) fn close_panel(state: &Rc<RefCell<AppState>>) {
    REFRESH.with(|slot| *slot.borrow_mut() = None);
    DEV.with(|slot| *slot.borrow_mut() = None);
    let mut state = state.borrow_mut();
    state.news_generation = state.news_generation.wrapping_add(1);
    state.news_loading = false;
}

/// Open news as a workspace tab.
pub(crate) fn open(
    _parent: &ApplicationWindow,
    _state: &Rc<RefCell<AppState>>,
    _options: &ResolveOptions,
) {
    tabs::open_news();
}
