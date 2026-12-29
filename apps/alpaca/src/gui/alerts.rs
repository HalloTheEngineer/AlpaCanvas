//! Local price alerts and their persistence.

use super::storage;

use alpa_client::{Paths, ResolveOptions};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::Path,
};
use tracing::warn;

pub const MAX_ACTIVE: usize = 100;
pub const MAX_HISTORY: usize = 50;
pub const MAX_REMINDERS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertCondition {
    Above,
    Below,
}

impl AlertCondition {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Above => "above",
            Self::Below => "below",
        }
    }

    pub const fn glyph(self) -> &'static str {
        match self {
            Self::Above => "≥",
            Self::Below => "≤",
        }
    }

    pub fn matches(self, price: f64, target: f64) -> bool {
        match self {
            Self::Above => price >= target,
            Self::Below => price <= target,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PriceAlert {
    pub id: u64,
    pub symbol: String,
    pub condition: AlertCondition,
    pub price: f64,
    pub created_at: DateTime<Utc>,
}

/// How soon before a scheduled report a reminder fires.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderLead {
    #[default]
    OneDay,
    ThreeDays,
    OneWeek,
}

impl ReminderLead {
    pub const ALL: [Self; 3] = [Self::OneDay, Self::ThreeDays, Self::OneWeek];

    pub const fn label(self) -> &'static str {
        match self {
            Self::OneDay => "1 day before",
            Self::ThreeDays => "3 days before",
            Self::OneWeek => "1 week before",
        }
    }

    pub const fn days(self) -> i64 {
        match self {
            Self::OneDay => 1,
            Self::ThreeDays => 3,
            Self::OneWeek => 7,
        }
    }
}

/// Earnings reminders are one setting for every watchlist symbol. They are
/// off until enabled in the alerts dialog.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EarningsReminderPrefs {
    pub enabled: bool,
    pub lead: ReminderLead,
}

/// Dividend reminders are a separate setting from earnings and are also off
/// until enabled.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DividendReminderPrefs {
    pub enabled: bool,
    pub lead: ReminderLead,
}

/// What a delivered reminder was about.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReminderKind {
    #[default]
    Earnings,
    Dividend,
}

/// One delivered reminder. The key makes delivery idempotent across restarts;
/// a moved date produces a new key and therefore a new reminder. Earnings keep
/// their original key so reminders delivered before dividends existed are not
/// repeated after an upgrade.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReminderEvent {
    #[serde(default)]
    pub kind: ReminderKind,
    pub symbol: String,
    /// Listing for a dividend, so two venues with the same symbol stay apart.
    #[serde(default)]
    pub listing: Option<u64>,
    /// Dividend id; empty for earnings.
    #[serde(default)]
    pub action_id: String,
    pub release_date: NaiveDate,
    pub lead_days: i64,
    pub fired_at: DateTime<Utc>,
}

impl ReminderEvent {
    pub fn key(&self) -> String {
        match self.kind {
            ReminderKind::Earnings => {
                format!("{}|{}|{}", self.symbol, self.release_date, self.lead_days)
            }
            ReminderKind::Dividend => format!(
                "{}|{}|{}|{}|{}",
                self.symbol,
                self.listing.unwrap_or_default(),
                self.action_id,
                self.release_date,
                self.lead_days
            ),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlertEvent {
    pub id: u64,
    pub symbol: String,
    pub condition: AlertCondition,
    pub target: f64,
    pub price: f64,
    pub triggered_at: DateTime<Utc>,
}

#[derive(Clone, Debug, Default)]
pub struct AlertStore {
    pub active: Vec<PriceAlert>,
    pub history: Vec<AlertEvent>,
    pub next_id: u64,
    pub earnings_reminders: EarningsReminderPrefs,
    pub dividend_reminders: DividendReminderPrefs,
    pub reminders: Vec<ReminderEvent>,
}

impl AlertStore {
    pub fn allocate_id(&mut self) -> u64 {
        let id = self.next_id.max(1);
        self.next_id = id.saturating_add(1);
        id
    }

    pub fn add(
        &mut self,
        symbol: &str,
        condition: AlertCondition,
        price: f64,
        at: DateTime<Utc>,
    ) -> PriceAlert {
        let alert = PriceAlert {
            id: self.allocate_id(),
            symbol: symbol.to_string(),
            condition,
            price,
            created_at: at,
        };
        self.active.push(alert.clone());
        if self.active.len() > MAX_ACTIVE {
            self.active.remove(0);
        }
        alert
    }

    pub fn remove(&mut self, id: u64) -> bool {
        let before = self.active.len();
        self.active.retain(|alert| alert.id != id);
        self.active.len() != before
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }
}

/// Check one symbol's latest price. Triggered alerts are removed from the
/// active list and returned so the caller can notify and persist.
pub fn check(
    store: &mut AlertStore,
    symbol: &str,
    price: f64,
    observed_at: DateTime<Utc>,
    now: DateTime<Utc>,
) -> Vec<AlertEvent> {
    if !price.is_finite() || price <= 0.0 || observed_at > now {
        return Vec::new();
    }
    let mut triggered = Vec::new();
    let mut active = Vec::with_capacity(store.active.len());
    for alert in store.active.drain(..) {
        if alert.symbol == symbol
            && observed_at >= alert.created_at
            && alert.condition.matches(price, alert.price)
        {
            triggered.push(AlertEvent {
                id: alert.id,
                symbol: alert.symbol,
                condition: alert.condition,
                target: alert.price,
                price,
                triggered_at: now,
            });
        } else {
            active.push(alert);
        }
    }
    store.active = active;
    for event in &triggered {
        store.history.insert(0, event.clone());
    }
    store.history.truncate(MAX_HISTORY);
    triggered
}

/// Deliver at most one reminder per symbol, release date, and lead. The
/// release date can move: a new date produces a new key and a new reminder.
pub fn due_reminders<'a>(
    store: &mut AlertStore,
    known: impl IntoIterator<Item = (&'a str, NaiveDate)>,
    now: DateTime<Utc>,
) -> Vec<ReminderEvent> {
    if !store.earnings_reminders.enabled {
        return Vec::new();
    }
    let lead = store.earnings_reminders.lead.days();
    // Report and ex-dates are exchange-local, so the window is too.
    let today = alpa_chart::et_date(now);
    let mut seen = store
        .reminders
        .iter()
        .map(ReminderEvent::key)
        .collect::<std::collections::HashSet<_>>();
    let fired = known
        .into_iter()
        .filter_map(|(symbol, release_date)| {
            let window_start = release_date - chrono::Duration::days(lead);
            if today < window_start || today > release_date {
                return None;
            }
            let event = ReminderEvent {
                kind: ReminderKind::Earnings,
                symbol: symbol.to_string(),
                listing: None,
                action_id: String::new(),
                release_date,
                lead_days: lead,
                fired_at: now,
            };
            if !seen.insert(event.key()) {
                return None;
            }
            Some(event)
        })
        .collect::<Vec<_>>();
    store.reminders.extend(fired.iter().cloned());
    store
        .reminders
        .sort_by_key(|event| std::cmp::Reverse(event.fired_at));
    store.reminders.truncate(MAX_REMINDERS);
    fired
}

/// Drop delivery records whose notification never reached the user.
///
/// The reminder is recorded before it is shown, so a desktop that refused
/// the notification would otherwise swallow the announcement for good. The
/// next check sees the same event as due again and tries once more.
pub fn forget_reminders(store: &mut AlertStore, events: &[ReminderEvent]) {
    if events.is_empty() {
        return;
    }
    let keys = events
        .iter()
        .map(ReminderEvent::key)
        .collect::<std::collections::HashSet<_>>();
    store.reminders.retain(|event| !keys.contains(&event.key()));
}

/// Deliver at most one reminder per listing, dividend, ex-date, and lead.
///
/// A revised ex-date produces a new key, so the moved event is announced once
/// on its new schedule; the delivered record for the old date stays as
/// history and never fires again.
pub fn due_dividend_reminders<'a>(
    store: &mut AlertStore,
    known: impl IntoIterator<Item = (&'a str, u64, &'a str, NaiveDate)>,
    now: DateTime<Utc>,
) -> Vec<ReminderEvent> {
    if !store.dividend_reminders.enabled {
        return Vec::new();
    }
    let lead = store.dividend_reminders.lead.days();
    let today = alpa_chart::et_date(now);
    let mut seen = store
        .reminders
        .iter()
        .map(ReminderEvent::key)
        .collect::<std::collections::HashSet<_>>();
    let fired = known
        .into_iter()
        .filter_map(|(symbol, listing, action_id, ex_date)| {
            if action_id.is_empty() {
                return None;
            }
            let window_start = ex_date - chrono::Duration::days(lead);
            if today < window_start || today > ex_date {
                return None;
            }
            let event = ReminderEvent {
                kind: ReminderKind::Dividend,
                symbol: symbol.to_string(),
                listing: Some(listing),
                action_id: action_id.to_string(),
                release_date: ex_date,
                lead_days: lead,
                fired_at: now,
            };
            if !seen.insert(event.key()) {
                return None;
            }
            Some(event)
        })
        .collect::<Vec<_>>();
    store.reminders.extend(fired.iter().cloned());
    store
        .reminders
        .sort_by_key(|event| std::cmp::Reverse(event.fired_at));
    store.reminders.truncate(MAX_REMINDERS);
    fired
}

#[derive(Serialize, Deserialize)]
struct AlertFile {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    next_id: u64,
    #[serde(default)]
    active: Vec<PriceAlert>,
    #[serde(default)]
    history: Vec<AlertEvent>,
    #[serde(default)]
    earnings: EarningsReminderPrefs,
    #[serde(default)]
    dividends: DividendReminderPrefs,
    #[serde(default)]
    reminders: Vec<ReminderEvent>,
}

const fn default_version() -> u32 {
    1
}

pub fn load(options: &ResolveOptions) -> AlertStore {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    let path = paths.root().join("alerts.toml");
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return AlertStore::default(),
        Err(error) => {
            warn!(%error, path = %path.display(), "could not read alerts");
            return AlertStore::default();
        }
    };
    let file = match toml::from_str::<AlertFile>(&raw) {
        Ok(file) => file,
        Err(error) => {
            warn!(%error, path = %path.display(), "ignoring malformed alerts");
            return AlertStore::default();
        }
    };
    if file.version > 3 {
        warn!(version = file.version, "alerts use a newer schema");
    }

    let mut active = file
        .active
        .into_iter()
        .filter(|alert| valid_alert(alert.symbol.as_str(), alert.price))
        .take(MAX_ACTIVE)
        .collect::<Vec<_>>();
    let mut history = file
        .history
        .into_iter()
        .filter(|event| valid_alert(event.symbol.as_str(), event.target) && event.price.is_finite())
        .take(MAX_HISTORY)
        .collect::<Vec<_>>();
    let max_id = active
        .iter()
        .map(|alert| alert.id)
        .chain(history.iter().map(|event| event.id))
        .max()
        .unwrap_or(0);
    let next_id = file.next_id.max(max_id.saturating_add(1)).max(1);
    active.sort_by_key(|alert| alert.id);
    active.dedup_by_key(|alert| alert.id);
    history.sort_by_key(|event| std::cmp::Reverse(event.triggered_at));
    let mut reminders = file
        .reminders
        .into_iter()
        .filter(|event| {
            valid_alert(event.symbol.as_str(), 1.0)
                && matches!(event.lead_days, 1 | 3 | 7)
                && event.release_date.year() > 2000
                && match event.kind {
                    ReminderKind::Earnings => true,
                    ReminderKind::Dividend => {
                        event.listing.is_some() && !event.action_id.is_empty()
                    }
                }
        })
        .take(MAX_REMINDERS)
        .collect::<Vec<_>>();
    reminders.sort_by_key(|event| std::cmp::Reverse(event.fired_at));
    tracing::debug!(
        active = active.len(),
        history = history.len(),
        reminders = reminders.len(),
        "alerts loaded"
    );
    AlertStore {
        active,
        history,
        next_id,
        earnings_reminders: file.earnings,
        dividend_reminders: file.dividends,
        reminders,
    }
}

pub fn save(options: &ResolveOptions, store: &AlertStore) -> storage::Result<()> {
    let paths = Paths::discover(options.config_dir.clone(), options.env.config_dir.clone());
    paths.ensure().map_err(storage::Error::directory)?;
    let file = AlertFile {
        version: 3,
        next_id: store.next_id,
        active: store.active.clone(),
        history: store.history.clone(),
        earnings: store.earnings_reminders.clone(),
        dividends: store.dividend_reminders.clone(),
        reminders: store.reminders.clone(),
    };
    let body = toml::to_string(&file).map_err(|error| storage::Error::encode("alerts", error))?;
    let path = paths.root().join("alerts.toml");
    write_atomic(&path, body.as_bytes()).map_err(|error| storage::Error::write(&path, error))
}

fn valid_alert(symbol: &str, price: f64) -> bool {
    !symbol.is_empty()
        && symbol.len() <= 16
        && symbol.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '.' | '-' | '/')
        })
        && price.is_finite()
        && price > 0.0
}

fn write_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let temporary = path.with_file_name("alerts.toml.tmp");
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
        fs::set_permissions(&temporary, fs::Permissions::from_mode(0o600))?;
    }
    #[cfg(not(unix))]
    {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(body)?;
        file.sync_all()?;
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}

#[cfg(test)]
mod tests;
