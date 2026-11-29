//! Sign-in dialog: browser OAuth or API keys, validated before anything is
//! written. OAuth is paper-only and REST-only; the dialog says so plainly.

use super::engine::Command;
use crate::login::{
    store_api_key_profile, store_oauth_profile, validate_oauth_token, StoredProfile,
};
use alpa_client::{
    oauth, AlpacaClient, Auth, AuthSource, Credentials, Error, OAuthConfig, OAuthLoginOptions,
    Paths, ResolveOptions, SecretString,
};
use gtk4::prelude::*;
use gtk4::{
    glib, pango, ApplicationWindow, Box as GtkBox, Button, CheckButton, Entry, HeaderBar, Label,
    LinkButton, Orientation, Stack, StackSwitcher, Window,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

const DASHBOARD_URL: &str = "https://app.alpaca.markets/paper/dashboard/overview";
const OAUTH_DOCS_URL: &str =
    "https://github.com/HalloTheEngineer/AlpaCanvas/blob/main/docs/oauth.md";

enum OAuthMessage {
    Url(String),
    Waiting,
    Result(Result<StoredProfile, Error>),
}

pub fn open(
    parent: &ApplicationWindow,
    options: ResolveOptions,
    commands: async_channel::Sender<Command>,
) {
    let window = Window::builder()
        .title("Sign in to Alpaca")
        .modal(true)
        .resizable(false)
        .destroy_with_parent(true)
        .default_width(540)
        .build();
    window.set_transient_for(Some(parent));
    window.add_css_class("auth-window");
    if let Some(application) = parent.application() {
        window.set_application(Some(&application));
    }

    let header = HeaderBar::new();
    header.add_css_class("auth-header");
    header.set_show_title_buttons(false);
    let title = Label::new(Some("Sign in to Alpaca"));
    title.add_css_class("title-4");
    header.set_title_widget(Some(&title));
    let close = Button::from_icon_name("window-close-symbolic");
    close.add_css_class("toolbar-button");
    close.add_css_class("auth-close");
    close.set_margin_top(4);
    close.set_margin_bottom(4);
    close.set_tooltip_text(Some("Close"));
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    header.pack_end(&close);
    window.set_titlebar(Some(&header));

    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let initial_profile = options
        .profile
        .clone()
        .or_else(|| options.env.profile.clone())
        .unwrap_or_else(|| paths.active_profile());
    let existing = paths.load_profile(&initial_profile).ok().flatten();
    let profile_pinned = options.profile.is_some();

    let intro = Label::new(Some(
        "Connect your Alpaca account. Credentials are validated before they are saved.",
    ));
    intro.set_wrap(true);
    intro.set_xalign(0.0);
    intro.add_css_class("dim-label");

    let keys_link = LinkButton::with_label(DASHBOARD_URL, "Get API keys");

    let intro_row = GtkBox::new(Orientation::Horizontal, 10);
    intro_row.append(&intro);
    intro_row.append(&keys_link);

    let profile_entry = Entry::new();
    profile_entry.set_text(&initial_profile);
    profile_entry.set_hexpand(true);
    if profile_pinned {
        profile_entry.set_sensitive(false);
        profile_entry.set_tooltip_text(Some("Pinned by the --profile flag"));
    }

    let profile_note = Label::new(None);
    profile_note.set_xalign(0.0);
    profile_note.add_css_class("caption");
    profile_note.add_css_class("dim-label");
    profile_note.set_wrap(true);
    if existing.is_some() {
        profile_note.set_text("This profile already exists; signing in replaces its credentials.");
    } else if options.env.profile.is_some() {
        profile_note
            .set_text("ALPACA_PROFILE is set and will keep selecting its profile on every launch.");
    }
    profile_note.set_visible(!profile_note.text().is_empty());

    // Browser OAuth page.
    let oauth_notice = Label::new(Some(
        "Paper accounts only. OAuth cannot authenticate the live market-data stream, so the chart refreshes through REST every 20 seconds. Add API keys for live trades.",
    ));
    oauth_notice.set_wrap(true);
    oauth_notice.set_max_width_chars(58);
    oauth_notice.set_xalign(0.0);
    oauth_notice.add_css_class("dim-label");

    let oauth_setup = LinkButton::with_label(OAUTH_DOCS_URL, "OAuth setup");
    oauth_setup.set_halign(gtk4::Align::Start);

    let oauth_status = Label::new(None);
    oauth_status.set_wrap(true);
    oauth_status.set_xalign(0.0);
    oauth_status.set_visible(false);

    let oauth_url_help = Label::new(Some("If no browser opened, open this URL:"));
    oauth_url_help.set_xalign(0.0);
    oauth_url_help.add_css_class("caption");
    oauth_url_help.set_visible(false);

    let oauth_url = Label::new(None);
    oauth_url.set_selectable(true);
    oauth_url.set_wrap(true);
    oauth_url.set_wrap_mode(pango::WrapMode::Char);
    oauth_url.set_xalign(0.0);
    oauth_url.set_max_width_chars(58);
    oauth_url.add_css_class("monospace");
    oauth_url.set_visible(false);

    let oauth_button = Button::with_label("Continue in browser");
    oauth_button.add_css_class("suggested-action");
    oauth_button.set_receives_default(true);
    let oauth_cancel = Button::with_label("Cancel");
    let oauth_actions = GtkBox::new(Orientation::Horizontal, 10);
    oauth_actions.set_halign(gtk4::Align::End);
    oauth_actions.add_css_class("auth-actions");
    oauth_actions.append(&oauth_cancel);
    oauth_actions.append(&oauth_button);

    let oauth_page = GtkBox::new(Orientation::Vertical, 14);
    oauth_page.append(&oauth_notice);
    oauth_page.append(&oauth_setup);
    oauth_page.append(&oauth_status);
    oauth_page.append(&oauth_url_help);
    oauth_page.append(&oauth_url);
    oauth_page.append(&oauth_actions);

    let oauth_config_error = OAuthConfig::from_env().err();
    if let Some(error) = &oauth_config_error {
        oauth_button.set_sensitive(false);
        show_warning(&oauth_status, &error.to_string());
    }

    // API keys page.
    let key_entry = Entry::new();
    key_entry.set_placeholder_text(Some("PK…"));
    key_entry.set_hexpand(true);
    key_entry.set_activates_default(true);

    let secret_entry = Entry::new();
    secret_entry.set_visibility(false);
    secret_entry.set_input_purpose(gtk4::InputPurpose::Password);
    secret_entry.set_hexpand(true);
    secret_entry.set_activates_default(true);

    let live = CheckButton::new();
    live.set_label(Some("Use the live account"));
    live.set_active(existing.as_ref().is_some_and(|meta| meta.live));

    if let Some(raw) = options.env.live_trade.as_deref() {
        live.set_active(raw.trim().eq_ignore_ascii_case("true"));
        live.set_sensitive(false);
        live.set_tooltip_text(Some("ALPACA_LIVE_TRADE overrides the stored mode"));
    }

    let live_warning = Label::new(None);
    live_warning.set_markup(
        "<span foreground=\"#f87171\">Live account selected. Order entry is disabled, but the data is real.</span>",
    );
    live_warning.set_wrap(true);
    live_warning.set_xalign(0.0);
    live_warning.set_visible(live.is_active());
    {
        let warning = live_warning.clone();
        live.connect_toggled(move |button| warning.set_visible(button.is_active()));
    }

    let api_status = Label::new(None);
    api_status.set_wrap(true);
    api_status.set_xalign(0.0);
    api_status.set_visible(false);

    let api_button = Button::with_label("Sign in with API keys");
    api_button.add_css_class("suggested-action");
    api_button.set_receives_default(true);
    let api_cancel = Button::with_label("Cancel");
    let api_actions = GtkBox::new(Orientation::Horizontal, 10);
    api_actions.set_halign(gtk4::Align::End);
    api_actions.add_css_class("auth-actions");
    api_actions.append(&api_cancel);
    api_actions.append(&api_button);

    let api_page = GtkBox::new(Orientation::Vertical, 14);
    api_page.append(&field("API key", &key_entry, None));
    api_page.append(&field("Secret key", &secret_entry, None));
    api_page.append(&live);
    api_page.append(&live_warning);
    if let Some(raw) = options.env.live_trade.as_deref() {
        let note = Label::new(None);
        note.set_markup(&format!(
            "<span foreground=\"#e0a030\">{}</span>",
            glib::markup_escape_text(&format!(
                "ALPACA_LIVE_TRADE={raw:?} overrides the saved account mode."
            ))
        ));
        note.set_wrap(true);
        note.set_xalign(0.0);
        api_page.append(&note);
    }
    api_page.append(&api_status);
    api_page.append(&api_actions);

    let stack = Stack::new();
    stack.add_titled(&oauth_page, Some("oauth"), "Browser OAuth");
    stack.add_titled(&api_page, Some("keys"), "API keys");
    stack.set_visible_child_name("keys");

    let switcher = StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.add_css_class("auth-switcher");

    let form = GtkBox::new(Orientation::Vertical, 14);
    form.add_css_class("auth-form");
    form.set_margin_top(18);
    form.set_margin_bottom(18);
    form.set_margin_start(18);
    form.set_margin_end(18);
    form.append(&intro_row);
    form.append(&field("Profile", &profile_entry, Some(&profile_note)));
    form.append(&switcher);
    form.append(&stack);

    if options.env.api_key.is_some() && options.env.api_secret.is_some() {
        let note = Label::new(None);
        note.set_markup(&format!(
            "<span foreground=\"#e0a030\">{}</span>",
            glib::markup_escape_text(
                "ALPACA_API_KEY / ALPACA_SECRET_KEY are set and override saved profiles.",
            )
        ));
        note.set_wrap(true);
        note.set_xalign(0.0);
        form.append(&note);
    }

    window.set_child(Some(&form));
    window.set_default_widget(Some(&api_button));
    {
        let window = window.clone();
        let oauth_button = oauth_button.clone();
        let api_button = api_button.clone();
        stack.connect_visible_child_name_notify(move |stack| {
            let oauth = stack.visible_child_name().as_deref() == Some("oauth");
            window.set_default_widget(Some(if oauth { &oauth_button } else { &api_button }));
        });
    }

    let active_oauth: Rc<RefCell<Option<oauth::CancelToken>>> = Rc::new(RefCell::new(None));
    let api_busy = Rc::new(Cell::new(false));

    {
        let active = active_oauth.clone();
        window.connect_close_request(move |_| {
            if let Some(token) = active.borrow_mut().take() {
                token.cancel();
            }
            glib::Propagation::Proceed
        });
    }

    {
        let window = window.clone();
        api_cancel.connect_clicked(move |_| window.close());
    }
    {
        let window = window.clone();
        oauth_cancel.connect_clicked(move |_| window.close());
    }

    {
        let window_for_escape = window.clone();
        let api_busy = api_busy.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            if key == gtk4::gdk::Key::Escape && !api_busy.get() {
                window_for_escape.close();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);
    }

    // Browser OAuth.
    {
        let window = window.clone();
        let options = options.clone();
        let profile_entry = profile_entry.clone();
        let oauth_status = oauth_status.clone();
        let oauth_url = oauth_url.clone();
        let oauth_url_help = oauth_url_help.clone();
        let oauth_button = oauth_button.clone();
        let oauth_button_for_click = oauth_button.clone();
        let oauth_button_in_handler = oauth_button_for_click.clone();
        let switcher = switcher.clone();
        let commands = commands.clone();
        let active = active_oauth.clone();

        oauth_button_for_click.connect_clicked(move |_| {
            let profile = profile_entry.text().trim().to_string();
            if let Err(error) = Paths::validate_profile_name(&profile) {
                show_error(&oauth_status, &error.to_string());
                return;
            }
            let config = match OAuthConfig::from_env() {
                Ok(config) => config,
                Err(error) => {
                    show_warning(&oauth_status, &error.to_string());
                    return;
                }
            };

            oauth_button_in_handler.set_sensitive(false);
            oauth_url.set_visible(false);
            oauth_url_help.set_visible(false);
            switcher.set_sensitive(false);
            profile_entry.set_sensitive(false);
            show_info(&oauth_status, "Opening your browser…");

            let cancel = oauth::CancelToken::new();
            let cancel_for_check = cancel.clone();
            *active.borrow_mut() = Some(cancel.clone());
            let (tx, rx) = async_channel::unbounded::<OAuthMessage>();

            let options = options.clone();
            std::thread::spawn(move || {
                let result = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(async {
                        let token = match oauth::login(
                            &config,
                            OAuthLoginOptions {
                                timeout: Duration::from_secs(120),
                                cancel,
                            },
                            |url| {
                                let _ = tx.send_blocking(OAuthMessage::Url(url.to_string()));
                                if let Err(error) = crate::browser::open(url) {
                                    tracing::warn!(%error, "could not open browser for OAuth");
                                }
                                let _ = tx.send_blocking(OAuthMessage::Waiting);
                            },
                        )
                        .await
                        {
                            Ok(token) => token,
                            Err(error) => return Err(error),
                        };
                        if cancel_for_check.is_cancelled() {
                            return Err(Error::Config("OAuth login cancelled".into()));
                        }

                        let account = match validate_oauth_token(&options, &profile, &token).await {
                            Ok(account) => account,
                            Err(error) => return Err(error),
                        };
                        tracing::info!(
                            status = account.status.as_deref().unwrap_or("?"),
                            "oauth credentials validated"
                        );
                        if cancel_for_check.is_cancelled() {
                            return Err(Error::Config("OAuth login cancelled".into()));
                        }
                        store_oauth_profile(&options, &profile, &token, token.scope.clone())
                    }),
                    Err(error) => Err(Error::Config(format!(
                        "could not start the OAuth runtime: {error}"
                    ))),
                };
                let _ = tx.send_blocking(OAuthMessage::Result(result));
            });

            let window = window.clone();
            let oauth_button = oauth_button_in_handler.clone();
            let oauth_status = oauth_status.clone();
            let oauth_url = oauth_url.clone();
            let oauth_url_help = oauth_url_help.clone();
            let switcher = switcher.clone();
            let profile_entry = profile_entry.clone();
            let commands = commands.clone();
            let active = active.clone();
            glib::spawn_future_local(async move {
                while let Ok(message) = rx.recv().await {
                    match message {
                        OAuthMessage::Url(url) => {
                            oauth_url.set_text(&url);
                            oauth_url_help.set_visible(true);
                            oauth_url.set_visible(true);
                        }
                        OAuthMessage::Waiting => {
                            show_info(&oauth_status, "Waiting for approval in your browser…");
                        }
                        OAuthMessage::Result(Ok(stored)) => {
                            active.borrow_mut().take();
                            window.close();
                            let _ = commands.try_send(Command::Reauthenticate);
                            tracing::info!(backend = stored.backend, "signed in with OAuth");
                            break;
                        }
                        OAuthMessage::Result(Err(error)) => {
                            active.borrow_mut().take();
                            oauth_button.set_sensitive(true);
                            switcher.set_sensitive(true);
                            profile_entry.set_sensitive(!profile_pinned);
                            let detail = match error.hint() {
                                Some(hint) => format!("{error}\n\nNothing was saved. {hint}"),
                                None => format!("{error}\n\nNothing was saved."),
                            };
                            show_error(&oauth_status, &detail);
                            break;
                        }
                    }
                }
            });
        });
    }

    // API keys.
    {
        let window = window.clone();
        let options = options.clone();
        let profile_entry = profile_entry.clone();
        let key_entry = key_entry.clone();
        let secret_entry = secret_entry.clone();
        let live = live.clone();
        let api_status = api_status.clone();
        let api_button = api_button.clone();
        let api_button_for_click = api_button.clone();
        let api_button_in_handler = api_button_for_click.clone();
        let api_cancel = api_cancel.clone();
        let switcher = switcher.clone();
        let commands = commands.clone();
        let api_busy = api_busy.clone();

        api_button_for_click.connect_clicked(move |_| {
            let profile = profile_entry.text().trim().to_string();
            let key = key_entry.text().trim().to_string();
            let secret = secret_entry.text().trim().to_string();
            let live = live.is_active();

            if let Err(error) = Paths::validate_profile_name(&profile) {
                show_error(&api_status, &error.to_string());
                return;
            }
            if key.is_empty() || secret.is_empty() {
                show_error(
                    &api_status,
                    "Profile, API key, and secret key are all required.",
                );
                return;
            }

            api_button_in_handler.set_sensitive(false);
            api_cancel.set_sensitive(false);
            switcher.set_sensitive(false);
            profile_entry.set_sensitive(false);
            window.set_deletable(false);
            api_busy.set(true);
            show_info(&api_status, "Checking credentials…");

            let (results_tx, results_rx) = async_channel::bounded(1);
            let options = options.clone();
            std::thread::spawn(move || {
                let result = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => {
                        runtime.block_on(validate_and_store(options, profile, key, secret, live))
                    }
                    Err(error) => Err(Error::Config(format!(
                        "could not start the validator: {error}"
                    ))),
                };
                let _ = results_tx.send_blocking(result);
            });

            let window = window.clone();
            let api_button = api_button_in_handler.clone();
            let api_cancel = api_cancel.clone();
            let api_status = api_status.clone();
            let secret_entry = secret_entry.clone();
            let switcher = switcher.clone();
            let profile_entry = profile_entry.clone();
            let commands = commands.clone();
            let api_busy = api_busy.clone();
            glib::spawn_future_local(async move {
                match results_rx.recv().await {
                    Ok(Ok(stored)) => {
                        secret_entry.set_text("");
                        window.close();
                        let _ = commands.try_send(Command::Reauthenticate);
                        tracing::info!(backend = stored.backend, "signed in with API keys");
                    }
                    Ok(Err(error)) => {
                        api_busy.set(false);
                        api_button.set_sensitive(true);
                        api_cancel.set_sensitive(true);
                        switcher.set_sensitive(true);
                        profile_entry.set_sensitive(!profile_pinned);
                        window.set_deletable(true);
                        let detail = match error.hint() {
                            Some(hint) => format!("{error}\n\nNothing was saved. {hint}"),
                            None => format!("{error}\n\nNothing was saved."),
                        };
                        show_error(&api_status, &detail);
                    }
                    Err(_) => {
                        api_busy.set(false);
                        api_button.set_sensitive(true);
                        api_cancel.set_sensitive(true);
                        switcher.set_sensitive(true);
                        profile_entry.set_sensitive(!profile_pinned);
                        window.set_deletable(true);
                        show_error(&api_status, "The validator stopped unexpectedly.");
                    }
                }
            });
        });
    }

    window.present();
    if profile_entry.is_sensitive() && initial_profile.is_empty() {
        profile_entry.grab_focus();
    } else {
        key_entry.grab_focus();
    }
}

fn show_info(status: &Label, message: &str) {
    status.set_visible(true);
    status.set_markup(&format!(
        "<span foreground=\"#9aa4b2\">{}</span>",
        glib::markup_escape_text(message)
    ));
}

fn show_warning(status: &Label, message: &str) {
    status.set_visible(true);
    status.set_markup(&format!(
        "<span foreground=\"#e0a030\">{}</span>",
        glib::markup_escape_text(message)
    ));
}

fn show_error(status: &Label, message: &str) {
    status.set_visible(true);
    status.set_markup(&format!(
        "<span foreground=\"#f87171\">{}</span>",
        glib::markup_escape_text(message)
    ));
}

async fn validate_and_store(
    options: ResolveOptions,
    profile: String,
    key: String,
    secret: String,
    live: bool,
) -> Result<StoredProfile, Error> {
    let auth = Auth::from_credentials(
        profile.clone(),
        live,
        Credentials::ApiKey {
            key: SecretString::new(key.clone()),
            secret: SecretString::new(secret.clone()),
        },
        AuthSource::ProfileApiKey,
        &options.env,
    )?;
    let client = AlpacaClient::new(auth)?;
    let account = client.account().await?;
    tracing::info!(
        profile = %profile,
        live,
        account = account.account_number.as_deref().unwrap_or("?"),
        status = account.status.as_deref().unwrap_or("?"),
        "credentials validated"
    );

    store_api_key_profile(&options, &profile, &key, &secret, live)
}

fn field(label: &str, entry: &Entry, note: Option<&Label>) -> GtkBox {
    let container = GtkBox::new(Orientation::Vertical, 4);
    let name = Label::new(Some(label));
    name.set_xalign(0.0);
    name.add_css_class("caption-heading");
    container.append(&name);
    container.append(entry);
    if let Some(note) = note {
        if note.is_visible() {
            container.append(note);
        }
    }
    container
}
