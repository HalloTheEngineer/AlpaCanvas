//! Native article reader with an embedded-browser fallback.

use super::*;
use alpa_domain::{NewsArticle, NewsBlock, NewsBody, NewsSpan, NewsTable};
use gtk4::gdk;
use gtk4::gio;
use gtk4::prelude::*;
use gtk4::ScrolledWindow;
use webkit6::prelude::*;
use webkit6::{NetworkSession, PolicyDecisionType, WebView};

const READER_PLACEHOLDER: &str = "reader-placeholder";
const READER_NATIVE: &str = "reader-native";
const READER_WEB: &str = "reader-web";
const READER_LOADING: &str = "reader-loading";

/// One WebKit view reused for the browser fallback, plus the native body view.
pub(crate) struct NewsReader {
    root: gtk4::Box,
    stack: gtk4::Stack,
    web: WebView,
    native_scroll: ScrolledWindow,
    native_body: gtk4::Box,
    _session: NetworkSession,
    headline: Label,
    meta: Label,
    summary_box: gtk4::Box,
    summary: Label,
    placeholder: Label,
    status: Label,
    spinner: gtk4::Spinner,
    back: Button,
    forward: Button,
    reload: Button,
    stop: Button,
    open: Button,
    copy: Button,
    current_url: Rc<RefCell<Option<String>>>,
    generation: Rc<StdCell<u64>>,
}

impl NewsReader {
    pub(crate) fn new(_parent: &gtk4::Window) -> Self {
        let session = NetworkSession::new_ephemeral();
        session.connect_download_started(|_, download| download.cancel());
        let settings = webkit6::Settings::builder()
            .enable_javascript(true)
            .enable_developer_extras(false)
            .enable_media_stream(false)
            .enable_webrtc(false)
            .enable_hyperlink_auditing(false)
            .enable_dns_prefetching(false)
            .enable_page_cache(false)
            .allow_modal_dialogs(false)
            .allow_file_access_from_file_urls(false)
            .allow_universal_access_from_file_urls(false)
            .media_playback_requires_user_gesture(true)
            .build();
        let web = WebView::builder().network_session(&session).build();
        web.set_settings(&settings);
        web.set_hexpand(true);
        web.set_vexpand(true);
        if let Ok(color) = gdk::RGBA::parse(theme::hex(alpa_theme::Token::Bg)) {
            web.set_background_color(&color);
        }

        let headline = Label::new(None);
        headline.add_css_class("news-reader-headline");
        headline.set_xalign(0.0);
        headline.set_wrap(true);
        headline.set_selectable(true);
        let meta = Label::new(None);
        meta.add_css_class("news-meta");
        meta.set_xalign(0.0);
        meta.set_wrap(true);
        let summary = Label::new(None);
        summary.add_css_class("news-reader-summary");
        summary.set_xalign(0.0);
        summary.set_wrap(true);
        summary.set_selectable(true);
        let summary_box = gtk4::Box::new(Orientation::Vertical, 4);
        summary_box.add_css_class("news-reader-summary-box");
        summary_box.append(&summary);
        summary_box.set_visible(false);

        let placeholder = Label::new(Some("Select a story to read it here."));
        placeholder.add_css_class("news-reader-placeholder");
        placeholder.set_wrap(true);
        placeholder.set_xalign(0.0);
        placeholder.set_valign(gtk4::Align::Center);
        placeholder.set_halign(gtk4::Align::Center);
        placeholder.set_margin_top(24);
        placeholder.set_margin_bottom(24);
        placeholder.set_margin_start(24);
        placeholder.set_margin_end(24);

        let native_body = gtk4::Box::new(Orientation::Vertical, 12);
        native_body.add_css_class("news-reader-body");
        native_body.set_margin_top(12);
        native_body.set_margin_bottom(18);
        native_body.set_margin_start(16);
        native_body.set_margin_end(16);
        let native_scroll = ScrolledWindow::new();
        native_scroll.set_policy(gtk4::PolicyType::Never, gtk4::PolicyType::Automatic);
        native_scroll.set_child(Some(&native_body));
        native_scroll.set_vexpand(true);
        native_scroll.add_css_class("news-reader-native");

        let loading_spinner = gtk4::Spinner::new();
        loading_spinner.set_spinning(true);
        crate::gui::ui_scale::size_request(&loading_spinner, 28, 28);
        let loading_label = Label::new(Some("Loading article…"));
        loading_label.add_css_class("news-meta");
        let loading = gtk4::Box::new(Orientation::Vertical, 10);
        loading.set_valign(gtk4::Align::Center);
        loading.set_halign(gtk4::Align::Center);
        loading.append(&loading_spinner);
        loading.append(&loading_label);

        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.add_named(&web, Some(READER_WEB));
        stack.add_named(&native_scroll, Some(READER_NATIVE));
        stack.add_named(&loading, Some(READER_LOADING));
        stack.add_named(&placeholder, Some(READER_PLACEHOLDER));
        stack.set_visible_child_name(READER_PLACEHOLDER);

        let back = reader_button("go-previous-symbolic", "Back");
        let forward = reader_button("go-next-symbolic", "Forward");
        let reload = reader_button("view-refresh-symbolic", "Reload");
        let stop = reader_button("process-stop-symbolic", "Stop loading");
        let open = Button::with_label("Open original");
        open.add_css_class("flat");
        open.add_css_class("news-reader-action");
        let copy = Button::with_label("Copy link");
        copy.add_css_class("flat");
        copy.add_css_class("news-reader-action");
        let spinner = gtk4::Spinner::new();
        spinner.set_visible(false);
        let status = Label::new(None);
        status.add_css_class("news-meta");
        status.set_xalign(0.0);
        status.set_hexpand(true);
        status.set_ellipsize(pango::EllipsizeMode::End);
        let toolbar = gtk4::Box::new(Orientation::Horizontal, 4);
        toolbar.add_css_class("news-reader-toolbar");
        toolbar.append(&back);
        toolbar.append(&forward);
        toolbar.append(&reload);
        toolbar.append(&stop);
        toolbar.append(&spinner);
        toolbar.append(&status);
        toolbar.append(&open);
        toolbar.append(&copy);

        let root = gtk4::Box::new(Orientation::Vertical, 8);
        root.add_css_class("news-reader");
        root.set_hexpand(true);
        root.set_vexpand(true);
        let header = gtk4::Box::new(Orientation::Vertical, 4);
        header.set_margin_start(10);
        header.set_margin_end(10);
        header.set_margin_top(8);
        header.append(&headline);
        header.append(&meta);
        header.append(&summary_box);
        root.append(&header);
        root.append(&toolbar);
        root.append(&stack);

        let current_url = Rc::new(RefCell::new(None::<String>));
        let generation = Rc::new(StdCell::new(0_u64));
        {
            let web = web.clone();
            let back = back.clone();
            let forward = forward.clone();
            let reload = reload.clone();
            let stop = stop.clone();
            let spinner = spinner.clone();
            let status = status.clone();
            web.connect_load_changed(move |web, event| {
                let loading = matches!(
                    event,
                    webkit6::LoadEvent::Started | webkit6::LoadEvent::Redirected
                );
                spinner.set_visible(loading);
                spinner.set_spinning(loading);
                if loading {
                    status.set_text("Loading article…");
                } else if matches!(event, webkit6::LoadEvent::Finished) {
                    status.set_text(
                        &web.uri()
                            .map(|uri| host_label(uri.as_str()))
                            .unwrap_or_default(),
                    );
                }
                back.set_sensitive(web.can_go_back());
                forward.set_sensitive(web.can_go_forward());
                reload.set_sensitive(!loading);
                stop.set_sensitive(loading);
            });
        }
        {
            let current = current_url.clone();
            let open = open.clone();
            let copy = copy.clone();
            web.connect_uri_notify(move |web| {
                let uri = web.uri().map(|value| value.to_string());
                open.set_sensitive(uri.is_some());
                copy.set_sensitive(uri.is_some());
                *current.borrow_mut() = uri;
            });
        }
        {
            let stack = stack.clone();
            let placeholder = placeholder.clone();
            let summary_box = summary_box.clone();
            let spinner = spinner.clone();
            let status = status.clone();
            web.connect_load_failed(move |_, _, uri, error| {
                summary_box.set_visible(true);
                placeholder.set_text(&format!(
                    "Could not load this article.\n\n{error}\n\n{uri}\n\nUse Open original or try another headline."
                ));
                stack.set_visible_child_name(READER_PLACEHOLDER);
                spinner.set_visible(false);
                spinner.set_spinning(false);
                status.set_text("Article failed to load");
                true
            });
        }
        {
            let web_for_policy = web.clone();
            web.connect_decide_policy(move |_, decision, kind| match kind {
                PolicyDecisionType::NavigationAction => {
                    let Some(mut navigation) = decision
                        .downcast_ref::<webkit6::NavigationPolicyDecision>()
                        .and_then(|decision| decision.navigation_action())
                    else {
                        return false;
                    };
                    let uri = navigation
                        .request()
                        .and_then(|request| request.uri())
                        .map(|uri| uri.to_string());
                    if uri.as_deref().is_some_and(is_web_url) {
                        false
                    } else {
                        decision.ignore();
                        true
                    }
                }
                PolicyDecisionType::NewWindowAction => {
                    let Some(mut navigation) = decision
                        .downcast_ref::<webkit6::NavigationPolicyDecision>()
                        .and_then(|decision| decision.navigation_action())
                    else {
                        return false;
                    };
                    if let Some(uri) = navigation
                        .request()
                        .and_then(|request| request.uri())
                        .filter(|uri| is_web_url(uri))
                    {
                        web_for_policy.load_uri(&uri);
                    }
                    decision.ignore();
                    true
                }
                PolicyDecisionType::Response => {
                    if let Some(response) =
                        decision.downcast_ref::<webkit6::ResponsePolicyDecision>()
                    {
                        if !response.is_mime_type_supported() {
                            decision.ignore();
                            return true;
                        }
                    }
                    false
                }
                _ => false,
            });
            web.connect_permission_request(|_, request| {
                request.deny();
                true
            });
        }

        {
            let web = web.clone();
            back.connect_clicked(move |_| {
                if web.can_go_back() {
                    web.go_back();
                }
            });
        }
        {
            let web = web.clone();
            forward.connect_clicked(move |_| {
                if web.can_go_forward() {
                    web.go_forward();
                }
            });
        }
        {
            let web = web.clone();
            reload.connect_clicked(move |_| web.reload());
        }
        {
            let web = web.clone();
            stop.connect_clicked(move |_| web.stop_loading());
        }
        {
            let current = current_url.clone();
            let status = status.clone();
            open.connect_clicked(move |_| {
                let Some(url) = current.borrow().clone() else {
                    return;
                };
                match gio::AppInfo::launch_default_for_uri(&url, None::<&gio::AppLaunchContext>) {
                    Ok(()) => status.set_text("Opened in browser"),
                    Err(error) => status.set_text(&format!("Could not open browser: {error}")),
                }
            });
        }
        {
            let root = root.clone();
            let current = current_url.clone();
            let status = status.clone();
            copy.connect_clicked(move |_| {
                if let Some(url) = current.borrow().clone() {
                    root.clipboard().set_text(&url);
                    status.set_text("Link copied");
                }
            });
        }

        let reader = Self {
            root,
            stack,
            web,
            native_scroll,
            native_body,
            _session: session,
            headline,
            meta,
            summary_box,
            summary,
            placeholder,
            status,
            spinner,
            back,
            forward,
            reload,
            stop,
            open,
            copy,
            current_url,
            generation,
        };
        reader.show_empty();
        reader
    }

    pub(crate) fn widget(&self) -> &gtk4::Box {
        &self.root
    }

    /// Development-only snapshot of the visible reader state.
    pub(crate) fn dev_status(&self) -> (&'static str, String, Option<String>) {
        let mode = match self.stack.visible_child_name().as_deref() {
            Some(READER_NATIVE) => "native",
            Some(READER_WEB) => "webview",
            Some(READER_LOADING) => "loading",
            _ => "empty",
        };
        (
            mode,
            self.status.text().to_string(),
            self.current_url.borrow().clone(),
        )
    }

    pub(crate) fn show_empty(&self) {
        self.generation.set(self.generation.get().wrapping_add(1));
        self.headline.set_text("Select a story");
        self.meta
            .set_text("Choose a headline on the left to read the article here.");
        self.summary_box.set_visible(false);
        self.placeholder.set_text("Select a story to read it here.");
        self.stack.set_visible_child_name(READER_PLACEHOLDER);
        self.status.set_text("");
        self.spinner.set_visible(false);
        self.spinner.set_spinning(false);
        self.current_url.replace(None);
        for button in [&self.back, &self.forward, &self.reload, &self.stop] {
            button.set_sensitive(false);
        }
        self.open.set_sensitive(false);
        self.copy.set_sensitive(false);
    }

    pub(crate) fn show_article(&self, article: &NewsArticle) {
        self.headline.set_text(&article.headline);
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
            meta.push_str(&article.symbols.join(" "));
        }
        self.meta.set_text(&meta);
        self.summary.set_text(article.summary.trim());
        self.summary_box
            .set_visible(!article.summary.trim().is_empty());

        let link = article
            .url
            .clone()
            .or_else(|| article.reader_url.clone())
            .filter(|url| is_web_url(url));
        self.current_url.replace(link.clone());
        self.open.set_sensitive(link.is_some());
        self.copy.set_sensitive(link.is_some());
        for button in [&self.back, &self.forward, &self.reload, &self.stop] {
            button.set_sensitive(false);
        }

        if article.url.is_none() && article.summary.trim().is_empty() {
            self.stack.set_visible_child_name(READER_PLACEHOLDER);
            self.placeholder.set_text(
                "This provider supplies only a headline and summary, without an article link.",
            );
            self.status.set_text("No article link");
            self.spinner.set_visible(false);
            self.spinner.set_spinning(false);
            return;
        }

        if link.is_none() && !article.summary.trim().is_empty() {
            self.render(
                &LoadedArticle {
                    body: NewsBody::from_text(article.summary.trim()),
                    image: None,
                    origin: "Summary".to_string(),
                },
                "Summary only",
            );
            return;
        }

        let generation = self.generation.get().wrapping_add(1);
        self.generation.set(generation);
        self.status.set_text("Loading article…");
        self.stack.set_visible_child_name(READER_LOADING);
        self.spinner.set_visible(true);
        self.spinner.set_spinning(true);

        let article = article.clone();
        let native_body = self.native_body.clone();
        let native_scroll = self.native_scroll.clone();
        let stack = self.stack.clone();
        let status = self.status.clone();
        let spinner = self.spinner.clone();
        let web = self.web.clone();
        let current_url = self.current_url.clone();
        let placeholder = self.placeholder.clone();
        let generation_slot = self.generation.clone();
        spawn(
            move || load_article(&article),
            move |result| {
                if generation_slot.get() != generation {
                    return;
                }
                spinner.set_visible(false);
                spinner.set_spinning(false);
                match result {
                    Ok(loaded) => {
                        let origin = loaded.origin.clone();
                        render_body(&native_body, &native_scroll, &loaded);
                        stack.set_visible_child_name(READER_NATIVE);
                        status.set_text(&origin);
                    }
                    Err(error) => {
                        let Some(url) = current_url.borrow().clone() else {
                            placeholder.set_text(&format!(
                                "Could not read this article.\n\n{error}\n\nUse Open original or try another headline."
                            ));
                            stack.set_visible_child_name(READER_PLACEHOLDER);
                            status.set_text("Article unavailable");
                            return;
                        };
                        status.set_text("Native reader unavailable · showing publisher page");
                        stack.set_visible_child_name(READER_WEB);
                        web.load_uri(&url);
                    }
                }
            },
        );
    }

    fn render(&self, loaded: &LoadedArticle, status: &str) {
        self.generation.set(self.generation.get().wrapping_add(1));
        render_body(&self.native_body, &self.native_scroll, loaded);
        self.stack.set_visible_child_name(READER_NATIVE);
        self.status.set_text(status);
        self.spinner.set_visible(false);
        self.spinner.set_spinning(false);
    }
}

/// A body ready to render with its optional lead image.
pub(crate) struct LoadedArticle {
    pub body: NewsBody,
    pub image: Option<Vec<u8>>,
    pub origin: String,
}

fn load_article(article: &NewsArticle) -> Result<LoadedArticle, String> {
    let tv_url = article
        .reader_url
        .as_deref()
        .filter(|url| is_web_url(url) && is_tradingview_url(url));
    let original = article
        .url
        .as_deref()
        .filter(|url| is_web_url(url) && !is_tradingview_url(url));
    let mut errors = Vec::new();

    if let Some(url) = tv_url {
        match tradingview_story(url) {
            Ok(story) => {
                let image_url = story.image_url.or_else(|| article.image_url.clone());
                return Ok(LoadedArticle {
                    body: story.body,
                    image: image_url.as_deref().and_then(fetch_image),
                    origin: "Native · TradingView".to_string(),
                });
            }
            Err(error) => errors.push(format!("TradingView: {error}")),
        }
    }

    if let Some(url) = original {
        match news_extract::fetch(url) {
            Ok(extracted) => {
                let image_url = extracted.image_url.or_else(|| article.image_url.clone());
                return Ok(LoadedArticle {
                    body: extracted.body,
                    image: image_url.as_deref().and_then(fetch_image),
                    origin: "Native · publisher".to_string(),
                });
            }
            Err(error) => errors.push(format!("publisher: {error}")),
        }
    }

    Err(errors.join("; "))
}

fn tradingview_story(url: &str) -> Result<alpa_tradingview::NewsStory, String> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("article runtime: {error}"))?;
    runtime
        .block_on(alpa_tradingview::story(url))
        .map_err(|error| error.to_string())
}

fn fetch_image(url: &str) -> Option<Vec<u8>> {
    const IMAGE_LIMIT: usize = 4 * 1024 * 1024;
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .ok()?;
    let response = client.get(url).send().ok()?;
    if !response.status().is_success() {
        return None;
    }
    if response
        .content_length()
        .is_some_and(|size| size > IMAGE_LIMIT as u64)
    {
        return None;
    }
    let bytes = response.bytes().ok()?;
    (bytes.len() <= IMAGE_LIMIT).then_some(bytes.to_vec())
}

fn render_body(container: &gtk4::Box, scroll: &ScrolledWindow, loaded: &LoadedArticle) {
    while let Some(child) = container.first_child() {
        container.remove(&child);
    }
    if let Some(bytes) = &loaded.image {
        let bytes = glib::Bytes::from(bytes.as_slice());
        if let Ok(texture) = gdk::Texture::from_bytes(&bytes) {
            let picture = gtk4::Picture::for_paintable(&texture);
            picture.set_can_shrink(true);
            picture.set_halign(gtk4::Align::Center);
            crate::gui::ui_scale::size_request(&picture, -1, 220);
            picture.add_css_class("news-reader-image");
            container.append(&picture);
        }
    }
    for block in &loaded.body.blocks {
        match block {
            NewsBlock::Paragraph { spans } => {
                if let Some(label) = span_label(spans, "news-reader-paragraph") {
                    container.append(&label);
                }
            }
            NewsBlock::Heading { level, spans } => {
                if let Some(label) = span_label(spans, "news-reader-heading") {
                    label.set_markup(&format!("<b>{}</b>", markup(spans)));
                    if *level >= 2 {
                        label.add_css_class("news-reader-heading-small");
                    }
                    container.append(&label);
                }
            }
            NewsBlock::List { ordered, items } => {
                for (index, item) in items.iter().enumerate() {
                    if let Some(label) = span_label(item, "news-reader-list-item") {
                        let prefix = if *ordered {
                            format!("{}. ", index + 1)
                        } else {
                            "• ".to_string()
                        };
                        label.set_markup(&format!("{prefix}{}", markup(item)));
                        container.append(&label);
                    }
                }
            }
            NewsBlock::Quote { spans } => {
                if let Some(label) = span_label(spans, "news-reader-quote") {
                    container.append(&label);
                }
            }
            NewsBlock::Table { table } => {
                container.append(&table_widget(table));
            }
            NewsBlock::Disclaimer { spans } => {
                if let Some(label) = span_label(spans, "news-reader-disclaimer") {
                    container.append(&label);
                }
            }
            NewsBlock::Image { url, caption } => {
                let label = Label::new(Some(caption.as_deref().unwrap_or("Article image")));
                label.add_css_class("news-reader-image-caption");
                label.set_xalign(0.0);
                label.set_wrap(true);
                label.set_tooltip_text(Some(url));
                container.append(&label);
            }
        }
    }
    scroll.vadjustment().set_value(0.0);
}

fn span_label(spans: &[NewsSpan], class: &str) -> Option<Label> {
    if spans.is_empty() {
        return None;
    }
    let label = Label::new(None);
    label.add_css_class(class);
    label.set_markup(&markup(spans));
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label.set_xalign(0.0);
    label.set_selectable(true);
    label.set_hexpand(true);
    label.connect_activate_link(|_, url| {
        if is_web_url(url) {
            let _ = gio::AppInfo::launch_default_for_uri(url, None::<&gio::AppLaunchContext>);
        }
        glib::Propagation::Stop
    });
    Some(label)
}

fn table_widget(table: &NewsTable) -> gtk4::Grid {
    let grid = gtk4::Grid::new();
    grid.add_css_class("news-reader-table");
    grid.set_column_spacing(18);
    grid.set_row_spacing(6);
    for (row_index, row) in table.rows.iter().enumerate() {
        for (column_index, cell) in row.iter().enumerate() {
            let label = Label::new(None);
            label.set_markup(&markup(cell));
            label.set_wrap(true);
            label.set_wrap_mode(pango::WrapMode::WordChar);
            label.set_xalign(0.0);
            label.set_selectable(true);
            label.set_hexpand(true);
            if table.header && row_index == 0 {
                label.add_css_class("news-reader-table-header");
            } else {
                label.add_css_class("news-reader-table-cell");
            }
            grid.attach(&label, column_index as i32, row_index as i32, 1, 1);
        }
    }
    grid
}

fn markup(spans: &[NewsSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        let text = glib::markup_escape_text(&span.text).to_string();
        if text.is_empty() {
            continue;
        }
        let mut piece = text;
        if span.symbol {
            piece = format!("<span size=\"small\" weight=\"bold\">{piece}</span>");
        }
        if span.italic {
            piece = format!("<i>{piece}</i>");
        }
        if span.bold {
            piece = format!("<b>{piece}</b>");
        }
        if let Some(url) = span.url.as_deref() {
            piece = format!("<a href=\"{}\">{piece}</a>", glib::markup_escape_text(url));
        }
        out.push_str(&piece);
    }
    out
}

fn reader_button(icon: &str, tooltip: &str) -> Button {
    let button = Button::from_icon_name(icon);
    button.add_css_class("flat");
    button.add_css_class("news-reader-action");
    button.set_tooltip_text(Some(tooltip));
    button
}

fn is_web_url(url: &str) -> bool {
    url::Url::parse(url)
        .map(|url| matches!(url.scheme(), "http" | "https") && url.host_str().is_some())
        .unwrap_or(false)
}

fn is_tradingview_url(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .is_some_and(|host| host == "tradingview.com" || host.ends_with(".tradingview.com"))
}

fn host_label(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_else(|| "Article loaded".to_string())
}

/// Run blocking work on a worker thread and deliver the result on the main
/// loop. This mirrors the overview and screener helpers.
fn spawn<T, F, D>(work: F, done: D)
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
            done(value);
        }
    });
}
