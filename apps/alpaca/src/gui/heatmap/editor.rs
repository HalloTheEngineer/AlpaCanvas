//! Custom heatmap editor and deletion confirmation.

use super::store::{self, MAX_HEATMAP_SYMBOLS};
use super::ui;
use super::*;
use crate::gui::chrome;
use gtk4::prelude::*;
use gtk4::{pango, Entry, Label, Orientation};

fn snapshot(window: &Rc<HeatmapWindow>) -> (String, Vec<String>) {
    let state = window.state.borrow();
    let Some(data) = state.data.as_ref() else {
        return ("Custom heatmap".to_string(), Vec::new());
    };
    let name = match &state.source {
        HeatmapSource::Index(id) => format!(
            "{} copy",
            tv::index_by_id(id)
                .map(|index| index.label)
                .unwrap_or("Index")
        ),
        HeatmapSource::Custom(name) => name.clone(),
        HeatmapSource::Portfolio => "My portfolio".to_string(),
    };
    let symbols = data.tiles.iter().map(|tile| tile.symbol.clone()).collect();
    drop(state);
    let name = window.store.borrow().free_name(&name);
    (name, symbols)
}

pub(crate) fn save_current(window: &Rc<HeatmapWindow>) {
    let source = window.state.borrow().source.clone();
    if let HeatmapSource::Custom(name) = source {
        open_editor(window, Some(&name));
        return;
    }
    let (name, symbols) = snapshot(window);
    if symbols.is_empty() {
        show_status(window, "Load a map before saving it");
        return;
    }
    if symbols.len() > MAX_HEATMAP_SYMBOLS {
        show_status(
            window,
            &format!(
                "Custom heatmaps support at most {MAX_HEATMAP_SYMBOLS} symbols; use the index source instead"
            ),
        );
        return;
    }
    open_editor_with(window, None, name, symbols);
}

fn show_status(window: &HeatmapWindow, text: &str) {
    window.status.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        theme::warning_hex(),
        gtk4::glib::markup_escape_text(text)
    ));
}

pub(crate) fn open_editor(window: &Rc<HeatmapWindow>, edit: Option<&str>) {
    let (name, symbols) = match edit {
        Some(name) => (
            name.to_string(),
            window
                .store
                .borrow()
                .symbols_for(name)
                .cloned()
                .unwrap_or_default(),
        ),
        None => snapshot(window),
    };
    open_editor_with(window, edit, name, symbols);
}

fn open_editor_with(
    window: &Rc<HeatmapWindow>,
    edit: Option<&str>,
    name: String,
    symbols: Vec<String>,
) {
    if symbols.len() > MAX_HEATMAP_SYMBOLS {
        show_status(
            window,
            &format!("Custom heatmaps support at most {MAX_HEATMAP_SYMBOLS} symbols"),
        );
        return;
    }
    let parent = window.ctx.window.upcast_ref::<gtk4::Window>();
    let frame = chrome::dialog_window(parent, "Custom heatmap", 680, 580, true, true, true);
    let dialog = frame.window.clone();
    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    frame.content.append(&body);

    let heading = Label::new(Some(if edit.is_some() {
        "Edit heatmap"
    } else {
        "New heatmap"
    }));
    heading.add_css_class("settings-title");
    heading.set_xalign(0.0);
    body.append(&heading);

    let name_entry = Entry::new();
    name_entry.set_placeholder_text(Some("Heatmap name"));
    name_entry.set_text(&name);
    name_entry.set_hexpand(true);
    let name_row = gtk4::Box::new(Orientation::Horizontal, 8);
    let name_label = Label::new(Some("Name"));
    name_label.add_css_class("settings-row-detail");
    name_label.set_width_chars(8);
    name_row.append(&name_label);
    name_row.append(&name_entry);
    body.append(&name_row);

    let text = gtk4::TextView::new();
    text.set_wrap_mode(gtk4::WrapMode::WordChar);
    text.add_css_class("monospace");
    text.buffer().set_text(&symbols.join("\n"));
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_min_content_height(260);
    scroll.set_vexpand(true);
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    scroll.set_child(Some(&text));
    body.append(&scroll);

    let hint = Label::new(None);
    hint.add_css_class("settings-row-detail");
    hint.set_xalign(0.0);
    hint.set_wrap(true);
    hint.set_text(
        "One symbol per line, or separated by commas. Plain tickers use the primary US listing; prefix other exchanges, for example XETR:SAP.",
    );
    body.append(&hint);

    let watchlists = window.ctx.state.borrow().watchlists.clone();
    let mut watch_labels = vec!["Load from watchlist…".to_string()];
    watch_labels.extend(watchlists.iter().map(|list| list.name.clone()));
    let watch_refs = watch_labels.iter().map(String::as_str).collect::<Vec<_>>();
    let watch = crate::gui::widgets::custom_drop_down(&watch_refs);
    watch.set_hexpand(true);
    let append = Button::with_label("Append");
    let watch_row = gtk4::Box::new(Orientation::Horizontal, 8);
    let watch_label = Label::new(Some("Watchlist"));
    watch_label.add_css_class("settings-row-detail");
    watch_label.set_width_chars(8);
    watch_row.append(&watch_label);
    watch_row.append(&watch);
    watch_row.append(&append);
    body.append(&watch_row);

    let error = Label::new(None);
    error.add_css_class("settings-row-detail");
    error.set_xalign(0.0);
    error.set_wrap(true);
    error.set_visible(false);
    body.append(&error);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    actions.set_margin_top(6);
    if let Some(original) = edit {
        let delete = Button::with_label("Delete");
        let weak = Rc::downgrade(window);
        let name = original.to_string();
        let dialog_for_delete = dialog.clone();
        delete.connect_clicked(move |_| {
            if let Some(window) = weak.upgrade() {
                confirm_delete(&window, &name, &dialog_for_delete);
            }
        });
        actions.append(&delete);
    }
    let cancel = Button::with_label("Cancel");
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    let save = Button::with_label("Save");
    actions.append(&cancel);
    actions.append(&save);
    body.append(&actions);

    {
        let buffer = text.buffer();
        let watchlists = watchlists.clone();
        append.connect_clicked(move |_| {
            let index = watch.selected() as usize;
            if index == 0 {
                return;
            }
            let Some(list) = watchlists.get(index - 1) else {
                return;
            };
            if list.symbols.is_empty() {
                return;
            }
            let mut end = buffer.end_iter();
            let current = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            let addition = if current.trim().is_empty() {
                list.symbols.join("\n")
            } else {
                format!("\n{}", list.symbols.join("\n"))
            };
            buffer.insert(&mut end, &addition);
        });
    }

    {
        let weak = Rc::downgrade(window);
        let dialog = dialog.clone();
        let error_label = error.clone();
        let text = text.clone();
        let name_entry = name_entry.clone();
        let edit = edit.map(str::to_string);
        save.connect_clicked(move |_| {
            let Some(window) = weak.upgrade() else {
                return;
            };
            let name = name_entry.text().to_string();
            let buffer = text.buffer();
            let raw = buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .to_string();
            let symbols = raw
                .split(|character: char| {
                    character.is_whitespace() || character == ',' || character == ';'
                })
                .filter(|symbol| !symbol.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>();
            if symbols.len() > MAX_HEATMAP_SYMBOLS {
                set_error(
                    &error_label,
                    &format!("At most {MAX_HEATMAP_SYMBOLS} symbols are allowed"),
                );
                return;
            }
            let cleaned = store::normalize_name(&name);
            let saved_name = match cleaned {
                Ok(name) => name,
                Err(message) => {
                    set_error(&error_label, &message);
                    return;
                }
            };
            let taken = window
                .store
                .borrow()
                .name_taken(&saved_name, edit.as_deref());
            if taken {
                set_error(&error_label, "A heatmap with that name already exists");
                return;
            }
            if let Err(message) = window.store.borrow_mut().upsert(&saved_name, &symbols) {
                set_error(&error_label, &message);
                return;
            }
            if let Some(original) = &edit {
                if !original.eq_ignore_ascii_case(&saved_name) {
                    window.store.borrow_mut().remove(original);
                }
            }
            if let Err(message) = window.store.borrow().save(&window.ctx.options) {
                set_error(&error_label, &message);
                return;
            }
            ui::rebuild_sidebar(&window);
            let source = HeatmapSource::Custom(saved_name.clone());
            let same = window.state.borrow().source == source;
            dialog.close();
            if same {
                refresh(&window, true);
                ui::sync_status(&window);
            } else {
                select_source(&window, source);
            }
        });
    }

    dialog.present();
}

fn set_error(label: &Label, message: &str) {
    label.set_visible(true);
    label.set_markup(&format!(
        "<span foreground=\"{}\">{}</span>",
        theme::warning_hex(),
        gtk4::glib::markup_escape_text(message)
    ));
}

fn confirm_delete(window: &Rc<HeatmapWindow>, name: &str, parent: &gtk4::Window) {
    let frame = chrome::dialog_window(parent, "Delete heatmap?", 420, 200, false, true, true);
    let dialog = frame.window.clone();
    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.add_css_class("settings-body");
    body.set_margin_top(16);
    body.set_margin_bottom(12);
    body.set_margin_start(16);
    body.set_margin_end(16);
    frame.content.append(&body);

    let heading = Label::new(Some("Delete this custom heatmap?"));
    heading.add_css_class("settings-title");
    heading.set_xalign(0.0);
    body.append(&heading);
    let detail = Label::new(Some(name));
    detail.add_css_class("settings-row-detail");
    detail.set_xalign(0.0);
    detail.set_ellipsize(pango::EllipsizeMode::End);
    body.append(&detail);

    let actions = gtk4::Box::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    let cancel = Button::with_label("Cancel");
    {
        let dialog = dialog.clone();
        cancel.connect_clicked(move |_| dialog.close());
    }
    let delete = Button::with_label("Delete");
    actions.append(&cancel);
    actions.append(&delete);
    body.append(&actions);

    {
        let window = window.clone();
        let name = name.to_string();
        let dialog = dialog.clone();
        let parent = parent.clone();
        delete.connect_clicked(move |_| {
            {
                let mut store = window.store.borrow_mut();
                store.remove(&name);
            }
            if let Err(message) = window.store.borrow().save(&window.ctx.options) {
                show_status(&window, &message);
                return;
            }
            ui::rebuild_sidebar(&window);
            let current = window.state.borrow().source.clone();
            if current == HeatmapSource::Custom(name.clone()) {
                select_source(&window, HeatmapSource::Index("us-spx"));
            }
            dialog.close();
            parent.close();
        });
    }
    dialog.present();
}
