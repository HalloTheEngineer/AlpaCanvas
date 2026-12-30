//! Coalesce tab commits and flush the latest viewport when closing the window.

use super::super::workspace::WorkspaceFile;
use super::{TabHost, HOST};
use gtk4::glib;
use gtk4::prelude::*;
use std::rc::Rc;
use tracing::warn;

use super::super::workspace::saved_tab;
use gtk4::{ButtonsType, MessageDialog, MessageType, ResponseType};
use std::time::Duration;

const SAVE_DELAY: Duration = Duration::from_millis(150);

impl TabHost {
    pub(super) fn save(self: &Rc<Self>) {
        let file = self.workspace_snapshot();
        self.cancel_save();
        let weak = Rc::downgrade(self);
        let source = glib::timeout_add_local_once(SAVE_DELAY, move || {
            if let Some(host) = weak.upgrade() {
                host.workspace_save.take();
                let _ = host.write_workspace(&file);
            }
        });
        self.workspace_save.replace(Some(source));
    }

    fn workspace_snapshot(&self) -> WorkspaceFile {
        self.capture();
        self.workspace_revision
            .set(self.workspace_revision.get().wrapping_add(1));
        let set = self.set.borrow();
        self.recent_tabs.borrow_mut().record(&set);
        WorkspaceFile {
            tabs: set.tabs().iter().map(saved_tab).collect(),
            active: set.active_index(),
            recent_symbols: self.recent.borrow().clone(),
        }
    }

    fn cancel_save(&self) {
        if let Some(source) = self.workspace_save.take() {
            source.remove();
        }
    }

    fn write_workspace(&self, file: &WorkspaceFile) -> Result<(), String> {
        let result = file.save(&self.ctx.options);
        self.strip.set_save_error(
            result
                .as_ref()
                .err()
                .map(|error| error.to_string())
                .as_deref(),
        );
        if let Err(error) = &result {
            warn!(%error, "could not save workspace");
        }
        result.map_err(|error| error.to_string())
    }

    fn confirm_close(self: &Rc<Self>, error: &str) {
        let dialog = MessageDialog::builder()
            .transient_for(&self.ctx.window)
            .modal(true)
            .message_type(MessageType::Warning)
            .buttons(ButtonsType::Cancel)
            .text("Could not save the workspace")
            .secondary_text(format!(
                "{error}\nCancel to keep the workspace open and try again."
            ))
            .build();
        dialog.add_button("Close Without Saving", ResponseType::Accept);
        dialog.set_default_response(ResponseType::Cancel);
        let weak = Rc::downgrade(self);
        dialog.connect_response(move |dialog, response| {
            dialog.close();
            if response == ResponseType::Accept {
                if let Some(host) = weak.upgrade() {
                    host.close_without_saving.set(true);
                    host.ctx.window.close();
                }
            }
        });
        dialog.present();
    }
}

/// Save before the layout close handler shuts down the data engine.
pub(crate) fn flush_before_close() -> bool {
    let host = HOST.with(|slot| slot.borrow().clone());
    let Some(host) = host else { return true };
    if host.close_without_saving.replace(false) {
        return true;
    }
    host.cancel_recent();
    host.cancel_save();
    match host.write_workspace(&host.workspace_snapshot()) {
        Ok(()) => true,
        Err(error) => {
            host.confirm_close(&error);
            false
        }
    }
}
