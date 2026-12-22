# Tab workspace

AlpaCanvas keeps every working view in one window. The chart, account equity,
market heatmap, screener, news, and per-symbol overviews are tabs; alerts,
settings, sign-in, watchlist dialogs, news settings, and the theme, indicator,
and custom-heatmap editors remain dialogs.

![The tab workspace with a new-tab launcher](tabs.png)

## Tabs

| Tab | Opens from | Notes |
|---|---|---|
| Chart | New tab → **Chart**, a search result, or a watchlist row | One chart engine with a saved session per tab |
| Account | New tab → **Account**, or `Ctrl+E` | The canonical equity workspace |
| Heatmap | New tab → **Heatmap** | Keeps its source and display settings |
| Screener | New tab → **Screener** | Row clicks switch to the chart tab and leave the screener open |
| News | New tab → **News** | Headline list and embedded reader |
| Overview | A watchlist row's **Overview** action | One tab per symbol; the header picker rebinds the current tab to another watchlist symbol |

Several Chart tabs and several per-symbol Overview tabs can be open at once.
Account, Heatmap, Screener, News, and the new-tab launcher are singletons:
opening one focuses its existing tab instead of creating a duplicate.

Each Chart tab remembers its symbol, timeframe, zoom offset, visible bar count,
and manual price range. Offsets are stored relative to the global candle-offset
preference, so changing that preference preserves every tab's manual position.
Drawings, indicators, themes, and data-source settings are global. Switching
tabs restores the saved chart session into the single live chart engine.

Chart tabs are price-only. Account owns the equity curve and performance view;
`Ctrl+E` switches from the active Chart tab to Account and back to the last
chart. Changing tabs exits Bar Replay and clears Volume Profile's session-only
fixed anchors while retaining its saved preferences. Replay is session-only,
and workspace capture keeps the pre-replay live viewport rather than its
temporary viewport.

## Opening and closing

The strip above the workspace shows tabs in order. Each tab has a **×** button
that closes it. The **+** button and `Ctrl+T` open the launcher, where you can
search a symbol or pick a view. Closing the last tab replaces it with the
launcher instead of closing the window.

| Shortcut | Action |
|---|---|
| `Ctrl+T` | New tab / launcher |
| `Ctrl+W` | Close the active tab |
| `Ctrl+Shift+T` | Reopen the most recently closed tab |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+Tab` | Previous tab |
| `Ctrl+E` | Switch between the active Chart tab and Account |

Up to 24 tabs are kept, and the eight most recently closed tabs can be
reopened.

## Persistence

The open tabs, their order, the active tab, chart sessions, heatmap source, and
recent symbols are saved in `workspace.toml` under the configuration directory
(`~/.config/alpa/workspace.toml` by default) when the window closes or a tab
changes. On launch AlpaCanvas restores the workspace; a missing, empty, or
malformed file falls back to one Chart tab. Watchlists, selection, display
preferences, and the window and pane layout (`[layout]`) still live in
`ui.toml`.

Clicking a heatmap tile or a screener row, choosing a watchlist row, or using
the symbol search targets a Chart tab and switches to it from other tab types,
leaving the source tab open.
