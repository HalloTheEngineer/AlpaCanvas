//! Pure Bar Replay cursor, speed, and viewport calculations.

use std::time::Duration;

/// A cursor into an immutable snapshot of loaded bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReplayCursor {
    index: usize,
    len: usize,
}

impl ReplayCursor {
    pub fn new(index: usize, len: usize) -> Option<Self> {
        (len > 0 && index < len).then_some(Self { index, len })
    }

    pub fn index(self) -> usize {
        self.index
    }

    pub fn visible_len(self) -> usize {
        self.index + 1
    }

    pub fn at_start(self) -> bool {
        self.index == 0
    }

    pub fn at_end(self) -> bool {
        self.index + 1 == self.len
    }

    pub fn step_forward(&mut self) -> bool {
        if self.at_end() {
            return false;
        }
        self.index += 1;
        true
    }

    pub fn step_backward(&mut self) -> bool {
        if self.at_start() {
            return false;
        }
        self.index -= 1;
        true
    }
}

/// Playback rates supported by the desktop controls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ReplaySpeed {
    Half,
    #[default]
    One,
    Two,
    Four,
}

impl ReplaySpeed {
    pub const ALL: [Self; 4] = [Self::Half, Self::One, Self::Two, Self::Four];

    pub fn label(self) -> &'static str {
        match self {
            Self::Half => "0.5×",
            Self::One => "1×",
            Self::Two => "2×",
            Self::Four => "4×",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|speed| speed.label() == raw.trim())
    }

    pub fn interval(self) -> Duration {
        match self {
            Self::Half => Duration::from_secs(2),
            Self::One => Duration::from_secs(1),
            Self::Two => Duration::from_millis(500),
            Self::Four => Duration::from_millis(250),
        }
    }
}

/// Rebase an offset when the display series becomes a prefix or grows again.
///
/// Offsets count back from the newest display bar. Preserving the raw first
/// slot across the length change keeps the visible window stationary on entry.
pub fn rebase_offset(old_len: usize, new_len: usize, visible: usize, offset: i64) -> i64 {
    let visible = visible.max(1) as i128;
    let first = old_len as i128 - offset as i128 - visible;
    let rebased = new_len as i128 - first - visible;
    rebased.clamp(i64::MIN as i128, i64::MAX as i128) as i64
}

/// Offset for entering replay at a loaded bar. Visible selections preserve
/// the current window; out-of-view selections put the cursor at the right edge.
pub fn entry_offset(old_len: usize, index: usize, visible: usize, offset: i64) -> i64 {
    entry_offset_with_default(old_len, index, visible, offset, 0)
}

/// Offset for entering replay with a configurable latest-bar position.
/// Visible selections preserve the current window; out-of-view selections use
/// `default_offset`, which is negative when right-side blank slots are requested.
pub fn entry_offset_with_default(
    old_len: usize,
    index: usize,
    visible: usize,
    offset: i64,
    default_offset: i64,
) -> i64 {
    let visible = visible.max(1);
    let first = old_len as i128 - offset as i128 - visible as i128;
    let cursor = index as i128;
    if cursor < first || cursor >= first + visible as i128 {
        default_offset
    } else {
        rebase_offset(old_len, index.saturating_add(1), visible, offset)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn first_slot(len: usize, visible: usize, offset: i64) -> i128 {
        len as i128 - offset as i128 - visible.max(1) as i128
    }

    #[test]
    fn cursor_steps_and_stops_at_both_boundaries() {
        let mut cursor = ReplayCursor::new(1, 3).expect("cursor");
        assert!(cursor.step_backward());
        assert!(cursor.at_start());
        assert!(!cursor.step_backward());
        assert!(cursor.step_forward());
        assert!(cursor.step_forward());
        assert!(cursor.at_end());
        assert!(!cursor.step_forward());
        assert_eq!(cursor.visible_len(), 3);
        assert!(ReplayCursor::new(0, 0).is_none());
        assert!(ReplayCursor::new(3, 3).is_none());
    }

    #[test]
    fn rebasing_preserves_the_first_slot_with_blank_padding() {
        for (old_len, new_len, visible, offset) in [
            (1_000, 551, 100, 400),
            (100, 51, 140, 0),
            (20, 1, 140, -500),
            (5_000, 2_500, 2_000, 1_000),
        ] {
            let before = first_slot(old_len, visible, offset);
            let rebased = rebase_offset(old_len, new_len, visible, offset);
            assert_eq!(first_slot(new_len, visible, rebased), before);
        }
    }

    #[test]
    fn entry_shows_out_of_view_cursor_without_moving_visible_selections() {
        assert_eq!(entry_offset(261, 100, 140, 0), 0);
        let offset = entry_offset(261, 150, 140, 0);
        assert_eq!(first_slot(151, 140, offset), 121);
    }

    #[test]
    fn out_of_view_entry_honors_the_configured_latest_offset() {
        assert_eq!(entry_offset_with_default(261, 100, 140, 0, -10), -10);
        assert_eq!(entry_offset(261, 100, 140, 0), 0);

        let visible = entry_offset_with_default(261, 150, 140, -10, -10);
        assert_eq!(first_slot(151, 140, visible), 131);
    }

    #[test]
    fn speeds_have_stable_labels_and_intervals() {
        for speed in ReplaySpeed::ALL {
            assert_eq!(ReplaySpeed::parse(speed.label()), Some(speed));
            assert!(!speed.interval().is_zero());
        }
        assert_eq!(ReplaySpeed::Half.interval(), Duration::from_secs(2));
        assert_eq!(ReplaySpeed::One.interval(), Duration::from_secs(1));
        assert_eq!(ReplaySpeed::Two.interval(), Duration::from_millis(500));
        assert_eq!(ReplaySpeed::Four.interval(), Duration::from_millis(250));
        assert_eq!(ReplaySpeed::parse("8×"), None);
    }
}
