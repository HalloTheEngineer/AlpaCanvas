use crate::render;
use alpa_client::{
    make_store, AlpacaClient, Auth, AuthSource, CredentialKind, Credentials, Error, Paths,
    ProfileMeta, ResolveOptions, SecretBundle, SecretString,
};
use serde_json::json;
use std::io::{self, Write};

pub async fn login(
    options: &ResolveOptions,
    live: bool,
    name: Option<String>,
    key: Option<String>,
    secret: Option<String>,
    no_validate: bool,
) -> Result<(), Error> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let profile = name.unwrap_or_else(|| if live { "live".into() } else { "paper".into() });
    Paths::validate_profile_name(&profile)?;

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

/// Persist an API-key profile and make it the default. Validation is the
/// caller's job: the CLI validates before prompting, and the GTK dialog
/// validates before calling this. Returns the secret-store warning, if any,
/// so both shells can surface a keyring fallback.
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
    fn rejects_profile_names_that_escape_the_config_dir() {
        let dir = tempfile::tempdir().unwrap();
        let error =
            store_api_key_profile(&options(dir.path()), "../escape", "k", "s", false).unwrap_err();
        assert!(matches!(error, Error::Config(_)));
        assert!(!dir.path().join("escape.toml").exists());
    }
}
