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

Alerts use timestamped trades from the live feed or quote refreshes. Cached
prices, chart bars, and trades that predate the alert cannot trigger it. A
triggered alert is removed from the active list and added to the history.

## Earnings reminders

![Earnings reminder controls in the alerts dialog](alerts-reminders.png)

The same dialog can remind you before scheduled earnings for every watchlist
symbol. Turn on **Earnings reminders** and pick **1 day**, **3 days**, or **1
week** before the report. The date comes from the same calendar that fills the
watchlist **Next** column: Finnhub with the Screener key, or the anonymous Webull
guest calendar when that capability is on.

- A reminder fires once per symbol, release date, and lead time. It is checked
  once a minute while the app runs, so opening the app late still notifies you
  as long as the report has not happened yet.
- If a release date moves, the new date is a new reminder. A failed calendar
  refresh never invents a date or repeats an old reminder.
- Delivery is recorded in `alerts.toml`, so restarting the app does not notify
  twice. Reports dated in the past are skipped.
- The notification names the report date and the available EPS and revenue
  estimates. The status bar shows the most recent reminder.
- Webull is opt-in: without `ALPA_WEBULL=on` (or `ALPA_WEBULL=earnings`)
  the calendar and the reminders stay idle. Existing delivery history is kept.
- A reminder needs a schedule fetched within the last 48 hours. Older cached
  dates stay visible in the watchlist column, but the app does not announce a
  date that may have moved since the last successful refresh.

## Dividend reminders

**Dividend reminders** is a separate, default-off switch with the same **1
day**, **3 days**, and **1 week** lead choices. The ex-date comes from the
Webull guest corporate-action calendar, fetched for every watchlist symbol.

- Each reminder is keyed by symbol, listing, dividend id, ex-date, and lead
  time, so two venues that share a symbol stay apart and a restart never
  repeats a delivery.
- A revised ex-date is announced once on its new schedule; the earlier
  delivery remains in the history and does not fire again.
- The lead window uses exchange-local (New York) dates, matching the ex-date
  the calendar reports.
- The watchlist dividend calendar is fetched only while this switch is on;
  enabling it starts a request, disabling it stops future ones and keeps the
  last dates as context. Only the dividend pass is requested: split events are
  not fetched for reminders and cannot reach them.
- A reminder needs an ex-date fetched within the last 48 hours. An older cached
  date is not announced, because the dividend may have moved.
- A failed refresh keeps the last dates in memory, reports the error, and does
  not suppress an existing reminder or invent a new one.
- Splits are not announced yet: revised split dates and ratios are not yet
  matched reliably enough to the same announced event.

## Notifications

When an alert triggers:

- a desktop notification is sent when the session supports it
- the status bar shows the trigger and last price
- the alert moves from **Active** to **Triggered** in the dialog

Notifications are sent through the freedesktop notification service
(`org.freedesktop.Notifications`), so they work with KDE, GNOME, Xfce, and
any other daemon on the session bus, and the call reports the id the service
assigned. A session without a daemon is not an error in the app: the status
bar and history still work, and the dialog names the reason.

The dialog refreshes every two seconds while it is open. **Test alert** sends
a test desktop notification using the selected symbol and its latest price and
reports the ID returned by the notification service or the reason the request
failed. Your desktop notification settings control whether a banner appears.

A reminder is recorded as delivered when the notification service accepts it.
If the service refuses it, the next check retries inside the lead window.

## History and persistence

The last 50 triggered alerts are kept. **Clear history** removes them. Clearing
price-alert history does not remove earnings or dividend reminders.

Alerts are stored in `~/.config/alpa/alerts.toml` (or under
`ALPA_CONFIG_DIR`):

- owner-only permissions (`0600`)
- versioned schema (current version 3)
- up to 100 active alerts, 50 history entries, and 200 delivered reminders
- active alerts, history, the next numeric id, both reminder settings, and
  delivered reminder keys
- earnings reminders written before dividends existed keep their original
  delivery key, so an upgrade does not repeat them

No credentials or order data are stored.

## Limitations

- Alerts are one-shot; recreate one to keep watching a level.
- Conditions are evaluated on the latest observed price, not on a strict
  crossing from one side to the other.
- Percent-change alerts and server-side alerts are not implemented.
- Earnings and dividend reminders cover watchlist symbols only and depend on
  the calendar provider in use: Finnhub and Alpaca, or the Webull guest calendar
  when it is enabled. Dividend reminders announce cash dividends; splits
  are not announced yet. A symbol with no scheduled event receives no reminder, and a
  refresh that has not succeeded for 48 hours suppresses them.
- The desktop app must be running; the CLI does not evaluate alerts.
- The selected symbol is checked on live trades; other watchlist symbols are
  checked on quote refreshes (about 20–60 seconds), so their alerts can fire
  later than a live tick.
- Desktop notifications require a notification daemon. The in-app status bar
  and history still work without one.
