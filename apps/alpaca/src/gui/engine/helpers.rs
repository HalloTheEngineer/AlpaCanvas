//! Small auth and retry helpers shared by engine modules.

use super::types::{ChartSelection, Command, Update};
use alpa_client::Error;
use async_channel::{Receiver, Sender};

pub(super) async fn send_auth(updates: &Sender<Update>, error: &Error) {
    let _ = updates
        .send(Update::AuthError {
            message: error.to_string(),
            hint: error.hint().map(str::to_string),
        })
        .await;
}

pub(super) async fn wait_for_retry(
    commands: &Receiver<Command>,
    selection: &mut ChartSelection,
) -> bool {
    loop {
        match commands.recv().await {
            Ok(Command::Retry) | Ok(Command::Reauthenticate) => return true,
            Ok(Command::Stop) | Err(_) => return false,
            Ok(Command::Select(next)) => *selection = next,
            _ => {}
        }
    }
}
