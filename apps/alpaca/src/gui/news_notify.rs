//! Rate-limited native delivery of new news stories.
//!
//! The notifier is GTK-free so schedule and payload decisions can be tested.
//! The GTK shell polls it with a short local timer and sends the returned
//! payload through gio::Notification.

use super::news::NewsPrefs;
use super::AppState;
use alpa_domain::NewsArticle;
use chrono::NaiveTime;
use gtk4::gio::prelude::ApplicationExt as _;
use gtk4::glib;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

thread_local! {
    static APP: RefCell<Option<gtk4::Application>> = const { RefCell::new(None) };
}

const MAX_PENDING: usize = 50;

#[derive(Debug, Default)]
pub struct Notifier {
    pending: VecDeque<NewsArticle>,
    last_sent: Option<Instant>,
    recent: VecDeque<Instant>,
    seq: u64,
}

impl Notifier {
    pub fn enqueue(&mut self, stories: Vec<NewsArticle>) {
        for story in stories {
            if self.pending.len() == MAX_PENDING {
                self.pending.pop_front();
            }
            self.pending.push_back(story);
        }
    }

    #[cfg(test)]
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Take one delivery when the schedule allows it. Pending stories are
    /// coalesced into a single notification. They are deliberately dropped
    /// while quiet hours are active: the caller has already marked them seen,
    /// so a stale backlog is never delivered later.
    pub fn take(
        &mut self,
        prefs: &NewsPrefs,
        now: NaiveTime,
        instant: Instant,
    ) -> Option<(String, String, String)> {
        if !prefs.notifications || self.pending.is_empty() {
            return None;
        }
        self.recent
            .retain(|sent| instant.duration_since(*sent) < Duration::from_secs(3_600));
        if super::news::quiet_hours(prefs, now) {
            self.pending.clear();
            return None;
        }
        let gap = Duration::from_secs(prefs.gap_secs);
        if self
            .last_sent
            .is_some_and(|sent| instant.duration_since(sent) < gap)
        {
            return None;
        }
        if self.recent.len() >= prefs.max_per_hour as usize {
            return None;
        }
        let batch = self.pending.drain(..).collect::<Vec<_>>();
        self.seq = self.seq.wrapping_add(1);
        self.last_sent = Some(instant);
        self.recent.push_back(instant);
        let (title, body) = payload(&batch);
        Some((format!("alpacanvas-news-{}", self.seq), title, body))
    }
}

/// Human-readable payload for one batch of stories.
pub fn payload(stories: &[NewsArticle]) -> (String, String) {
    if stories.len() == 1 {
        let story = &stories[0];
        let title = if story.publisher.is_empty() {
            story.headline.clone()
        } else {
            format!("{}: {}", story.publisher, story.headline)
        };
        let body = if story.symbols.is_empty() {
            "New news story".to_string()
        } else {
            story.symbols.join(" ")
        };
        return (title, body);
    }
    let title = format!("{} new news stories", stories.len());
    let body = stories
        .iter()
        .take(3)
        .map(|story| story.headline.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    (title, body)
}

/// Remember the running application so notifications use this registered
/// instance rather than a possibly unset default application.
pub(crate) fn set_app(app: &gtk4::Application) {
    APP.with(|slot| *slot.borrow_mut() = Some(app.clone()));
}

pub(crate) fn application() -> Option<gtk4::Application> {
    APP.with(|slot| slot.borrow().clone())
}

/// Poll the notifier on the GTK main thread and deliver ready payloads.
pub(crate) fn install_timer(state: &std::rc::Rc<std::cell::RefCell<AppState>>) {
    let weak = std::rc::Rc::downgrade(state);
    glib::timeout_add_local(std::time::Duration::from_secs(2), move || {
        let Some(state) = weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        let prefs = state.borrow().news.prefs.clone();
        let payload = {
            let mut state = state.borrow_mut();
            state
                .news
                .notifier
                .take(&prefs, chrono::Local::now().time(), Instant::now())
        };
        if let Some((id, title, body)) = payload {
            if let Some(app) = application() {
                if !app.is_registered() {
                    return glib::ControlFlow::Continue;
                }
                tracing::debug!(%id, "sending news notification");
                let notification = gtk4::gio::Notification::new(&title);
                notification.set_body(Some(&body));
                app.send_notification(Some(&id), &notification);
            }
        }
        glib::ControlFlow::Continue
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn prefs() -> NewsPrefs {
        NewsPrefs {
            notifications: true,
            gap_secs: 60,
            max_per_hour: 6,
            ..NewsPrefs::default()
        }
    }

    fn story(headline: &str) -> NewsArticle {
        NewsArticle {
            id: headline.to_string(),
            source: alpa_domain::NewsSource::Rss,
            publisher: String::new(),
            headline: headline.to_string(),
            summary: String::new(),
            url: None,
            reader_url: None,
            symbols: vec!["AAPL".to_string()],
            published_at: chrono::Utc.timestamp_opt(0, 0).unwrap(),
            image_url: None,
            urgent: false,
            premium: false,
        }
    }

    #[test]
    fn quiet_hours_wrap_across_midnight() {
        let mut config = prefs();
        config.quiet_enabled = true;
        let at = |hour, minute| chrono::NaiveTime::from_hms_opt(hour, minute, 0).unwrap();
        assert!(super::super::news::quiet_hours(&config, at(23, 30)));
        assert!(super::super::news::quiet_hours(&config, at(6, 59)));
        assert!(!super::super::news::quiet_hours(&config, at(7, 0)));
        assert!(super::super::news::quiet_hours(&config, at(22, 0)));
        assert!(!super::super::news::quiet_hours(
            &NewsPrefs::default(),
            at(23, 0)
        ));
    }

    #[test]
    fn disabled_notifications_do_not_deliver() {
        let mut notifier = Notifier::default();
        notifier.enqueue(vec![story("A")]);
        let mut config = prefs();
        config.notifications = false;
        let noon = chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap();
        assert!(notifier.take(&config, noon, Instant::now()).is_none());
        assert_eq!(notifier.pending_count(), 1);
    }

    #[test]
    fn gap_and_hourly_cap_suppress_delivery() {
        let mut notifier = Notifier::default();
        let config = prefs();
        let start = Instant::now() - Duration::from_secs(3_600);
        let noon = chrono::NaiveTime::from_hms_opt(12, 0, 0).unwrap();
        for index in 0..6 {
            let at = start + Duration::from_secs(index * 60);
            notifier.enqueue(vec![story("A")]);
            assert!(notifier.take(&config, noon, at).is_some());
        }
        let crowded = start + Duration::from_secs(360);
        notifier.enqueue(vec![story("B")]);
        assert!(notifier.take(&config, noon, crowded).is_none());
        assert_eq!(notifier.pending_count(), 1);
        let later = start + Duration::from_secs(3_601);
        assert!(notifier.take(&config, noon, later).is_some());
        assert_eq!(notifier.pending_count(), 0);
    }

    #[test]
    fn quiet_hours_clear_pending() {
        let mut notifier = Notifier::default();
        notifier.enqueue(vec![story("A"), story("B")]);
        let mut config = prefs();
        config.quiet_enabled = true;
        let night = chrono::NaiveTime::from_hms_opt(23, 0, 0).unwrap();
        assert!(notifier.take(&config, night, Instant::now()).is_none());
        assert_eq!(notifier.pending_count(), 0);
    }

    #[test]
    fn batches_coalesce_into_one_payload() {
        let (title, body) = payload(&[story("A"), story("B"), story("C"), story("D")]);
        assert_eq!(title, "4 new news stories");
        assert_eq!(body, "A\nB\nC");
    }

    #[test]
    fn prefs_normalize_and_validate_sources() {
        let config = NewsPrefs {
            poll_secs: 1,
            max_per_hour: 999,
            quiet_start: "99:99".to_string(),
            feeds: vec![alpa_feeds::FeedConfig {
                id: "one".to_string(),
                title: String::new(),
                url: "javascript:alert(1)".to_string(),
                enabled: true,
            }],
            ..NewsPrefs::default()
        }
        .normalize();
        assert_eq!(config.poll_secs, 120);
        assert_eq!(config.max_per_hour, 30);
        assert_eq!(config.quiet_start, "22:00");
        assert!(config.feeds.is_empty());
        assert!(super::super::news::NewsSources::default().rss);
    }
}
