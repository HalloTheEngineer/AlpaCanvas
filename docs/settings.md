# Settings

Open Settings from the header gear, `Ctrl+,`, or `F1`. A custom left
selector divides the former long scroll page into seven categories. Each category
has its own scroll position, grouped controls, and a fixed **Done** button.

![Settings with the Market data category selected](settings-market-data.png)

| Category | Groups |
|---|---|
| **Appearance** | Text & fonts, Logos & watchlist, Layout, Theme, Motion |
| **AI** | Provider, model catalog, custom model, credentials |
| **Chart** | Candles & grid, Price scale, Volume |
| **Market data** | Source, Fundamentals, Account & feed, Refresh |
| **News** | Notifications, Subscriptions, Feeds |
| **Shortcuts** | Custom shortcuts, Tab navigation, Fixed shortcuts |
| **System** | Cache, Window |

Settings remembers the last selected category for the running app session and
restores it the next time the dialog opens. The first open uses **Market data**.
The selected category is navigation state only; it is not written to `ui.toml`.
Application preferences keep their existing storage and apply immediately as
before.

## AI settings

**Settings → AI** configures the OpenAI-compatible provider used by cloud
Research. Choose a preset or **Custom OpenAI-compatible**, enter its base URL,
and select a discovered or custom model. **Refresh models** fetches `/models`
on a worker thread and caches non-secret model IDs in `config.toml`; it does
not start a research run. Remote endpoints require HTTPS and a key; URLs cannot
contain userinfo, query parameters, or fragments. Loopback HTTP providers such
as Ollama can omit authentication.

The API key field is write-only: keys are saved through the configured named
secret backend and are never displayed or written to shared configuration.
Environment endpoint/model overrides are shown in the selector, and environment
credentials override saved keys. **Web search** stores an optional Brave Search
key in the same secret backend; search stays off unless each cloud run enables
it, and the key is never shown or written to shared configuration. The Research
run card shows the saved engine and links here with **Edit engine**, plus a 1–30
minute **Max minutes** deadline; every research run uses the configured provider
and Finnhub. See
[the Research guide](research.md) for cloud privacy and source-search limits.

## Search and appearance

The compact **Search settings** field matches individual setting titles,
descriptions, categories, and section names. Suggestions keep keyboard focus in
the field so consecutive typing is uninterrupted; clicking outside the field or
results dismisses them and clears any editor focus left on a non-focusable
Settings surface. Results are ranked with exact and prefix title matches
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

Selection dropdowns share the same custom styling. Hover a closed dropdown and
scroll down/up to choose the next/previous option, wrapping at either end,
without opening its menu. This also works on the TradingView watchlist picker
and the overview symbol picker. Disabled controls do not cycle, and scrolling
over an already-open custom menu keeps its normal menu behavior.
The visible label and highlight follow the accumulated deltas immediately.
Application state, persistence, and web requests commit only the final choice
after a 150 ms pause, so a fast gesture does not replay intermediate selections.
Mouse or keyboard input cancels the pending preview and restores the committed
choice before that input is handled; clicks and keyboard selection stay immediate.

### Motion

**Appearance → Motion → Watchlist animations** is on by default. It controls
the 160 ms slide between committed watchlist pages and row easing after explicit
sort-field or ASC/DESC changes and live-quote or metric-arrival updates that
change sorted positions. The preference is saved as `watchlist_animations` in
the `[motion]` table in `ui.toml`. GTK's system **enable animations** setting
is also honored: when either setting is off, list switches and all sorting update
immediately. Hidden lists, Manual mode, and active drags also update immediately,
and unchanged updates leave active row motion running.

**Appearance → Motion → Smooth scrolling** is also on by default and is saved
as `scroll` in the `[motion]` table. It eases mouse-wheel and trackpad movement
in lists, tables, Settings, search results, and every other scroll container,
using native-compatible wheel and surface delta scaling. Nested scrollers and
existing custom wheel handlers get first priority, and outward input at a
child's boundary propagates to its parent. Scrollbar dragging, keyboard and
programmatic scroll-to-row movement, and custom Chart/heatmap gestures remain
native. Turning this preference off or disabling GTK animations cancels active
easing immediately and restores native scrolling.

Quote flashes are independent. **Appearance → Logos & watchlist → Quote change
flashes** controls the green/red price-update flash and remains saved as
`watch_flash` at the root of `ui.toml`.

## Shortcut settings

**Shortcuts → Tab navigation → Recent tab switching** is off by default. When
enabled, holding Ctrl and pressing Tab walks the full recently used tab order;
repeated presses continue through the history, Ctrl+Shift+Tab reverses, and
releasing Ctrl commits only the final target. Previews do not reorder history or
save the workspace. Escape or focus loss restores the original tab; direct
activation ends the preview and records the chosen tab. History is session-only
and rebuilt on launch, while the preference persists as `recent_tab_switching`
at the root of `ui.toml`. When off, Ctrl+Tab and Ctrl+Shift+Tab retain tab-bar
order.

## News settings

The complete feed, subscription, and notification form is embedded in **Settings
→ News**. The News view's gear opens the standalone **News feeds and
notifications** dialog when Settings is closed. If Settings is already open,
the gear focuses its embedded **News** page instead. Opening Settings closes a
standalone News editor first, so two independent forms cannot show stale state.
Feeds use custom cards with an enable switch, remove action, styled empty state,
and a dedicated add-feed row rather than native list rows.
