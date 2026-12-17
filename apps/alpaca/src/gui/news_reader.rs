//! Embedded article reader for the news dialog.

use super::*;
use gtk4::gio;
use webkit6::prelude::*;
use webkit6::{NetworkSession, PolicyDecisionType, WebView};

const READER_PLACEHOLDER: &str = "reader-placeholder";

/// One WebKit view reused for every story in the open news dialog.
pub(crate) struct NewsReader {
    root: gtk4::Box,
    stack: gtk4::Stack,
    web: WebView,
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
        if let Ok(color) = gtk4::gdk::RGBA::parse(theme::hex(alpa_theme::Token::Bg)) {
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

        let stack = gtk4::Stack::new();
        stack.set_vexpand(true);
        stack.set_transition_type(gtk4::StackTransitionType::Crossfade);
        stack.add_named(&web, Some("web"));
        stack.add_named(&placeholder, Some(READER_PLACEHOLDER));
        stack.set_visible_child_name(READER_PLACEHOLDER);

        let back = reader_button("go-previous-symbolic", "Back");
        let forward = reader_button("go-next-symbolic", "Forward");
        let reload = reader_button("view-refresh-symbolic", "Reload");
        let stop = reader_button("process-stop-symbolic", "Stop loading");
        let open = Button::with_label("Open in browser");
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
        root.set_size_request(480, -1);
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
                    status.set_text(&web.uri().map(|uri| host_label(&uri)).unwrap_or_default());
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
                    "Could not load this article.\n\n{error}\n\n{uri}\n\nUse Open in browser or try another headline."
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
        };
        reader.show_empty();
        reader
    }

    pub(crate) fn widget(&self) -> &gtk4::Box {
        &self.root
    }

    pub(crate) fn show_empty(&self) {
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

    pub(crate) fn show_article(&self, article: &alpa_domain::NewsArticle) {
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
        self.current_url.replace(None);
        let Some(url) = article.url.as_deref().filter(|url| is_web_url(url)) else {
            self.stack.set_visible_child_name(READER_PLACEHOLDER);
            self.placeholder.set_text(
                "This provider supplies only a headline and summary, without an article link.",
            );
            self.status.set_text("No article link");
            self.spinner.set_visible(false);
            self.spinner.set_spinning(false);
            self.open.set_sensitive(false);
            self.copy.set_sensitive(false);
            return;
        };
        self.current_url.replace(Some(url.to_string()));
        self.open.set_sensitive(true);
        self.copy.set_sensitive(true);
        self.status.set_text("Loading article…");
        self.stack.set_visible_child_name("web");
        self.web.load_uri(url);
    }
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

fn host_label(url: &str) -> String {
    url::Url::parse(url)
        .ok()
        .and_then(|url| url.host_str().map(str::to_string))
        .unwrap_or_else(|| "Article loaded".to_string())
}
