//! Sign-in dialog: validate API keys, store them, then ask the engine to
//! re-authenticate without restarting the app.

use super::engine::Command;
use crate::login::store_api_key_profile;
use alpa_client::{
    AlpacaClient, Auth, AuthSource, Credentials, Error, Paths, ResolveOptions, SecretString,
};
use gtk4::prelude::*;
use gtk4::{
    glib, ApplicationWindow, Box as GtkBox, Button, CheckButton, Entry, HeaderBar, Label,
    LinkButton, Orientation, Window,
};

const DASHBOARD_URL: &str = "https://app.alpaca.markets/paper/dashboard/overview";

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
        .default_width(480)
        .build();
    window.set_transient_for(Some(parent));
    if let Some(application) = parent.application() {
        window.set_application(Some(&application));
    }

    let header = HeaderBar::new();
    let title = Label::new(Some("Sign in to Alpaca"));
    title.add_css_class("title-4");
    header.set_title_widget(Some(&title));
    window.set_titlebar(Some(&header));

    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let initial_profile = options
        .profile
        .clone()
        .or_else(|| options.env.profile.clone())
        .unwrap_or_else(|| paths.active_profile());
    let existing = paths.load_profile(&initial_profile).ok().flatten();

    let intro = Label::new(Some(
        "Use API keys from the Alpaca dashboard. Paper accounts are the default.",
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
    profile_entry.set_activates_default(true);
    if options.profile.is_some() {
        profile_entry.set_sensitive(false);
        profile_entry.set_tooltip_text(Some("Pinned by the --profile flag"));
    }

    let profile_note = Label::new(None);
    profile_note.set_xalign(0.0);
    profile_note.add_css_class("caption");
    profile_note.add_css_class("dim-label");
    profile_note.set_wrap(true);
    if existing.is_some() {
        profile_note.set_text("This profile already exists; signing in updates it.");
    } else if options.env.profile.is_some() {
        profile_note
            .set_text("ALPACA_PROFILE is set and will keep selecting its profile on every launch.");
    }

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

    let mut environment_notes: Vec<String> = Vec::new();
    if let Some(raw) = options.env.live_trade.as_deref() {
        let env_live = raw.trim().eq_ignore_ascii_case("true");
        live.set_active(env_live);
        live.set_sensitive(false);
        live.set_tooltip_text(Some("ALPACA_LIVE_TRADE overrides the stored mode"));
        environment_notes.push(format!(
            "ALPACA_LIVE_TRADE={raw:?} overrides the saved account mode."
        ));
    }
    if options.env.api_key.is_some() && options.env.api_secret.is_some() {
        environment_notes.push(
            "ALPACA_API_KEY / ALPACA_SECRET_KEY are set and override saved profiles.".to_string(),
        );
    }

    let live_warning = Label::new(None);
    live_warning.set_markup(
        "<span foreground=\"#ef5350\">Live account selected. Order entry is disabled, but the data is real.</span>",
    );
    live_warning.set_wrap(true);
    live_warning.set_xalign(0.0);
    live_warning.set_visible(live.is_active() && live.is_sensitive());
    {
        let warning = live_warning.clone();
        live.connect_toggled(move |button| warning.set_visible(button.is_active()));
    }

    let status = Label::new(None);
    status.set_wrap(true);
    status.set_xalign(0.0);
    status.set_visible(false);

    let cancel = Button::with_label("Cancel");
    let sign_in = Button::with_label("Sign in");
    sign_in.add_css_class("suggested-action");
    sign_in.set_receives_default(true);

    let actions = GtkBox::new(Orientation::Horizontal, 8);
    actions.set_halign(gtk4::Align::End);
    actions.append(&cancel);
    actions.append(&sign_in);

    let form = GtkBox::new(Orientation::Vertical, 12);
    form.set_margin_top(18);
    form.set_margin_bottom(18);
    form.set_margin_start(18);
    form.set_margin_end(18);
    form.append(&intro_row);
    form.append(&field("Profile", &profile_entry, Some(&profile_note)));

    let key_field = field("API key", &key_entry, None);
    form.append(&key_field);
    form.append(&field("Secret key", &secret_entry, None));
    form.append(&live);
    form.append(&live_warning);
    for note in environment_notes {
        let label = Label::new(None);
        label.set_markup(&format!(
            "<span foreground=\"#e0a030\">{}</span>",
            glib::markup_escape_text(&note)
        ));
        label.set_wrap(true);
        label.set_xalign(0.0);
        form.append(&label);
    }
    form.append(&status);
    form.append(&actions);
    window.set_child(Some(&form));
    window.set_default_widget(Some(&sign_in));

    {
        let window = window.clone();
        cancel.connect_clicked(move |_| window.close());
    }

    {
        let window_for_escape = window.clone();
        let sign_in_for_escape = sign_in.clone();
        let keys = gtk4::EventControllerKey::new();
        keys.connect_key_pressed(move |_, key, _, _| {
            // Ignore Escape while a validation round-trip is in flight;
            // closing then would still commit the credentials silently.
            if key == gtk4::gdk::Key::Escape && sign_in_for_escape.is_sensitive() {
                window_for_escape.close();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(keys);
    }

    {
        let window = window.clone();
        let sign_in_button = sign_in.clone();
        let cancel_button = cancel.clone();
        let profile_entry = profile_entry.clone();
        let key_entry = key_entry.clone();
        let secret_entry = secret_entry.clone();
        let live_check = live.clone();
        let status = status.clone();
        let commands = commands.clone();
        let options = options.clone();

        sign_in.connect_clicked(move |_| {
            let profile = profile_entry.text().trim().to_string();
            let key = key_entry.text().trim().to_string();
            let secret = secret_entry.text().trim().to_string();
            let live = live_check.is_active();

            if let Err(error) = Paths::validate_profile_name(&profile) {
                show_error(&status, &error.to_string());
                return;
            }
            if key.is_empty() || secret.is_empty() {
                show_error(
                    &status,
                    "Profile, API key, and secret key are all required.",
                );
                return;
            }

            sign_in_button.set_sensitive(false);
            cancel_button.set_sensitive(false);
            window.set_deletable(false);
            status.set_visible(true);
            status.set_text("Checking credentials…");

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
            let sign_in_button = sign_in_button.clone();
            let cancel_button = cancel_button.clone();
            let status = status.clone();
            let secret_entry = secret_entry.clone();
            let commands = commands.clone();
            glib::spawn_future_local(async move {
                match results_rx.recv().await {
                    Ok(Ok(stored)) => {
                        secret_entry.set_text("");
                        window.close();
                        let _ = commands.try_send(Command::Reauthenticate);
                        tracing::info!(
                            backend = stored.backend,
                            warning = stored.warning.as_deref().unwrap_or(""),
                            "signed in"
                        );
                    }
                    Ok(Err(error)) => {
                        sign_in_button.set_sensitive(true);
                        cancel_button.set_sensitive(true);
                        window.set_deletable(true);
                        let detail = match error.hint() {
                            Some(hint) => format!("{error}\n\nNothing was saved. {hint}"),
                            None => format!("{error}\n\nNothing was saved."),
                        };
                        show_error(&status, &detail);
                    }
                    Err(_) => {
                        sign_in_button.set_sensitive(true);
                        cancel_button.set_sensitive(true);
                        window.set_deletable(true);
                        show_error(&status, "The validator stopped unexpectedly.");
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

fn show_error(status: &Label, message: &str) {
    status.set_visible(true);
    status.set_markup(&format!(
        "<span foreground=\"#ef5350\">{}</span>",
        glib::markup_escape_text(message)
    ));
}

async fn validate_and_store(
    options: ResolveOptions,
    profile: String,
    key: String,
    secret: String,
    live: bool,
) -> Result<crate::login::StoredProfile, Error> {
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
        container.append(note);
    }
    container
}
