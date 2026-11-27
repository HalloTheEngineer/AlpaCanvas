use crate::render;
use alpa_client::{
    make_store, oauth, AlpacaClient, Auth, AuthSource, CredentialKind, Credentials, Error,
    OAuthConfig, OAuthLoginOptions, OAuthToken, Paths, ProfileMeta, ResolveOptions, SecretBundle,
    SecretString,
};
use alpa_domain::Account;
use serde_json::json;
use std::io::{self, Write};

pub struct LoginRequest {
    pub live: bool,
    pub name: Option<String>,
    pub key: Option<String>,
    pub secret: Option<String>,
    pub no_validate: bool,
    pub oauth: bool,
    pub no_browser: bool,
}

pub async fn login(options: &ResolveOptions, request: LoginRequest) -> Result<(), Error> {
    let LoginRequest {
        live,
        name,
        key,
        secret,
        no_validate,
        oauth,
        no_browser,
    } = request;
    let profile = name.unwrap_or_else(|| if live { "live".into() } else { "paper".into() });
    Paths::validate_profile_name(&profile)?;

    if oauth {
        if live {
            return Err(Error::Config(
                "OAuth login is paper-only; use API keys for live trading".into(),
            ));
        }
        return login_oauth(options, &profile, no_browser, no_validate).await;
    }

    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let existing = paths.load_profile(&profile)?;
    if existing.is_some() {
        eprintln!("updating existing profile {profile:?}");
    }
    let key = match key.or_else(|| options.env.api_key.clone()) {
        Some(key) if !key.trim().is_empty() => key.trim().to_string(),
        _ => prompt_line("API Key: ")?,
    };
    let secret = match secret.or_else(|| options.env.api_secret.clone()) {
        Some(secret) if !secret.trim().is_empty() => {
            eprintln!(
                "warning: secrets passed with --secret can end up in shell history; \
                 prefer the interactive prompt or ALPACA_SECRET_KEY"
            );
            secret.trim().to_string()
        }
        _ => rpassword::prompt_password("Secret Key: ")
            .map_err(|e| Error::Config(format!("reading secret: {e}")))?
            .trim()
            .to_string(),
    };

    if key.is_empty() || secret.is_empty() {
        return Err(Error::Config(
            "both an API key and a secret key are required".into(),
        ));
    }

    if !no_validate {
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
        match client.account().await {
            Ok(account) => {
                let number = account
                    .account_number
                    .as_deref()
                    .map(render::mask_account)
                    .unwrap_or_else(|| "-".to_string());
                println!(
                    "validated {number} ({} / {})",
                    account.status.as_deref().unwrap_or("?"),
                    client.auth().mode_label()
                );
            }
            Err(error) => {
                eprintln!("validation failed: {error}");
                if let Some(hint) = error.hint() {
                    eprintln!("hint: {hint}");
                }
                eprintln!("nothing saved; re-run with --no-validate to store the keys anyway");
                return Err(error);
            }
        }
    }

    let stored = store_api_key_profile(options, &profile, &key, &secret, live)?;
    if let Some(warning) = stored.warning {
        eprintln!("warning: {warning}");
    }

    println!(
        "logged in to profile {profile:?} ({})",
        if live {
            "LIVE trading"
        } else {
            "paper trading"
        }
    );
    println!("  secret store: {}", stored.backend);
    println!("  config dir:   {}", paths.root().display());

    if options.env.api_key.is_some() && options.env.api_secret.is_some() {
        eprintln!(
            "warning: ALPACA_API_KEY / ALPACA_SECRET_KEY are set and will override profile \
             {profile:?} on every command"
        );
    }

    Ok(())
}

/// Persist a profile and make it the default. Validation is the caller's job:
/// the CLI and the GTK dialog validate before calling this. Returns the
/// secret-store warning, if any, so both shells can surface a keyring fallback.
#[derive(Debug, Clone)]
pub struct StoredProfile {
    pub backend: &'static str,
    pub warning: Option<String>,
}

pub fn store_api_key_profile(
    options: &ResolveOptions,
    profile: &str,
    key: &str,
    secret: &str,
    live: bool,
) -> Result<StoredProfile, Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    Paths::validate_profile_name(profile)?;

    let existing = paths.load_profile(profile)?;
    let (store, warning) = make_store(&paths, options.backend_for(&existing.unwrap_or_default()))
        .map_err(|e| Error::Secret(e.to_string()))?;
    store
        .save(profile, &SecretBundle::api_key_pair(key, secret))
        .map_err(|e| Error::Secret(e.to_string()))?;

    let mut meta = ProfileMeta::new(live, CredentialKind::ApiKey);
    meta.secret_backend = Some(store.kind());
    paths.save_profile(profile, &meta)?;

    let mut global = paths.load_global()?;
    global.default_profile = Some(profile.to_string());
    paths.save_global(&global)?;

    Ok(StoredProfile {
        backend: store.backend(),
        warning,
    })
}

/// Persist an OAuth token profile. OAuth is paper-only and REST-only.
pub fn store_oauth_profile(
    options: &ResolveOptions,
    profile: &str,
    token: &OAuthToken,
    scopes: Option<String>,
) -> Result<StoredProfile, Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    Paths::validate_profile_name(profile)?;

    let existing = paths.load_profile(profile)?;
    let (store, warning) = make_store(&paths, options.backend_for(&existing.unwrap_or_default()))
        .map_err(|e| Error::Secret(e.to_string()))?;
    store
        .save(profile, &SecretBundle::oauth(token.access_token()))
        .map_err(|e| Error::Secret(e.to_string()))?;

    let mut meta = ProfileMeta::new(false, CredentialKind::OAuth);
    meta.scopes = scopes.or_else(|| token.scope.clone());
    meta.secret_backend = Some(store.kind());
    paths.save_profile(profile, &meta)?;

    let mut global = paths.load_global()?;
    global.default_profile = Some(profile.to_string());
    paths.save_global(&global)?;

    Ok(StoredProfile {
        backend: store.backend(),
        warning,
    })
}

/// Validate an OAuth token against the paper account endpoint.
pub async fn validate_oauth_token(
    options: &ResolveOptions,
    profile: &str,
    token: &OAuthToken,
) -> Result<Account, Error> {
    let auth = Auth::from_credentials(
        profile.to_string(),
        false,
        Credentials::OAuth {
            token: SecretString::new(token.access_token().to_string()),
            scopes: token.scope.clone(),
        },
        AuthSource::ProfileOAuth,
        &options.env,
    )?;
    let client = AlpacaClient::new(auth)?;
    client.account().await
}

async fn login_oauth(
    options: &ResolveOptions,
    profile: &str,
    no_browser: bool,
    no_validate: bool,
) -> Result<(), Error> {
    let config = OAuthConfig::from_env()?;
    println!("authorizing AlpaCanvas for a paper Alpaca account...");

    let token = oauth::login(&config, OAuthLoginOptions::default(), |url| {
        if no_browser {
            println!("open this URL in your browser:\n\n  {url}\n");
        } else {
            println!("opening browser...");
            match crate::browser::open(url) {
                Ok(()) => println!("if no browser opened, use this URL:\n\n  {url}\n"),
                Err(error) => {
                    eprintln!("could not open a browser: {error}");
                    println!("open this URL in your browser:\n\n  {url}\n");
                }
            }
        }
        println!("waiting for authorization (timeout: 2 minutes)...");
    })
    .await?;

    if !no_validate {
        match validate_oauth_token(options, profile, &token).await {
            Ok(account) => {
                let number = account
                    .account_number
                    .as_deref()
                    .map(render::mask_account)
                    .unwrap_or_else(|| "-".to_string());
                println!(
                    "validated {number} ({} / paper)",
                    account.status.as_deref().unwrap_or("?")
                );
            }
            Err(error) => {
                eprintln!("validation failed: {error}");
                if let Some(hint) = error.hint() {
                    eprintln!("hint: {hint}");
                }
                eprintln!("nothing saved; re-run with --no-validate to store the token anyway");
                return Err(error);
            }
        }
    }

    let stored = store_oauth_profile(options, profile, &token, token.scope.clone())?;
    if let Some(warning) = stored.warning {
        eprintln!("warning: {warning}");
    }

    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    println!("logged in to profile {profile:?} (paper, OAuth)");
    println!(
        "  scopes:       {}",
        token.scope.as_deref().unwrap_or("(none)")
    );
    println!("  secret store: {}", stored.backend);
    println!("  config dir:   {}", paths.root().display());
    eprintln!(
        "note: OAuth cannot authenticate the market-data websocket; \
         add API keys for live trades (alpa login --name {profile:?})."
    );

    if options.env.api_key.is_some() && options.env.api_secret.is_some() {
        eprintln!(
            "warning: ALPACA_API_KEY / ALPACA_SECRET_KEY are set and will override profile \
             {profile:?} on every command"
        );
    }

    Ok(())
}

pub fn logout(options: &ResolveOptions, name: Option<String>) -> Result<(), Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let profile = name
        .or_else(|| options.profile.clone())
        .unwrap_or_else(|| paths.active_profile());

    let meta = paths.load_profile(&profile)?.unwrap_or_default();
    let (store, _) =
        make_store(&paths, options.backend_for(&meta)).map_err(|e| Error::Secret(e.to_string()))?;
    store
        .delete(&profile)
        .map_err(|e| Error::Secret(e.to_string()))?;
    paths.delete_profile(&profile)?;

    let mut global = paths.load_global()?;
    if global.default_profile.as_deref() == Some(profile.as_str()) {
        global.default_profile = None;
        paths.save_global(&global)?;
    }

    println!("removed profile {profile:?}");
    Ok(())
}

pub fn profiles(options: &ResolveOptions, as_json: bool) -> Result<(), Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let names = paths.list_profiles();
    let active = paths.active_profile();

    if as_json {
        let items = names
            .iter()
            .map(|name| {
                let meta = paths.load_profile(name).ok().flatten().unwrap_or_default();
                json!({
                    "name": name,
                    "active": name == &active,
                    "live": meta.live,
                    "kind": meta.kind.label(),
                    "secret_backend": meta.secret_backend.map(|backend| backend.label()),
                })
            })
            .collect::<Vec<_>>();
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({
                "config_dir": paths.root(),
                "active": active,
                "profiles": items,
            }))
            .unwrap()
        );
        return Ok(());
    }

    if names.is_empty() {
        println!("No profiles. Run `alpa login` to create one.");
        return Ok(());
    }

    println!("profiles in {}", paths.root().display());
    for name in names {
        let meta = paths.load_profile(&name).ok().flatten().unwrap_or_default();
        let marker = if name == active { "*" } else { " " };
        println!(
            "{marker} {:<12} {:<12} {:<6} {}",
            name,
            meta.kind.label(),
            if meta.live { "LIVE" } else { "paper" },
            meta.secret_backend
                .map(|backend| backend.label())
                .unwrap_or("auto")
        );
    }
    Ok(())
}

pub fn switch(options: &ResolveOptions, name: &str) -> Result<(), Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let names = paths.list_profiles();
    if !names.iter().any(|candidate| candidate == name) {
        return Err(Error::Config(format!(
            "profile {name:?} not found. Available: {}",
            if names.is_empty() {
                "(none)".to_string()
            } else {
                names.join(", ")
            }
        )));
    }

    let mut global = paths.load_global()?;
    global.default_profile = Some(name.to_string());
    paths.save_global(&global)?;
    println!("switched to {name}");
    Ok(())
}

fn prompt_line(label: &str) -> Result<String, Error> {
    print!("{label}");
    io::stdout()
        .flush()
        .map_err(|e| Error::Config(format!("writing prompt: {e}")))?;
    let mut value = String::new();
    io::stdin()
        .read_line(&mut value)
        .map_err(|e| Error::Config(format!("reading input: {e}")))?;
    let value = value.trim().to_string();
    if value.is_empty() {
        return Err(Error::Config(format!("{label} cannot be empty")));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use alpa_client::{Backend, EnvSnapshot, FileStore, SecretStore};
    use std::path::PathBuf;

    fn options(dir: &std::path::Path) -> ResolveOptions {
        ResolveOptions {
            profile: None,
            config_dir: Some(PathBuf::from(dir)),
            backend: Backend::File,
            env: EnvSnapshot::default(),
        }
    }

    #[test]
    fn stores_a_paper_profile_and_makes_it_default() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());

        let stored = store_api_key_profile(&options, "paper", "PKTEST", "SECRET", false).unwrap();
        assert_eq!(stored.backend, "file (0600, plaintext)");
        assert!(stored.warning.is_none());

        let paths = Paths::discover(options.config_dir.clone(), None);
        assert_eq!(paths.active_profile(), "paper");
        let meta = paths.load_profile("paper").unwrap().unwrap();
        assert!(!meta.live);
        assert_eq!(meta.secret_backend, Some(Backend::File));

        let bundle = FileStore::new(paths.profiles_dir()).load("paper").unwrap();
        assert_eq!(bundle.api_key.as_deref(), Some("PKTEST"));
        assert_eq!(bundle.api_secret.as_deref(), Some("SECRET"));
    }

    #[test]
    fn updating_a_profile_preserves_its_backend_and_updates_the_mode() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        store_api_key_profile(&options, "paper", "PK1", "S1", false).unwrap();
        let stored = store_api_key_profile(&options, "paper", "PK2", "S2", true).unwrap();
        assert_eq!(stored.backend, "file (0600, plaintext)");

        let paths = Paths::discover(options.config_dir.clone(), None);
        let meta = paths.load_profile("paper").unwrap().unwrap();
        assert!(meta.live);
        let bundle = FileStore::new(paths.profiles_dir()).load("paper").unwrap();
        assert_eq!(bundle.api_key.as_deref(), Some("PK2"));
    }

    #[test]
    fn stores_an_oauth_profile_and_makes_it_default() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        let token = OAuthToken::new("TOKEN", Some("bearer".into()), Some("data".into()));

        let stored = store_oauth_profile(&options, "paper", &token, None).unwrap();
        assert_eq!(stored.backend, "file (0600, plaintext)");
        assert!(stored.warning.is_none());

        let paths = Paths::discover(options.config_dir.clone(), None);
        assert_eq!(paths.active_profile(), "paper");
        let meta = paths.load_profile("paper").unwrap().unwrap();
        assert!(!meta.live);
        assert_eq!(meta.kind, CredentialKind::OAuth);
        assert_eq!(meta.scopes.as_deref(), Some("data"));
        assert_eq!(meta.secret_backend, Some(Backend::File));

        let bundle = FileStore::new(paths.profiles_dir()).load("paper").unwrap();
        assert_eq!(bundle.oauth_token.as_deref(), Some("TOKEN"));
        assert!(bundle.api_key.is_none());
    }

    #[test]
    fn oauth_replaces_api_keys_in_the_same_profile() {
        let dir = tempfile::tempdir().unwrap();
        let options = options(dir.path());
        store_api_key_profile(&options, "paper", "PK", "SECRET", false).unwrap();
        let token = OAuthToken::new("TOKEN", Some("bearer".into()), Some("data".into()));
        store_oauth_profile(&options, "paper", &token, None).unwrap();

        let paths = Paths::discover(options.config_dir.clone(), None);
        let meta = paths.load_profile("paper").unwrap().unwrap();
        assert_eq!(meta.kind, CredentialKind::OAuth);
        let bundle = FileStore::new(paths.profiles_dir()).load("paper").unwrap();
        assert!(bundle.api_key.is_none());
        assert_eq!(bundle.oauth_token.as_deref(), Some("TOKEN"));
    }

    #[test]
    fn rejects_profile_names_that_escape_the_config_dir() {
        let dir = tempfile::tempdir().unwrap();
        let error =
            store_api_key_profile(&options(dir.path()), "../escape", "k", "s", false).unwrap_err();
        assert!(matches!(error, Error::Config(_)));
        assert!(!dir.path().join("escape.toml").exists());
    }
}
