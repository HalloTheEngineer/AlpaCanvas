# Tab workspace

AlpaCanvas keeps every working view in one window. The chart, account equity,
market heatmap, screener, news, agent research, and per-symbol overviews are tabs; alerts,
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
| Research | New tab → **Research** | Guided symbol → run → execution → result flow with a deterministic price model, reasoning breakdown, filterable saved runs, and execution timeline |
| Overview | A watchlist row's **Overview** action | One tab per symbol; the header picker rebinds the current tab to another watchlist symbol |

Several Chart tabs and several per-symbol Overview tabs can be open at once.
Account, Heatmap, Screener, News, Research, and the new-tab launcher are singletons:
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

The strip above the workspace shows tabs in order. The **+** button sits
immediately after the last tab in the scrolling strip. The button and `Ctrl+T`
open the launcher, where you can search a symbol or pick a view. Each tab also
has a **×** button; middle-click anywhere on a tab to close it without activating
it first. Closing the last tab replaces it with the launcher instead of closing
the window.

Scroll down/up over the strip to cycle through workspace tabs, wrapping at either
end. A short burst is accumulated and committed once after a 150 ms pause, so
intermediate pages are not activated. Clicking or pressing a key cancels a
pending wheel commit; horizontal trackpad scrolling still moves an overflowing
strip without changing the active tab.

| Shortcut | Action |
|---|---|
| `Ctrl+T` | New tab / launcher |
| `Ctrl+W` | Close the active tab |
| `Ctrl+Shift+T` | Reopen the most recently closed tab |
| `Ctrl+Tab` | Next tab |
| `Ctrl+Shift+Tab` | Previous tab |
| `Ctrl+E` | Switch between the active Chart tab and Account |

**Settings → Shortcuts → Recent tab switching** (off by default) changes the
two Tab shortcuts to full, session-only recently used navigation. Hold Ctrl and
press Tab repeatedly to walk the history; Ctrl+Shift+Tab reverses, and releasing
Ctrl commits only the final target with one workspace save. Previews do not
reorder history or save the workspace. Escape or focus loss restores the
original tab, direct activation records the chosen tab, and closed tabs are
pruned. History resets on launch; the tab-bar order itself never changes. See
[Shortcut settings](settings.md#shortcut-settings) for persistence details.

Up to 24 tabs are kept, and the eight most recently closed tabs can be
reopened.

Middle-click a watchlist row, symbol search result, screener row, Positions or
Orders row, heatmap tile, or launcher recent symbol to open that symbol in a new
Chart tab and activate it. An empty launcher is adopted instead of being left
blank. Primary clicks keep their existing Chart selection behavior. At the
24-tab limit, a symbol middle-click leaves the workspace unchanged.

## Persistence

The open tabs, their order, the active tab, chart sessions, heatmap source, and
recent symbols are saved in `workspace.toml` under the configuration directory
(`~/.config/alpa/workspace.toml` by default). Rapid tab changes are saved
once they settle, and closing the window saves the latest viewport. If a save
fails, the tab bar shows **Workspace not saved**. On close, you can cancel to
retry or choose **Close Without Saving**. On launch AlpaCanvas restores the
workspace; a missing, empty, or
malformed file falls back to one Chart tab. Watchlists, selection, display
preferences, and the window and pane layout (`[layout]`) still live in
`ui.toml`.

Primary-clicking a heatmap tile or a screener row, choosing a watchlist row, or
using the symbol search targets a Chart tab and switches to it from other tab types,
leaving the source tab open.
