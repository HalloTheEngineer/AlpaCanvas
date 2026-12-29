//! Replay mode: the session, whether a bar is being picked, and the request
//! generation that discards stale snapshots.

use crate::gui::replay::ReplaySession;

#[derive(Default)]
pub struct ReplayState {
    pub session: Option<ReplaySession>,
    /// Armed after "Replay" is pressed, until a bar is chosen or Esc.
    pub armed: bool,
    pub generation: u64,
}
