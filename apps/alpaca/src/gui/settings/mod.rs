//! Settings dialog navigation and shared layout helpers.

use crate::gui::scroll_motion::scrolled_window as scroll_window;
use crate::gui::{chart_settings, chrome, news_settings, AppState};
use alpa_client::ResolveOptions;
use gtk4::glib::object::IsA;
use gtk4::prelude::*;
use gtk4::{glib, ApplicationWindow, Label, Orientation, Stack};
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) mod ai;
mod appearance;
mod market_data;
mod navigation;
#[path = "search.rs"]
pub(crate) mod settings_search;
mod shortcuts;
mod system;

use crate::gui::dev_actions;
use gtk4::prelude::ObjectExt;
use std::cell::Cell;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsPage {
    Appearance,
    Ai,
    Chart,
    MarketData,
    News,
    Shortcuts,
    System,
}

impl SettingsPage {
    const ALL: [Self; 7] = [
        Self::Appearance,
        Self::Ai,
        Self::Chart,
        Self::MarketData,
        Self::News,
        Self::Shortcuts,
        Self::System,
    ];

    fn id(self) -> &'static str {
        match self {
            Self::Appearance => "appearance",
            Self::Ai => "ai",
            Self::Chart => "chart",
            Self::MarketData => "market-data",
            Self::News => "news",
            Self::Shortcuts => "shortcuts",
            Self::System => "system",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Ai => "AI",
            Self::Chart => "Chart",
            Self::MarketData => "Market data",
            Self::News => "News",
            Self::Shortcuts => "Shortcuts",
            Self::System => "System",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Appearance => "preferences-desktop-symbolic",
            Self::Ai => "system-users-symbolic",
            Self::Chart => "x-office-spreadsheet-symbolic",
            Self::MarketData => "network-workgroup-symbolic",
            Self::News => "applications-internet-symbolic",
            Self::Shortcuts => "input-keyboard-symbolic",
            Self::System => "emblem-system-symbolic",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }
}

pub(crate) type CloseHook = Rc<dyn Fn()>;
pub(crate) type EngineOpener = Rc<dyn Fn(Option<CloseHook>)>;

thread_local! {
    static LAST_PAGE: Cell<SettingsPage> = const { Cell::new(SettingsPage::MarketData) };
    static DIALOG: RefCell<Option<glib::WeakRef<gtk4::Window>>> = const { RefCell::new(None) };
    static STACK: RefCell<Option<glib::WeakRef<Stack>>> = const { RefCell::new(None) };
    static CLOSE_HOOK: RefCell<Option<CloseHook>> = const { RefCell::new(None) };
}

fn clear_dialog_refs() {
    DIALOG.with(|slot| *slot.borrow_mut() = None);
    STACK.with(|slot| *slot.borrow_mut() = None);
    CLOSE_HOOK.with(|slot| *slot.borrow_mut() = None);
    settings_search::clear_active();
    ai::clear();
    dev_actions::clear_settings();
}

fn run_close_hook() {
    let hook = CLOSE_HOOK.with(|slot| slot.borrow_mut().take());
    if let Some(hook) = hook {
        hook();
    }
}

pub(crate) fn open_settings(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
) {
    open_settings_page(parent, state, options, LAST_PAGE.with(Cell::get), None);
}

/// Open Settings on the AI page. Research's engine line passes a hook so its
/// summary refreshes when the dialog closes.
pub(crate) fn open_ai_settings(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    on_close: Option<CloseHook>,
) {
    open_settings_page(parent, state, options, SettingsPage::Ai, on_close);
}

fn open_settings_page(
    parent: &ApplicationWindow,
    state: &Rc<RefCell<AppState>>,
    options: &ResolveOptions,
    page: SettingsPage,
    on_close: Option<CloseHook>,
) {
    let existing = DIALOG.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()));
    if let Some(dialog) = existing.filter(|dialog| dialog.is_visible()) {
        if let Some(stack) =
            STACK.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()))
        {
            select_page(&stack, page.id());
        }
        CLOSE_HOOK.with(|slot| *slot.borrow_mut() = on_close);
        dialog.present();
        return;
    }
    clear_dialog_refs();
    CLOSE_HOOK.with(|slot| *slot.borrow_mut() = on_close);
    news_settings::close_standalone();

    let frame = chrome::dialog(parent, "Settings", 960, 720, true, true, false);
    // The keybind editor consumes Escape to cancel a capture first.
    frame.set_escape_closes(false);
    let dialog = frame.window.clone();

    let title = Label::new(Some("Settings"));
    title.add_css_class("settings-title");
    title.set_xalign(0.0);
    title.set_margin_top(16);
    title.set_margin_bottom(12);
    title.set_margin_start(20);
    title.set_margin_end(20);

    let stack = Stack::new();
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.set_transition_type(if state.borrow().settings.motion.page_fade {
        gtk4::StackTransitionType::Crossfade
    } else {
        gtk4::StackTransitionType::None
    });
    stack.set_transition_duration(120);

    let (shortcuts_body, keybind_editor) = shortcuts::build(state, options);
    for page in SettingsPage::ALL {
        let body = match page {
            SettingsPage::Appearance => appearance::build(parent, &dialog, state, options),
            SettingsPage::Ai => ai::build(options),
            SettingsPage::Chart => chart_settings::appearance(state, options),
            SettingsPage::MarketData => market_data::build(state, options),
            SettingsPage::News => news_settings::content(state, options),
            SettingsPage::Shortcuts => shortcuts_body.clone(),
            SettingsPage::System => system::build(),
        };
        let scroll = scroll_page(&body);
        let stack_page = stack.add_titled(&scroll, Some(page.id()), page.title());
        stack_page.set_icon_name(page.icon());
    }

    stack.connect_visible_child_notify(|stack| {
        let Some(name) = stack.visible_child_name() else {
            return;
        };
        if let Some(page) = SettingsPage::from_id(&name) {
            LAST_PAGE.with(|last| last.set(page));
        }
    });
    stack.set_visible_child_name(page.id());

    let sidebar = navigation::sidebar(&stack);
    let settings_search = settings_search::build(&stack);
    settings_search.connect_outside_click(&dialog);
    clear_focus_on_outside_click(&dialog);

    let navigation = gtk4::Box::new(Orientation::Horizontal, 0);
    navigation.set_vexpand(true);
    navigation.set_margin_start(16);
    navigation.set_margin_end(16);
    navigation.set_margin_bottom(12);
    navigation.append(&sidebar);
    navigation.append(&gtk4::Separator::new(Orientation::Vertical));
    navigation.append(&stack);

    let done = crate::gui::components::button("Done", crate::gui::components::ButtonTone::Primary);
    {
        let dialog = dialog.clone();
        done.connect_clicked(move |_| dialog.close());
    }

    let footer = crate::gui::components::action_row();
    footer.add_css_class("settings-footer");
    footer.set_margin_top(8);
    footer.set_margin_bottom(14);
    footer.set_margin_start(20);
    footer.set_margin_end(20);
    footer.append(&done);

    let header = gtk4::Box::new(Orientation::Horizontal, 16);
    header.set_margin_end(20);
    title.set_hexpand(true);
    title.set_margin_end(0);
    header.append(&title);
    header.append(settings_search.entry());

    let outer = gtk4::Box::new(Orientation::Vertical, 0);
    outer.append(&header);
    outer.append(&navigation);
    outer.append(&gtk4::Separator::new(Orientation::Horizontal));
    outer.append(&footer);
    frame.content.append(&outer);

    {
        let dialog_for_keys = dialog.clone();
        let editor_for_keys = keybind_editor.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.set_propagation_phase(gtk4::PropagationPhase::Capture);
        keys.connect_key_pressed(move |_, key, _, modifiers| {
            if editor_for_keys.handle_key(key, modifiers) {
                return glib::Propagation::Stop;
            }
            if key == gtk4::gdk::Key::Escape {
                if settings_search::handle_escape() {
                    return glib::Propagation::Stop;
                }
                dialog_for_keys.close();
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        });
        dialog.add_controller(keys);
    }

    DIALOG.with(|slot| {
        let weak = glib::WeakRef::new();
        weak.set(Some(&dialog));
        *slot.borrow_mut() = Some(weak);
    });
    STACK.with(|slot| {
        let weak = glib::WeakRef::new();
        weak.set(Some(&stack));
        *slot.borrow_mut() = Some(weak);
    });
    dev_actions::register_settings(dialog.clone(), stack.clone());
    dialog.connect_close_request(|_| {
        run_close_hook();
        clear_dialog_refs();
        glib::Propagation::Proceed
    });
    dialog.connect_destroy(|_| clear_dialog_refs());

    dialog.present();
}

/// Find the outermost editable control containing a focused child.
fn editor_root(widget: &gtk4::Widget) -> Option<gtk4::Widget> {
    let mut current = Some(widget.clone());
    let mut root = None;
    while let Some(widget) = current {
        if widget.is::<gtk4::Editable>() {
            root = Some(widget.clone());
        }
        current = widget.parent();
    }
    root
}

/// Clicking outside an editor must not leave it active on a Settings surface.
/// Run after the clicked widget's normal focus handling so another control can
/// take focus normally, then clear only a focus that was left behind.
fn clear_focus_on_outside_click(dialog: &gtk4::Window) {
    let click = gtk4::GestureClick::new();
    click.set_propagation_phase(gtk4::PropagationPhase::Bubble);
    click.connect_pressed(move |controller, _, x, y| {
        let Some(dialog) = controller
            .widget()
            .and_then(|widget| widget.downcast::<gtk4::Window>().ok())
        else {
            return;
        };
        let Some(focused) = gtk4::prelude::GtkWindowExt::focus(&dialog) else {
            return;
        };
        let Some(root) = editor_root(&focused) else {
            return;
        };
        let inside = dialog
            .pick(x, y, gtk4::PickFlags::DEFAULT)
            .is_some_and(|picked| picked == root || picked.is_ancestor(&root));
        if !inside {
            gtk4::prelude::GtkWindowExt::set_focus(&dialog, None::<&gtk4::Widget>);
        }
    });
    dialog.add_controller(click);
}

fn scroll_page(body: &gtk4::Box) -> gtk4::ScrolledWindow {
    body.add_css_class("settings-body");
    body.set_margin_top(12);
    body.set_margin_bottom(16);
    body.set_margin_start(20);
    body.set_margin_end(20);

    let scroll = scroll_window();
    crate::gui::scroll_motion::probe(&scroll, "settings-page");
    scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
    scroll.set_min_content_width(0);
    scroll.set_min_content_height(0);
    scroll.set_child(Some(body));
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    scroll
}

pub(crate) fn select_page(stack: &Stack, id: &str) -> bool {
    let Some(page) = SettingsPage::from_id(id) else {
        return false;
    };
    stack.set_visible_child_name(page.id());
    true
}

pub(crate) fn current_page(stack: &Stack) -> Option<&'static str> {
    let name = stack.visible_child_name()?;
    SettingsPage::from_id(&name).map(SettingsPage::id)
}

/// Focus the embedded News form instead of opening a second independent editor.
pub(crate) fn focus_news_page() -> bool {
    let dialog = DIALOG.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()));
    let Some(dialog) = dialog.filter(|dialog| dialog.is_visible()) else {
        clear_dialog_refs();
        return false;
    };
    let stack = STACK.with(|slot| slot.borrow().as_ref().and_then(|weak| weak.upgrade()));
    if let Some(stack) = stack {
        select_page(&stack, SettingsPage::News.id());
    }
    dialog.present();
    true
}

pub(crate) fn section_label(text: &str) -> Label {
    // Settings captions stay smaller than report section headings, so the
    // settings class is kept while the label itself comes from components.
    let label = crate::gui::components::label(text, "settings-section");
    label.set_margin_top(10);
    label.set_margin_bottom(2);
    label
}

pub(crate) fn settings_row(
    title: &str,
    description: &str,
    control: &impl IsA<gtk4::Widget>,
) -> gtk4::Box {
    crate::gui::components::settings_row(title, description, control)
}

pub(crate) fn shortcut_row(keys: &str, action: &str) -> gtk4::Box {
    let row = gtk4::Box::new(Orientation::Horizontal, 12);
    let key = Label::new(Some(keys));
    key.add_css_class("shortcut-key");
    key.set_xalign(0.0);
    key.set_width_chars(12);
    let action = Label::new(Some(action));
    action.add_css_class("settings-row-detail");
    action.set_xalign(0.0);
    row.append(&key);
    row.append(&action);
    row
}

pub(crate) fn equity_cache_stats_text(cache: &alpa_client::EquityCache) -> String {
    match cache.stats() {
        Ok((files, bytes)) => format!("{files} files · {}", human_size(bytes)),
        Err(error) => format!("Unavailable: {error}"),
    }
}

pub(crate) fn cache_stats_text(cache: &alpa_client::BarsCache) -> String {
    match cache.stats() {
        Ok((files, bytes)) => format!("{files} files · {}", human_size(bytes)),
        Err(error) => format!("Unavailable: {error}"),
    }
}

pub(crate) fn human_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_ids_are_stable_unique_and_round_trip() {
        let mut ids = std::collections::HashSet::new();
        for page in SettingsPage::ALL {
            assert!(ids.insert(page.id()));
            assert_eq!(SettingsPage::from_id(page.id()), Some(page));
            assert!(!page.title().is_empty());
            assert!(!page.icon().is_empty());
        }
        assert_eq!(ids.len(), SettingsPage::ALL.len());
        assert_eq!(SettingsPage::from_id("missing"), None);
    }

    #[test]
    fn first_open_uses_market_data() {
        LAST_PAGE.with(|last| {
            assert_eq!(last.get(), SettingsPage::MarketData);
            assert_eq!(last.get().id(), "market-data");
        });
    }
}
