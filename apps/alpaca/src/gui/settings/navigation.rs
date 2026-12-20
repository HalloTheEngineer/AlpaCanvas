//! Custom Settings category selector.

use super::*;

pub(super) fn sidebar(stack: &Stack) -> ListBox {
    let list = ListBox::new();
    list.add_css_class("settings-nav");
    list.set_selection_mode(gtk4::SelectionMode::Single);
    list.set_activate_on_single_click(true);

    for page in SettingsPage::ALL {
        let row = ListBoxRow::new();
        row.set_widget_name(page.id());
        row.add_css_class("settings-nav-row");
        let content = gtk4::Box::new(Orientation::Horizontal, 10);
        let icon = Image::from_icon_name(page.icon());
        icon.add_css_class("settings-nav-icon");
        let label = Label::new(Some(page.title()));
        label.add_css_class("settings-nav-label");
        label.set_xalign(0.0);
        label.set_hexpand(true);
        content.append(&icon);
        content.append(&label);
        row.set_child(Some(&content));
        list.append(&row);
    }

    let syncing = Rc::new(StdCell::new(false));
    let stack_weak = glib::WeakRef::new();
    stack_weak.set(Some(stack));
    let syncing_row = syncing.clone();
    list.connect_row_selected(move |_, row| {
        if syncing_row.get() {
            return;
        }
        let Some(row) = row else {
            return;
        };
        let Some(stack) = stack_weak.upgrade() else {
            return;
        };
        stack.set_visible_child_name(&row.widget_name());
    });

    let list_weak = glib::WeakRef::new();
    list_weak.set(Some(&list));
    let syncing_stack = syncing.clone();
    stack.connect_visible_child_notify(move |stack| {
        let Some(list) = list_weak.upgrade() else {
            return;
        };
        select_current(&list, stack.visible_child_name().as_deref(), &syncing_stack);
    });
    select_current(&list, stack.visible_child_name().as_deref(), &syncing);
    list
}

fn select_current(list: &ListBox, page: Option<&str>, syncing: &StdCell<bool>) {
    let Some(page) = page else {
        return;
    };
    syncing.set(true);
    for index in 0.. {
        let Some(row) = list.row_at_index(index) else {
            break;
        };
        if row.widget_name() == page {
            list.select_row(Some(&row));
            break;
        }
    }
    syncing.set(false);
}
