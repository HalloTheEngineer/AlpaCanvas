//! Per-symbol overview window opened from a watchlist row.
//!
//! The window is deliberately non-modal: it can stay open next to the chart
//! while the user works through a watchlist. Each open symbol gets its own
//! window; opening the same symbol again raises the existing one.

mod fetch;
mod picker;
mod render;
mod sparkline;

use super::*;
use alpa_finnhub::NewsItem;

const TABS: [&str; 6] = [
    "Overview",
    "Fundamentals",
    "Technicals",
    "Company",
    "News",
    "Earnings",
];
const PAGES: [&str; 6] = [
    "overview",
    "fundamentals",
    "technicals",
    "company",
    "news",
    "earnings",
];

type TabSwitch = Rc<dyn Fn(&str)>;

thread_local! {
    static SWITCH: RefCell<Option<TabSwitch>> = const { RefCell::new(None) };
}

/// Close every open overview tab.
pub(crate) fn close_all() {
    super::tabs::close_overviews();
}

/// Switch the open overview to a tab by name, for screenshots and D-Bus
/// checks. Case-insensitive; unknown names are ignored.
pub(crate) fn show_tab(name: &str) {
    let switch = SWITCH.with(|slot| slot.borrow().clone());
    if let Some(switch) = switch {
        switch(&name.trim().to_ascii_lowercase());
    }
}

#[derive(Clone)]
pub(super) struct Ctx {
    pub symbol: String,
    /// Rebind the tab to another symbol from the header picker or a peer chip.
    pub on_symbol: Rc<dyn Fn(&str)>,
    pub is_current: Rc<dyn Fn() -> bool>,
}

#[derive(Clone)]
struct Pages {
    overview: gtk4::Box,
    fundamentals: gtk4::Box,
    technicals: gtk4::Box,
    company: gtk4::Box,
    news: gtk4::Box,
    earnings: gtk4::Box,
}

#[derive(Default)]
struct Flags {
    company: bool,
    news: bool,
    earnings: bool,
}

pub(crate) fn build_panel(
    watch: &WatchCtx,
    raw_symbol: &str,
    on_symbol: &Rc<dyn Fn(&str)>,
    is_current: Rc<dyn Fn() -> bool>,
) -> gtk4::Box {
    let state = &watch.state;
    let options = &watch.options;
    let symbol = raw_symbol.trim().to_ascii_uppercase();

    let ctx = Ctx {
        symbol: symbol.clone(),
        on_symbol: on_symbol.clone(),
        is_current,
    };
    let feed = state.borrow().feed;
    let body = gtk4::Box::new(Orientation::Vertical, 10);
    body.add_css_class("settings-body");
    body.set_margin_top(14);
    body.set_margin_bottom(10);
    body.set_margin_start(16);
    body.set_margin_end(16);

    let header = gtk4::Box::new(Orientation::Horizontal, 12);
    let identity = gtk4::Box::new(Orientation::Vertical, 0);
    identity.set_hexpand(true);
    let picker = picker::build(&symbol, state, &ctx.on_symbol);
    picker.set_halign(gtk4::Align::Start);
    let name_label = Label::new(Some("Loading…"));
    name_label.add_css_class("settings-row-detail");
    name_label.set_xalign(0.0);
    name_label.set_ellipsize(pango::EllipsizeMode::End);
    identity.append(&picker);
    identity.append(&name_label);
    let quote_box = gtk4::Box::new(Orientation::Vertical, 0);
    quote_box.set_halign(gtk4::Align::End);
    let price_label = Label::new(Some("—"));
    price_label.add_css_class("overview-price");
    price_label.set_xalign(1.0);
    let change_label = Label::new(None);
    change_label.set_xalign(1.0);
    change_label.add_css_class("watch-change");
    quote_box.append(&price_label);
    quote_box.append(&change_label);
    header.append(&identity);
    header.append(&quote_box);
    body.append(&header);

    let tabs = gtk4::Box::new(Orientation::Horizontal, 2);
    tabs.add_css_class("overview-tabs");
    let stack = gtk4::Stack::new();
    stack.set_vexpand(true);
    let mut buttons = Vec::new();
    for (index, label) in TABS.iter().enumerate() {
        let button = ToggleButton::with_label(label);
        button.add_css_class("overview-tab");
        if index > 0 {
            button.set_group(Some(&buttons[0]));
        }
        tabs.append(&button);
        buttons.push(button);
    }
    body.append(&tabs);

    let pages = Pages {
        overview: page(&stack, PAGES[0]),
        fundamentals: page(&stack, PAGES[1]),
        technicals: page(&stack, PAGES[2]),
        company: page(&stack, PAGES[3]),
        news: page(&stack, PAGES[4]),
        earnings: page(&stack, PAGES[5]),
    };
    body.append(&stack);

    let footer = Label::new(Some(
        "Alpaca bars and Finnhub fundamentals. Finnhub is the free plan and may be delayed; data is cached after the first load. Use the ticker above to switch this tab to another watchlist symbol.",
    ));
    footer.add_css_class("settings-row-detail");
    footer.set_xalign(0.0);
    footer.set_wrap(true);
    body.append(&footer);

    render::loading(&pages.overview, "Loading overview…");
    render::loading(&pages.fundamentals, "Loading fundamentals…");
    render::loading(&pages.technicals, "Loading technicals…");
    render::loading(&pages.company, "Open this tab to load company data.");
    render::loading(&pages.news, "Open this tab to load company news.");
    render::loading(&pages.earnings, "Open this tab to load earnings.");

    let core: Rc<RefCell<Option<fetch::Core>>> = Rc::new(RefCell::new(None));
    let company_data: Rc<RefCell<Option<fetch::CompanyData>>> = Rc::new(RefCell::new(None));
    let news_data: Rc<RefCell<Option<Vec<NewsItem>>>> = Rc::new(RefCell::new(None));
    let earnings_data: Rc<RefCell<Option<fetch::EarningsData>>> = Rc::new(RefCell::new(None));
    let flags = Rc::new(RefCell::new(Flags::default()));

    let ensure: Rc<dyn Fn(usize)> = Rc::new({
        let ctx = ctx.clone();
        let options = options.clone();
        let symbol = symbol.clone();
        let pages = pages.clone();
        let core = core.clone();
        let company_data = company_data.clone();
        let news_data = news_data.clone();
        let earnings_data = earnings_data.clone();
        let flags = flags.clone();
        move |index| match index {
            3 => {
                if flags.borrow().company {
                    return;
                }
                flags.borrow_mut().company = true;
                render::loading(&pages.company, "Loading company data…");
                let done_ctx = ctx.clone();
                let done_pages = pages.clone();
                let done_core = core.clone();
                let done_data = company_data.clone();
                spawn(
                    ctx.is_current.clone(),
                    {
                        let options = options.clone();
                        let symbol = symbol.clone();
                        move || fetch::load_company(&options, &symbol)
                    },
                    move |result| match result {
                        Ok(loaded) => {
                            *done_data.borrow_mut() = Some(loaded);
                            if let (Some(company), Some(core)) =
                                (done_data.borrow().as_ref(), done_core.borrow().as_ref())
                            {
                                render::company(&done_ctx, &done_pages.company, company, core);
                            }
                        }
                        Err(error) => render::error(&done_pages.company, &error),
                    },
                );
            }
            4 => {
                if flags.borrow().news {
                    return;
                }
                flags.borrow_mut().news = true;
                render::loading(&pages.news, "Loading company news…");
                let done_pages = pages.clone();
                let done_data = news_data.clone();
                spawn(
                    ctx.is_current.clone(),
                    {
                        let options = options.clone();
                        let symbol = symbol.clone();
                        move || fetch::load_news(&options, &symbol)
                    },
                    move |result| match result {
                        Ok(items) => {
                            render::news(&done_pages.news, &items);
                            *done_data.borrow_mut() = Some(items);
                        }
                        Err(error) => render::error(&done_pages.news, &error),
                    },
                );
            }
            5 => {
                if flags.borrow().earnings {
                    return;
                }
                flags.borrow_mut().earnings = true;
                render::loading(&pages.earnings, "Loading earnings…");
                let done_pages = pages.clone();
                let done_data = earnings_data.clone();
                spawn(
                    ctx.is_current.clone(),
                    {
                        let options = options.clone();
                        let symbol = symbol.clone();
                        move || fetch::load_earnings(&options, &symbol)
                    },
                    move |result| match result {
                        Ok(data) => {
                            render::earnings(&done_pages.earnings, &data);
                            *done_data.borrow_mut() = Some(data);
                        }
                        Err(error) => render::error(&done_pages.earnings, &error),
                    },
                );
            }
            _ => {}
        }
    });

    {
        let buttons = buttons.clone();
        let ensure = ensure.clone();
        for (index, button) in buttons.iter().enumerate() {
            let stack = stack.clone();
            let ensure = ensure.clone();
            button.connect_toggled(move |button| {
                if !button.is_active() {
                    return;
                }
                stack.set_visible_child_name(PAGES[index]);
                ensure(index);
            });
        }
        buttons[0].set_active(true);
        stack.set_visible_child_name(PAGES[0]);
    }

    {
        let buttons = buttons.clone();
        let switch: TabSwitch = Rc::new(move |name: &str| {
            if let Some(index) = PAGES.iter().position(|page| *page == name) {
                buttons[index].set_active(true);
            }
        });
        SWITCH.with(|slot| *slot.borrow_mut() = Some(switch));
    }

    let done_ctx = ctx.clone();
    let done_pages = pages.clone();
    let done_core = core.clone();
    let done_company = company_data.clone();
    spawn(
        ctx.is_current.clone(),
        {
            let options = options.clone();
            let symbol = symbol.clone();
            move || fetch::load_core(&options, &symbol, feed)
        },
        move |loaded| {
            if let Some(name) = loaded
                .snapshot
                .as_ref()
                .and_then(|snapshot| snapshot.profile.name.as_deref())
            {
                name_label.set_text(name);
            }
            if let Some(row) = loaded.metrics.as_ref() {
                price_label.set_text(&alpa_domain::format_price(row.price));
                let color = if row.change.unwrap_or(0.0) >= 0.0 {
                    theme::up_hex()
                } else {
                    theme::down_hex()
                };
                change_label.set_markup(&format!(
                    "<span foreground=\"{color}\">{}</span>",
                    alpa_domain::format_percent(row.change)
                ));
            }
            render::overview(&done_pages.overview, &loaded);
            render::fundamentals(&done_pages.fundamentals, &loaded);
            render::technicals(&done_pages.technicals, &loaded);
            *done_core.borrow_mut() = Some(loaded);
            if let (Some(company), Some(core)) =
                (done_company.borrow().as_ref(), done_core.borrow().as_ref())
            {
                render::company(&done_ctx, &done_pages.company, company, core);
            }
        },
    );
    super::widgets::centered(&body)
}

/// Open an overview as a workspace tab.
pub(crate) fn open(
    _parent: &ApplicationWindow,
    _state: &Rc<RefCell<AppState>>,
    _options: &ResolveOptions,
    raw_symbol: &str,
) {
    super::tabs::open_overview(raw_symbol);
}

fn page(stack: &gtk4::Stack, name: &str) -> gtk4::Box {
    let content = gtk4::Box::new(Orientation::Vertical, 6);
    content.set_margin_top(12);
    content.set_margin_bottom(12);
    content.set_margin_start(2);
    content.set_margin_end(2);
    content.set_hexpand(true);
    content.set_valign(gtk4::Align::Start);
    let scroll = gtk4::ScrolledWindow::new();
    scroll.set_policy(gtk4::PolicyType::Automatic, gtk4::PolicyType::Automatic);
    scroll.set_vexpand(true);
    scroll.set_child(Some(&content));
    stack.add_named(&scroll, Some(name));
    content
}

/// Run blocking work on a worker thread and deliver the result on the main
/// loop. The overview uses one runtime per request, matching the screener.
fn spawn<T, F, D>(is_current: Rc<dyn Fn() -> bool>, work: F, done: D)
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
    D: FnOnce(T) + 'static,
{
    let (tx, rx) = async_channel::bounded(1);
    std::thread::spawn(move || {
        let _ = tx.send_blocking(work());
    });
    glib::spawn_future_local(async move {
        if let Ok(value) = rx.recv().await {
            if is_current() {
                done(value);
            }
        }
    });
}
