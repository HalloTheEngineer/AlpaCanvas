//! Configurable latest-candle offset and tab-relative viewport conversion.

use crate::gui::AppState;

/// Stored preferences are non-negative; malformed older values behave as zero.
pub(crate) fn normalized(offset: i64) -> i64 {
    offset.max(0)
}

/// Actual viewport offset that leaves the requested blank slots on the right.
pub(crate) fn latest(offset: i64) -> i64 {
    -normalized(offset)
}

/// Convert a tab-relative offset to the actual viewport offset.
pub(crate) fn actual(relative: i64, offset: i64) -> i64 {
    relative.saturating_sub(normalized(offset))
}

/// Convert an actual viewport offset to a tab-relative offset.
pub(crate) fn relative(actual: i64, offset: i64) -> i64 {
    actual.saturating_add(normalized(offset))
}

/// Preserve the relative position when the global preference changes.
pub(crate) fn rebase(actual: i64, old: i64, new: i64) -> i64 {
    relative(actual, old).saturating_sub(normalized(new))
}

/// Include right-side blank slots when fitting all loaded bars.
pub(crate) fn fit_len(len: usize, offset: i64) -> usize {
    let extra = usize::try_from(normalized(offset)).unwrap_or(usize::MAX);
    len.saturating_add(extra)
}

/// Change the preference while preserving the current and Replay return views.
/// Callers cancel viewport motion when the preference changes.
pub(crate) fn set(state: &mut AppState, value: i64) -> bool {
    let next = normalized(value);
    if state.chart_prefs.candle_offset == next {
        return false;
    }
    let previous = normalized(state.chart_prefs.candle_offset);
    state.chart_prefs.candle_offset = next;
    state.viewport.offset = rebase(state.viewport.offset, previous, next);
    if let Some(replay) = state.replay.session.as_mut() {
        replay.return_view.offset = rebase(replay.return_view.offset, previous, next);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_preserves_the_existing_viewport() {
        assert_eq!(latest(0), 0);
        assert_eq!(latest(-10), 0);
        assert_eq!(actual(37, 0), 37);
        assert_eq!(relative(-23, 0), -23);
        assert_eq!(fit_len(260, 0), 260);
        assert_eq!(fit_len(260, -10), 260);
    }

    #[test]
    fn positive_offsets_round_trip_relative_positions() {
        assert_eq!(latest(10), -10);
        assert_eq!(actual(0, 10), -10);
        assert_eq!(relative(-10, 10), 0);
        assert_eq!(actual(7, 10), -3);
        assert_eq!(relative(-3, 10), 7);
        assert_eq!(fit_len(260, 10), 270);
    }

    #[test]
    fn changing_the_preference_preserves_the_relative_position() {
        let rebased = rebase(-3, 10, 15);
        assert_eq!(rebased, -8);
        assert_eq!(relative(rebased, 15), 7);
        assert_eq!(rebase(rebased, 15, 10), -3);
        assert_eq!(rebase(0, 0, 10), -10);
    }

    #[test]
    fn extreme_values_saturate_without_panicking() {
        assert_eq!(latest(i64::MAX), -i64::MAX);
        assert_eq!(actual(i64::MIN, i64::MAX), i64::MIN);
        assert_eq!(relative(i64::MAX, i64::MAX), i64::MAX);
        assert_eq!(fit_len(usize::MAX, i64::MAX), usize::MAX);
    }
}
