//! Watchlist symbol picker for the overview header.

use super::*;
use crate::gui::logos;

/// Build the header button that lists every watchlist symbol. The picker is
/// rebuilt whenever it opens so newly added tickers appear without reopening
/// the overview tab.
pub(super) fn build(
    current: &str,
    state: &Rc<RefCell<AppState>>,
    on_symbol: &Rc<dyn Fn(&str)>,
) -> gtk4::MenuButton {
    let button = gtk4::MenuButton::new();
    button.add_css_class("overview-picker");
    button.set_tooltip_text(Some("Switch to a watchlist symbol"));

    let content = gtk4::Box::new(Orientation::Horizontal, 6);
    let label = Label::new(Some(current));
    label.add_css_class("overview-symbol");
    label.set_xalign(0.0);
    let chevron = Image::from_icon_name("pan-down-symbolic");
    chevron.add_css_class("overview-picker-chevron");
    content.append(&label);
    content.append(&chevron);
    button.set_child(Some(&content));

    let popover = gtk4::Popover::new();
    popover.add_css_class("overview-picker-popover");
    let shell = gtk4::Box::new(Orientation::Vertical, 6);
    shell.add_css_class("overview-picker-shell");
    let filter = Entry::new();
    filter.set_placeholder_text(Some("Filter watchlist symbols"));
    let list = ListBox::new();
    list.set_selection_mode(gtk4::SelectionMode::None);
    list.add_css_class("overview-picker-list");
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    crate::gui::ui_scale::size_request(&scroll, -1, 320);
    scroll.set_child(Some(&list));
    shell.append(&filter);
    shell.append(&scroll);
    popover.set_child(Some(&shell));
    button.set_popover(Some(&popover));

    let rebuild: Rc<dyn Fn(&str)> = Rc::new({
        let state = state.clone();
        let list = list.clone();
        let current = current.to_string();
        move |needle| {
            while let Some(child) = list.first_child() {
                list.remove(&child);
            }
            let lists = state
                .borrow()
                .watchlists
                .iter()
                .map(|watchlist| (watchlist.name.clone(), watchlist.symbols.clone()))
                .collect::<Vec<_>>();
            let empty = lists.iter().all(|(_, symbols)| symbols.is_empty());
            let needle = needle.trim().to_ascii_uppercase();
            let mut any = false;
            for (name, symbols) in lists {
                let matching = symbols
                    .into_iter()
                    .filter(|symbol| {
                        needle.is_empty() || symbol.to_ascii_uppercase().contains(&needle)
                    })
                    .collect::<Vec<_>>();
                if matching.is_empty() {
                    continue;
                }
                any = true;
                if !name.trim().is_empty() {
                    let header = Label::new(Some(&name));
                    header.add_css_class("overview-picker-group");
                    header.set_xalign(0.0);
                    let row = ListBoxRow::new();
                    row.set_activatable(false);
                    row.set_selectable(false);
                    row.set_child(Some(&header));
                    list.append(&row);
                }
                for symbol in matching {
                    let row = ListBoxRow::new();
                    row.set_activatable(true);
                    row.set_widget_name(&symbol);
                    row.add_css_class("overview-picker-row");
                    let content = gtk4::Box::new(Orientation::Horizontal, 8);
                    content.append(&logos::widget(&symbol, 18));
                    let label = Label::new(Some(&symbol));
                    label.set_xalign(0.0);
                    label.set_hexpand(true);
                    content.append(&label);
                    let check = Image::from_icon_name("object-select-symbolic");
                    check.set_opacity(if symbol.eq_ignore_ascii_case(&current) {
                        1.0
                    } else {
                        0.0
                    });
                    content.append(&check);
                    row.set_child(Some(&content));
                    list.append(&row);
                }
            }
            if !any {
                let row = ListBoxRow::new();
                row.set_activatable(false);
                row.set_selectable(false);
                let label = Label::new(Some(if empty {
                    "No watchlist symbols yet."
                } else {
                    "No matching symbols."
                }));
                label.add_css_class("settings-row-detail");
                label.set_xalign(0.0);
                label.set_margin_top(8);
                label.set_margin_bottom(8);
                row.set_child(Some(&label));
                list.append(&row);
            }
        }
    });

    {
        let rebuild = rebuild.clone();
        filter.connect_changed(move |filter| {
            rebuild(&filter.text());
        });
    }
    {
        let rebuild = rebuild.clone();
        let filter = filter.clone();
        button.connect_notify_local(Some("active"), move |button, _| {
            if button.property::<bool>("active") {
                rebuild(&filter.text());
            }
        });
    }
    {
        let popover = popover.clone();
        let on_symbol = on_symbol.clone();
        list.connect_row_activated(move |_, row| {
            let symbol = row.widget_name().to_string();
            if symbol.is_empty() {
                return;
            }
            popover.popdown();
            on_symbol(&symbol);
        });
    }
    rebuild("");

    button
}
