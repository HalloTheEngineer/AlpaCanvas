# Settings

Open Settings from the header gear, `Ctrl+,`, or `F1`. A left sidebar divides
the former long scroll page into six categories. Each category has its own
scroll position, grouped controls, and a fixed **Done** button.

![Settings with the Market data category selected](settings-market-data.png)

| Category | Groups |
|---|---|
| **Appearance** | Text & fonts, Logos & watchlist, Layout, Theme, Motion |
| **Chart** | Candles & grid, Price scale, Volume |
| **Market data** | Source, Fundamentals, Account & feed, Refresh |
| **News** | Notifications, Subscriptions, Feeds |
| **Shortcuts** | Custom shortcuts, Fixed shortcuts |
| **System** | Cache, Window |

Settings remembers the last selected category for the running app session and
restores it the next time the dialog opens. The first open uses **Market data**.
The selected category is navigation state only; it is not written to `ui.toml`.
Application preferences keep their existing storage and apply immediately as
before.

`Esc` closes Settings. While editing a keyboard binding, the first `Esc`
cancels the capture and leaves Settings open; a later `Esc` closes the dialog.

## News settings

The complete feed, subscription, and notification form is embedded in **Settings
→ News**. The News view's gear opens the standalone **News feeds and
notifications** dialog when Settings is closed. If Settings is already open,
the gear focuses its embedded **News** page instead. Opening Settings closes a
standalone News editor first, so two independent forms cannot show stale state.
