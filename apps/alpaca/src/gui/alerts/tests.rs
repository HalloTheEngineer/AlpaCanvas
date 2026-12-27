//! Alert and reminder model tests.

use super::*;
use alpa_client::{Backend, EnvSnapshot};
use chrono::TimeZone;

fn options(dir: &std::path::Path) -> ResolveOptions {
    ResolveOptions {
        profile: None,
        config_dir: Some(dir.to_path_buf()),
        backend: Backend::File,
        env: EnvSnapshot::default(),
    }
}

fn now() -> DateTime<Utc> {
    DateTime::from_timestamp(1_763_704_800, 0).unwrap()
}

#[test]
fn above_and_below_trigger_once() {
    let mut store = AlertStore::default();
    store.add("SPY", AlertCondition::Above, 600.0, now());
    store.add("SPY", AlertCondition::Below, 400.0, now());
    store.add("QQQ", AlertCondition::Above, 500.0, now());

    let events = check(&mut store, "SPY", 601.0, now(), now());
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].target, 600.0);
    assert_eq!(store.active.len(), 2);
    assert!(check(&mut store, "SPY", 602.0, now(), now()).is_empty());
}

#[test]
fn old_trades_do_not_consume_a_new_alert() {
    let mut store = AlertStore::default();
    store.add("SPY", AlertCondition::Above, 600.0, now());
    let old = now() - chrono::TimeDelta::minutes(1);
    assert!(check(&mut store, "SPY", 605.0, old, now()).is_empty());
    let next = now() + chrono::TimeDelta::minutes(1);
    assert_eq!(check(&mut store, "SPY", 606.0, next, next).len(), 1);
}

#[test]
fn history_is_newest_first_and_capped() {
    let mut store = AlertStore::default();
    for index in 0..(MAX_HISTORY + 5) {
        store.add("SPY", AlertCondition::Above, 1.0, now());
        let events = check(&mut store, "SPY", 2.0 + index as f64, now(), now());
        assert_eq!(events.len(), 1);
    }
    assert_eq!(store.history.len(), MAX_HISTORY);
    assert!(store.history[0].price > store.history[1].price);
}

#[test]
fn alerts_round_trip_and_allocate_ids() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let mut store = AlertStore::default();
    let alert = store.add("SPY", AlertCondition::Above, 600.0, now());
    assert_eq!(alert.id, 1);
    save(&options, &store).unwrap();

    let mut loaded = load(&options);
    assert_eq!(loaded.active.len(), 1);
    assert_eq!(loaded.next_id, 2);
    let next = loaded.add("QQQ", AlertCondition::Below, 100.0, now());
    assert_eq!(next.id, 2);
}

#[test]
fn malformed_alerts_fall_back_to_empty() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    std::fs::write(dir.path().join("alerts.toml"), "not = [valid").unwrap();
    assert!(load(&options).active.is_empty());
}

fn date(value: &str) -> NaiveDate {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").unwrap()
}

#[test]
fn earnings_reminders_fire_once_inside_the_lead_window() {
    let mut store = AlertStore {
        earnings_reminders: EarningsReminderPrefs {
            enabled: true,
            lead: ReminderLead::ThreeDays,
        },
        ..AlertStore::default()
    };
    let release = date("2027-02-24");
    // Outside the window: too early and already reported.
    assert!(due_reminders(
        &mut store,
        [("AAOI", release)],
        now() - chrono::TimeDelta::days(10)
    )
    .is_empty());
    let early = Utc.with_ymd_and_hms(2027, 2, 19, 12, 0, 0).unwrap();
    assert!(due_reminders(&mut store, [("AAOI", release)], early).is_empty());
    let late = Utc.with_ymd_and_hms(2027, 2, 25, 12, 0, 0).unwrap();
    assert!(due_reminders(&mut store, [("AAOI", release)], late).is_empty());
    // Inside the window it fires exactly once.
    let inside = Utc.with_ymd_and_hms(2027, 2, 22, 12, 0, 0).unwrap();
    let fired = due_reminders(&mut store, [("AAOI", release)], inside);
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].lead_days, 3);
    assert!(due_reminders(&mut store, [("AAOI", release)], inside).is_empty());
}

#[test]
fn dividend_reminders_fire_once_and_keep_their_listing() {
    let mut store = AlertStore {
        dividend_reminders: DividendReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneDay,
        },
        ..AlertStore::default()
    };
    let ex_date = date("2026-11-12");
    let inside = Utc.with_ymd_and_hms(2026, 11, 11, 12, 0, 0).unwrap();
    let fired = due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", ex_date)],
        inside,
    );
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].kind, ReminderKind::Dividend);
    assert_eq!(fired[0].listing, Some(913_256_135));
    assert_eq!(fired[0].action_id, "42153566");
    // The same dividend is not announced again.
    assert!(due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", ex_date)],
        inside
    )
    .is_empty());
    // A dividend on another venue is a different reminder.
    assert_eq!(
        due_dividend_reminders(
            &mut store,
            [("AAPL", 913_257_561, "42153566", ex_date)],
            inside
        )
        .len(),
        1
    );
}

#[test]
fn a_revised_ex_date_is_announced_on_its_new_schedule() {
    let mut store = AlertStore {
        dividend_reminders: DividendReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneWeek,
        },
        ..AlertStore::default()
    };
    let today = Utc.with_ymd_and_hms(2026, 11, 5, 12, 0, 0).unwrap();
    assert_eq!(
        due_dividend_reminders(
            &mut store,
            [("AAPL", 913_256_135, "42153566", date("2026-11-12"))],
            today
        )
        .len(),
        1
    );
    // The ex-date moves inside the same lead window: a new key, one more
    // reminder, and the old date never fires again.
    assert_eq!(
        due_dividend_reminders(
            &mut store,
            [("AAPL", 913_256_135, "42153566", date("2026-11-09"))],
            today
        )
        .len(),
        1
    );
    assert!(due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", date("2026-11-12"))],
        today
    )
    .is_empty());
}

#[test]
fn a_reminder_that_was_not_shown_is_due_again() {
    let mut store = AlertStore {
        dividend_reminders: DividendReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneDay,
        },
        ..AlertStore::default()
    };
    let ex_date = date("2026-11-12");
    let inside = Utc.with_ymd_and_hms(2026, 11, 11, 12, 0, 0).unwrap();
    let events = due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", ex_date)],
        inside,
    );
    assert_eq!(events.len(), 1);
    // Recording the delivery happens before the notification; a desktop that
    // refused it must not swallow the announcement.
    assert!(due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", ex_date)],
        inside
    )
    .is_empty());
    forget_reminders(&mut store, &events);
    assert!(store.reminders.is_empty());
    assert_eq!(
        due_dividend_reminders(
            &mut store,
            [("AAPL", 913_256_135, "42153566", ex_date)],
            inside,
        )
        .len(),
        1
    );
}

#[test]
fn a_delivered_dividend_is_not_repeated_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let mut store = AlertStore {
        dividend_reminders: DividendReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneDay,
        },
        ..AlertStore::default()
    };
    let ex_date = date("2026-11-12");
    let inside = Utc.with_ymd_and_hms(2026, 11, 11, 12, 0, 0).unwrap();
    assert_eq!(
        due_dividend_reminders(
            &mut store,
            [("AAPL", 913_256_135, "42153566", ex_date)],
            inside
        )
        .len(),
        1
    );
    save(&options, &store).unwrap();

    // A fresh process loads the delivery and stays quiet.
    let mut loaded = load(&options);
    assert_eq!(loaded.reminders.len(), 1);
    assert_eq!(loaded.reminders[0].kind, ReminderKind::Dividend);
    assert!(loaded.dividend_reminders.enabled);
    assert!(due_dividend_reminders(
        &mut loaded,
        [("AAPL", 913_256_135, "42153566", ex_date)],
        inside
    )
    .is_empty());
}

#[test]
fn a_rescheduled_ex_date_announces_once_under_the_new_date() {
    let mut store = AlertStore {
        dividend_reminders: DividendReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneDay,
        },
        ..AlertStore::default()
    };
    let inside = Utc.with_ymd_and_hms(2026, 11, 19, 12, 0, 0).unwrap();
    let original = date("2026-11-19");
    assert_eq!(
        due_dividend_reminders(
            &mut store,
            [("AAPL", 913_256_135, "42153566", original)],
            inside
        )
        .len(),
        1
    );
    // The calendar moves the same dividend one day later: the delivery key
    // changes, so the new date is announced and the old one is not repeated.
    let moved = date("2026-11-20");
    let row = ("AAPL", 913_256_135, "42153566", moved);
    assert_eq!(due_dividend_reminders(&mut store, [row], inside).len(), 1);
    assert!(due_dividend_reminders(&mut store, [row], inside).is_empty());
    assert!(due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", original)],
        inside
    )
    .is_empty());
}

#[test]
fn dividend_reminders_are_off_by_default_and_skip_nameless_rows() {
    let mut store = AlertStore::default();
    let ex_date = date("2026-11-12");
    let inside = Utc.with_ymd_and_hms(2026, 11, 12, 12, 0, 0).unwrap();
    assert!(due_dividend_reminders(
        &mut store,
        [("AAPL", 913_256_135, "42153566", ex_date)],
        inside
    )
    .is_empty());
    store.dividend_reminders.enabled = true;
    assert!(
        due_dividend_reminders(&mut store, [("AAPL", 913_256_135, "", ex_date)], inside).is_empty()
    );
}

#[test]
fn a_moved_release_date_earns_a_new_reminder() {
    let mut store = AlertStore {
        earnings_reminders: EarningsReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneDay,
        },
        ..AlertStore::default()
    };
    let today = Utc.with_ymd_and_hms(2027, 2, 24, 12, 0, 0).unwrap();
    assert_eq!(
        due_reminders(&mut store, [("AAOI", date("2027-02-24"))], today).len(),
        1
    );
    assert_eq!(
        due_reminders(&mut store, [("AAOI", date("2027-02-26"))], today).len(),
        0
    );
    assert_eq!(
        due_reminders(
            &mut store,
            [("AAOI", date("2027-02-26"))],
            Utc.with_ymd_and_hms(2027, 2, 25, 12, 0, 0).unwrap()
        )
        .len(),
        1
    );
}

#[test]
fn disabled_reminders_never_fire() {
    let mut store = AlertStore::default();
    let today = Utc.with_ymd_and_hms(2027, 2, 24, 12, 0, 0).unwrap();
    assert!(due_reminders(&mut store, [("AAOI", date("2027-02-24"))], today).is_empty());
    assert!(store.reminders.is_empty());
}

#[test]
fn reminder_settings_and_delivery_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let options = options(dir.path());
    let mut store = AlertStore {
        earnings_reminders: EarningsReminderPrefs {
            enabled: true,
            lead: ReminderLead::OneWeek,
        },
        ..AlertStore::default()
    };
    let today = Utc.with_ymd_and_hms(2027, 2, 24, 12, 0, 0).unwrap();
    due_reminders(&mut store, [("AAOI", date("2027-02-24"))], today);
    save(&options, &store).unwrap();
    let loaded = load(&options);
    assert!(loaded.earnings_reminders.enabled);
    assert_eq!(loaded.earnings_reminders.lead, ReminderLead::OneWeek);
    assert_eq!(loaded.reminders.len(), 1);
    assert_eq!(loaded.reminders[0].symbol, "AAOI");
}

#[test]
fn remove_and_clear_history() {
    let mut store = AlertStore::default();
    let alert = store.add("SPY", AlertCondition::Above, 600.0, now());
    assert!(store.remove(alert.id));
    assert!(!store.remove(alert.id));
    store.history.push(AlertEvent {
        id: 99,
        symbol: "SPY".to_string(),
        condition: AlertCondition::Above,
        target: 600.0,
        price: 601.0,
        triggered_at: now(),
    });
    store.clear_history();
    assert!(store.history.is_empty());
}
