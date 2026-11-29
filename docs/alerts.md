# Price alerts

![Price alerts dialog](alerts.png)

Alerts are local and one-shot. AlpaCanvas checks them only while the desktop
app is running.

## Create an alert

Open the bell button in the title bar, or press `A`.

- **Symbol**: must already be in the watchlist.
- **Condition**: price is above or below the target.
- **Target**: a positive price.

The price field starts at the latest close for the selected symbol. Press
Enter in the price field, or click **Add alert**.

Alerts are evaluated from live trades, quote refreshes, and chart-bar
refreshes. A triggered alert is removed from the active list and added to the
history.

## Notifications

When an alert triggers:

- a desktop notification is sent when the session supports it
- the status bar shows the trigger and last price
- the alert moves from **Active** to **Triggered** in the dialog

The dialog refreshes every two seconds while it is open. **Test alert** sends
a test desktop notification using the selected symbol and its latest price; if
the session has no notification service, the dialog says so.

## History and persistence

The last 50 triggered alerts are kept. **Clear history** removes them.

Alerts are stored in `~/.config/alpa/alerts.toml` (or under
`ALPA_CONFIG_DIR`):

- owner-only permissions (`0600`)
- versioned schema
- up to 100 active alerts and 50 history entries
- active alerts, history, and the next numeric id

No credentials or order data are stored.

## Limitations

- Alerts are one-shot; recreate one to keep watching a level.
- Conditions are evaluated on the latest observed price, not on a strict
  crossing from one side to the other.
- Percent-change alerts and server-side alerts are not implemented.
- The desktop app must be running; the CLI does not evaluate alerts.
- The selected symbol is checked on live trades; other watchlist symbols are
  checked on quote refreshes (about 20–60 seconds), so their alerts can fire
  later than a live tick.
- Desktop notifications require a notification daemon. The in-app status bar
  and history still work without one.
