# Settings

Open Settings from the header gear, `Ctrl+,`, or `F1`. A custom left
selector divides the former long scroll page into six categories. Each category
has its own scroll position, grouped controls, and a fixed **Done** button.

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

## Search and appearance

The compact **Search settings** field matches individual setting titles,
descriptions, categories, and section names. Suggestions keep keyboard focus in
the field so consecutive typing is uninterrupted; clicking outside the field or
results dismisses them. Results are ranked with exact and prefix title matches
first. Choose a result or press **Enter** to open its category, scroll
to the row, and highlight it briefly. **Esc** clears a non-empty search first;
pressing it again closes Settings. While editing a keyboard binding, the first
`Esc` still cancels the capture before either search or dialog handling.

![Compact Settings search with the UI scale row highlighted](settings-search.png)

**Appearance → Text size** scales interface and custom-drawn text independently.
**UI scale** offers 100%, 125%, 150%, 175%, and 200%, scaling controls, spacing,
icons, dialog requests, watch columns, and Cairo chart/heatmap rendering. Pointer
coordinates are converted back to logical coordinates, so chart zoom, drawing,
measurement, and heatmap interaction keep their anchors. Both preferences apply
immediately and persist independently.

The indented **Apply font to all text** toggle beneath **Font** is off by default.
When enabled, the interface family covers app-owned text while **Numeric font**
continues to control prices, tables, and chart labels. Boolean controls use the
same custom track/thumb or checkbox styling throughout the app.

## News settings

The complete feed, subscription, and notification form is embedded in **Settings
→ News**. The News view's gear opens the standalone **News feeds and
notifications** dialog when Settings is closed. If Settings is already open,
the gear focuses its embedded **News** page instead. Opening Settings closes a
standalone News editor first, so two independent forms cannot show stale state.
Feeds use custom cards with an enable switch, remove action, styled empty state,
and a dedicated add-feed row rather than native list rows.
