//! Immutable replay snapshot and playback state.

use alpa_chart::{ReplayCursor, ReplaySpeed};
use alpa_domain::{Bar, Timeframe};
use std::time::Instant;

/// Live chart viewport restored when replay exits explicitly.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReplayView {
    pub offset: i64,
    pub visible: usize,
    pub price_range: Option<(f64, f64)>,
}

/// One session-only replay. The raw live series remains outside this snapshot.
pub struct ReplaySession {
    pub key: (String, Timeframe),
    pub generation: u64,
    pub snapshot: Vec<Bar>,
    pub cursor: ReplayCursor,
    pub return_view: ReplayView,
    pub playing: bool,
    pub speed: ReplaySpeed,
    next_step: Option<Instant>,
}

impl ReplaySession {
    pub fn new(
        key: (String, Timeframe),
        generation: u64,
        snapshot: Vec<Bar>,
        index: usize,
        return_view: ReplayView,
    ) -> Option<Self> {
        let cursor = ReplayCursor::new(index, snapshot.len())?;
        Some(Self {
            key,
            generation,
            snapshot,
            cursor,
            return_view,
            playing: false,
            speed: ReplaySpeed::One,
            next_step: None,
        })
    }

    pub fn matches(&self, key: &(String, Timeframe)) -> bool {
        self.key.0 == key.0 && self.key.1 == key.1
    }

    pub fn visible_bars(&self) -> &[Bar] {
        &self.snapshot[..self.cursor.visible_len()]
    }

    pub fn cursor_bar(&self) -> &Bar {
        &self.snapshot[self.cursor.index()]
    }

    pub fn pause(&mut self) {
        self.playing = false;
        self.next_step = None;
    }

    pub fn step_forward(&mut self) -> bool {
        self.pause();
        self.cursor.step_forward()
    }

    pub fn step_backward(&mut self) -> bool {
        self.pause();
        self.cursor.step_backward()
    }

    pub fn set_playing(&mut self, playing: bool, now: Instant) -> bool {
        if !playing {
            self.pause();
            return true;
        }
        if self.cursor.at_end() {
            self.pause();
            return false;
        }
        self.playing = true;
        self.next_step = Some(now + self.speed.interval());
        true
    }

    pub fn set_speed(&mut self, speed: ReplaySpeed, now: Instant) {
        self.speed = speed;
        if self.playing {
            self.next_step = Some(now + speed.interval());
        }
    }

    /// Advance at most one bar when the current playback interval elapses.
    /// Returns true when controls or the chart need synchronization.
    pub fn timer_tick(&mut self, now: Instant) -> bool {
        if !self.playing {
            return false;
        }
        let Some(due) = self.next_step else {
            self.pause();
            return true;
        };
        if now < due {
            return false;
        }
        self.cursor.step_forward();
        if self.cursor.at_end() {
            self.pause();
        } else {
            self.next_step = Some(now + self.speed.interval());
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use rust_decimal::Decimal;
    use std::time::Duration;

    fn bars() -> Vec<Bar> {
        (0..4)
            .map(|index| Bar {
                time: Utc
                    .with_ymd_and_hms(2026, 12, 1, 13, 30 + index, 0)
                    .unwrap(),
                open: Decimal::from(index),
                high: Decimal::from(index),
                low: Decimal::from(index),
                close: Decimal::from(index),
                volume: 1,
                trade_count: None,
                vwap: None,
            })
            .collect()
    }

    fn view() -> ReplayView {
        ReplayView {
            offset: 20,
            visible: 100,
            price_range: Some((10.0, 20.0)),
        }
    }

    fn session(index: usize) -> ReplaySession {
        ReplaySession::new(
            ("AAPL".to_string(), Timeframe::Min1),
            7,
            bars(),
            index,
            view(),
        )
        .expect("session")
    }

    #[test]
    fn visible_prefix_tracks_the_cursor_without_mutating_the_snapshot() {
        let mut raw = bars();
        let snapshot = raw.clone();
        let mut session = ReplaySession::new(
            ("AAPL".to_string(), Timeframe::Min1),
            1,
            snapshot,
            1,
            view(),
        )
        .unwrap();
        raw[0].close = Decimal::from(999);
        assert_eq!(session.visible_bars().len(), 2);
        assert_eq!(session.visible_bars()[0].close, Decimal::ZERO);
        assert!(session.step_forward());
        assert_eq!(session.visible_bars().len(), 3);
        assert!(session.step_backward());
        assert_eq!(session.visible_bars().len(), 2);
        assert_eq!(session.snapshot.len(), 4);
        assert_eq!(session.generation, 1);
    }

    #[test]
    fn manual_steps_pause_and_respect_boundaries() {
        let mut session = session(0);
        let now = Instant::now();
        assert!(session.set_playing(true, now));
        assert!(!session.step_backward());
        assert!(!session.playing);
        assert!(session.step_forward());
        assert_eq!(session.cursor.index(), 1);
        assert!(!session.playing);
    }

    #[test]
    fn timer_advances_only_when_due_and_pauses_at_the_end() {
        let mut session = session(2);
        let now = Instant::now();
        assert!(session.set_playing(true, now));
        assert!(!session.timer_tick(now + Duration::from_millis(999)));
        assert!(session.timer_tick(now + Duration::from_secs(1)));
        assert_eq!(session.cursor.index(), 3);
        assert!(!session.playing);
        assert!(!session.set_playing(true, now));
        assert!(!session.timer_tick(now + Duration::from_secs(10)));
    }

    #[test]
    fn speed_changes_reschedule_a_running_timer() {
        let mut session = session(0);
        let now = Instant::now();
        session.set_speed(ReplaySpeed::Four, now);
        assert!(session.set_playing(true, now));
        assert!(!session.timer_tick(now + Duration::from_millis(249)));
        assert!(session.timer_tick(now + Duration::from_millis(250)));
        assert_eq!(session.cursor.index(), 1);
        session.set_speed(ReplaySpeed::Half, now);
        assert!(!session.timer_tick(now + Duration::from_millis(500)));
    }
}
