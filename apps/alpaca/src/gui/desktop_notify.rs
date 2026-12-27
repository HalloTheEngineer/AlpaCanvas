//! Desktop notifications through the freedesktop notification service.
//!
//! `gtk4::Application::default()` is `Default`, not "the running application":
//! it builds a new, unregistered `Application`, so `is_registered()` was always
//! false, every notify path returned early, and the dialog reported a missing
//! service even where one was running.
//!
//! The service interface is called directly instead. That needs no registered
//! application, works with KDE, GNOME, and Xfce alike, and returns the
//! notification id, so a caller can report what actually happened.

use gtk4::gio;
use gtk4::gio::prelude::*;
use gtk4::glib::{self, variant::ToVariant};
use std::collections::HashMap;

const SERVICE: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
const INTERFACE: &str = "org.freedesktop.Notifications";
const APP_NAME: &str = "AlpaCanvas";
/// The desktop file name, which is what the notification picks its icon from.
const APP_ICON: &str = "markets.alphacanvas.AlpaCanvas";
/// A notification call is local. A service that does not answer within this
/// time is broken, and blocking the window longer is worse than a message.
const TIMEOUT_MS: i32 = 3_000;

fn proxy() -> Result<gio::DBusProxy, String> {
    gio::DBusProxy::for_bus_sync(
        gio::BusType::Session,
        // Let the bus start the service: a notification daemon may simply not
        // be running yet. With no service at all this fails and says so.
        gio::DBusProxyFlags::NONE,
        None,
        SERVICE,
        PATH,
        INTERFACE,
        None::<&gio::Cancellable>,
    )
    .map_err(|error| format!("no desktop notification service: {error}"))
}

/// Show one desktop notification and return the id the service assigned.
///
/// An error means the user saw nothing, so a caller must not record the event
/// as delivered.
pub(crate) fn send(summary: &str, body: &str) -> Result<u32, String> {
    let proxy = proxy()?;
    let hints: HashMap<String, glib::Variant> = HashMap::new();
    let args = (
        APP_NAME,
        0u32,
        APP_ICON,
        summary,
        body,
        Vec::<String>::new(),
        hints,
        -1i32,
    )
        .to_variant();
    let reply = proxy
        .call_sync(
            "Notify",
            Some(&args),
            gio::DBusCallFlags::NONE,
            TIMEOUT_MS,
            None::<&gio::Cancellable>,
        )
        .map_err(|error| format!("the notification service refused the call: {error}"))?;
    reply
        .child_value(0)
        .get::<u32>()
        .ok_or_else(|| "the notification service returned no id".to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "sends a visible test alert on the desktop session bus"]
    fn desktop_session_accepts_a_test_alert() {
        let id = super::send(
            "AlpaCanvas test alert",
            "Desktop notifications are connected.",
        )
        .expect("desktop notification service accepted the alert");
        assert_ne!(id, 0);
        println!("Desktop notification accepted (id {id})");
    }
}
