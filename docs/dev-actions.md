# Developer actions

AlpaCanvas can expose a small set of D-Bus actions for scripted UI checks. The
adapter is intended for development and release verification, not for normal
use.

Enable it by starting the GUI with:

```bash
ALPA_DEV_ACTIONS=1 alpa gui
```

Without that variable the actions are never registered. When enabled, the app
prints a warning and exports the actions under the application's
`org.gtk.Actions` interface at:

```text
bus:    session bus
dest:   markets.alphacanvas.AlpaCanvas
path:   /markets/alphacanvas/AlpaCanvas
method: org.gtk.Actions.Activate
```

## Actions

| Action | Parameter | Effect |
|---|---|---|
| `dev-open-settings` | none | Open or focus the Settings dialog |
| `dev-settings-page` | `appearance`, `ai`, `chart`, `market-data`, `news`, `shortcuts`, or `system` | Select a Settings category |
| `dev-ai-provider` | `openai`, `openrouter`, `ollama`, or `custom` | Select the AI Settings provider |
| `dev-ai-base-url` | URL | Set the AI Settings endpoint |
| `dev-ai-model` | model ID | Select a cached or custom AI model |
| `dev-ai-refresh` | none | Refresh the AI model catalog asynchronously |
| `dev-settings-search` | query | Search individual settings and show ranked results |
| `dev-settings-search-activate` | none | Open and highlight the first Settings search result |
| `dev-new-tab` | none | Open the new-tab launcher |
| `dev-close-window` | none | Close the main window through its normal workspace save path |
| `dev-close-tab` | none | Close the active tab |
| `dev-reopen-tab` | none | Reopen the most recently closed tab |
| `dev-next-tab` | none | Activate the next tab |
| `dev-previous-tab` | none | Activate the previous tab |
| `dev-set-recent-tab-switching` | `on` or `off` | Enable or disable recently used Ctrl+Tab navigation and persist the preference |
| `dev-toggle-account` | none | Switch between the active Chart tab and Account |
| `dev-activate-tab` | tab title or index | Activate a tab by title fragment or zero-based index |
| `dev-open-tab` | `chart:SYMBOL`, `overview:SYMBOL`, `heatmap`, `screener`, `news`, `research`, `account`, or `launcher` | Open or focus a tab |
| `dev-open-news` | none | Open the News tab with its reader |
| `dev-open-research` | none | Open the singleton Research tab |
| `dev-research-start` | symbol | Start a run in the open Research tab and advance to Execution |
| `dev-research-config` | `key=value` | Set `max-minutes=1..30`, `horizon-days=5..252` (trading days), `web-search=true/false`, `history-search`, `history-rating=0..6`, or `evidence-kind=0..6` |
| `dev-research-load` | symbol | Load that symbol's saved runs and open the Run step |
| `dev-research-open` | symbol | Open the newest saved run for that symbol in the Result step |
| `dev-research-step` | `symbol`, `run`, `execution`, or `result` | Move the guided flow to that step when valid |
| `dev-research-events` | count | Append clearly marked synthetic events for scroll testing only |
| `dev-research-scroll` | `older` or `latest` | Pause activity following or resume at the latest event |
| `dev-research-tab` | `overview`, `forecast`, `thesis`, `score`, `evidence`, or `details` | Switch the Result report tab |
| `dev-research-forecast-history` | none | Inject a deterministic two-year history into the open forecast chart for offline screenshots |
| `dev-research-fair-value` | none | Inject a deterministic fair value, macro snapshot, and expected-return rating into the loaded report for offline screenshots |
| `dev-research-debate` | none | Inject a deterministic red-team review into the loaded report for offline screenshots |
| `dev-research-earnings` | none | Inject a deterministic earnings calendar and refresh the decision brief for offline screenshots |
| `dev-watch-earnings` | none | Inject deterministic watchlist earnings dates for offline column and reminder checks |
| `dev-refresh-watch-earnings` | none | Refresh watchlist earnings dates through the guest client |
| `dev-check-earnings-reminders` | none | Run the earnings reminder check immediately |
| `dev-set-refresh` | seconds | Set the market-data refresh interval |
| `dev-webull-fallback` | none | Clear the held series, then show a deterministic Webull fallback for the selected symbol, as the engine does when the primary answers with nothing |
| `dev-webull-late-fallback` | none | Send a fallback series over the primary one, the late answer the chart must discard |
| `dev-webull-stale` | none | Send a fallback series whose newest candle is older than the one on screen |
| `dev-webull-primary` | none | Replace it with a deterministic primary series |
| `dev-chart-bars` | file path | Write the selected chart's raw series as JSON |
| `dev-bars-older` | none | Send an older-history page from the primary provider |
| `dev-set-timeframe` | `1Day`, `1Week`, … | Switch the chart's timeframe through the same path the timeframe buttons take |
| `dev-refresh-chart` | none | Send the chart's own refresh command, without waiting for the periodic tick |
| `dev-watch-columns` | spec | Hide, show, move, or reset watchlist columns without pointer input (`show=volume`; `hide=change`; `order=volume,last`; `move=volume:first`; `reset`) |
| `dev-watch-columns-menu` | column or `none` | Open the watchlist header menu on a column |
| `dev-watch-columns-menu-close` | none | Close the watchlist header menu |
| `dev-chart-badge` | index | Click the chart event badge at that index, through the real hit test |
| `dev-chart-badge-close` | none | Close an open event badge popover |
| `dev-calendar-filter` | text | Type into the Calendar's symbol filter (U.S. earnings view) |
| `dev-screener-filter` | text | Type into the Screener's symbol filter |
| `dev-chart-events` | none | Inject reported, scheduled, dividend, and split markers |
| `dev-open-watch-snapshots` | none | Open the Webull snapshot popover without injecting rows |
| `dev-watch-snapshots` | none | Inject deterministic Webull snapshots, including one missing row |
| `dev-watch-snapshots-error` | none | Simulate a snapshot refresh failure while rows stay visible |
| `dev-watch-snapshots-refresh` | none | Read the selected watchlist again, leaving injected rows alone |
| `dev-research-overlay` | `logs`, `details`, `output`, or `actions` | Open that disclosure or the execution-log action view in the overlay window |
| `dev-research-citation` | evidence ID | Open the citation source popover for that evidence |
| `dev-research-citation-focus` | evidence ID, or empty | Filter Evidence to that citation; empty clears the focus |
| `dev-select-news` | headline fragment or id | Select a story in the open news tab |
| `dev-news-filter` | text | Set the news keyword filter |
| `dev-news-scope` | `selected` or `watchlist` | Change the news scope and refetch |
| `dev-news-provider` | `all`, `alpaca`, `tradingview`, or `rss` | Set the provider filter |
| `dev-news-refresh` | none | Refetch headlines |
| `dev-open-watch-picker` | none | Open the TradingView watchlist picker |
| `dev-screener-provider` | `tradingview`, `local`, or `webull` | Choose the screener provider before the panel is built |
| `dev-screener-run` | none | Re-run the scan already on screen, without touching the controls |
| `dev-screener-activate` | zero-based row index | Activate a result through the same path a click takes, so the row's exact listing is remembered |
| `dev-open-movers` | none | Open or focus the Movers tab |
| `dev-movers-side` | `gainers` or `losers` | Fetch one side of the daily ranking |
| `dev-movers-refresh` | none | Refetch the ranking side already shown |
| `dev-open-calendar` | none | Open or focus the Calendar tab |
| `dev-calendar-refresh` | none | Re-ask the feeds behind the current calendar view |
| `dev-calendar-view` | `watchlist`, `us`, `splits`, `dividends` | Switch the Calendar tab between its four views |
| `dev-calendar-day` | `0`–`6` | Change the U.S. dividend ex-date (days after today) and read it again |
| `dev-calendar-range` | `7`, `14`, `30` | Change the active U.S. window (earnings or splits) and read it again |
| `dev-calendar-clear` | none | Empty both watchlist calendar feeds without touching the network |
| `dev-watch-remove` | `SYMBOL` | Remove a symbol from the visible watchlist through the row-menu path |
| `dev-close-watch-picker` | none | Close the watchlist picker |
| `dev-select-watch-list` | zero-based index or exact list name | Commit a watchlist page selection through the real selection handler |
| `dev-reorder-watch-list` | `SOURCE_ID\|TARGET_ID\|before/after` | Move a picker entry through the real reorder handler while preserving selection |
| `dev-set-font` | preset id | Apply and persist an interface font |
| `dev-set-font-apply-all` | `on` or `off` | Apply the interface font to all non-numeric app text |
| `dev-set-ui-scale` | `100`, `125`, `150`, `175`, or `200` | Apply and persist whole-app UI scaling |
| `dev-set-numeric-font` | numeric font id | Apply and persist a numeric font |
| `dev-status` | file path | Write a JSON snapshot of tabs, recent-tab preference/MRU navigation, tab-strip plus-button geometry (tab_strip), fonts, font override, text/UI scales, news, Settings open/page/search/AI state, chart viewport and price state (visible bars, actual/relative offsets, configured candle offset, right blank slots, animation targets and eased range, Auto/Log state, manual range, history loading, bar/volume counts), raw versus replay display series, cursor/playback state, active chart style and presentation values, drawing/measuring state, Volume Profile preferences/calculations, and indicator output counts/last values, watchlist field/direction, actual drawer and chart widths and saved drawer preference under `watch_drawer`, picker order/drag state and popover visibility, manual versus displayed row order, selection and drag state, per-row motion offsets/generations, stack transition state, app/GTK animation flags, shared scroll targets/values/geometry under `scroll_motion`, metric snapshots, generations and loading/errors, screener provider/loading/generation, news generation, Research step/run/report/price-model/scroll state, overview symbol/active tab/core loaded/render revision, visible dropdown labels/selected indexes under `dropdowns`, asset-search visibility/focus/categories/results/geometry/scroll under `asset_search`, plus heatmap zoom and pan when open |
| `dev-open-news-settings` | none | Open standalone News settings, or focus the embedded News page when Settings is open |
| `dev-close-settings` | none | Close the Settings dialog |
| `dev-open-theme-editor` | `new` or a theme ID | Open the color editor |
| `dev-set-token` | `token=#rrggbb` | Set a token in the open editor |
| `dev-save-theme` | name | Save the open editor under that name |
| `dev-cancel-editor` | none | Cancel the editor and restore the theme |
| `dev-close-editor` | none | Close the editor window (tests close restore) |
| `dev-set-theme` | theme ID | Apply and persist a theme |
| `dev-import-theme` | file path | Import a theme file |
| `dev-export-theme` | file path | Export the selected theme |
| `dev-export-active` | file path | Export the currently installed theme |
| `dev-open-indicators` | none | Open the indicator manager |
| `dev-edit-indicator` | indicator ID | Open the editor for an existing indicator |
| `dev-add-indicator` | indicator ID, optionally `sma:200` | Add that indicator with its family defaults and an optional period |
| `dev-clear-indicators` | none | Remove every indicator and persist `ui.toml` |
| `dev-set-hover` | `x,y` or `none` | Place or clear the chart crosshair |
| `dev-set-candle-offset` | non-negative integer | Set and persist the global latest-candle offset while preserving tab-relative views |
| `dev-set-extended` | `on` or `off` | Toggle the chart **Ext** preference and persist it |
| `dev-set-chart-style` | `filled`, `hollow`, `bars`, `heikin-ashi`, `line`, or `area` | Select and persist the price presentation through the shared auto-range/redraw path |
| `dev-set-log` | `on` or `off` | Toggle logarithmic price scaling through the shared redraw path |
| `dev-replay` | `arm`, `start:N`, `forward`, `backward`, `play`, `pause`, `toggle`, `speed:LABEL`, or `exit` | Drive Bar Replay; `N` is a zero-based loaded-bar index and speed labels are `0.5×`, `1×`, `2×`, `4×` |
| `dev-volume-profile` | `on`, `off`, `visible`, `fixed`, `arm`, `cancel`, `clear`, `range:FIRST:SECOND`, `rows:N`, `value-area:N`, `split:on` or `split:off`, `opacity:N`, or `width:N` | Drive Volume Profile; range indices are zero-based loaded-bar positions and numeric choices match the toolbar popover |
| `dev-set-market-data` | `alpaca` or `tradingview` | Switch the chart/watchlist data source and persist it |
| `dev-set-watch-sort` | `FIELD:asc` or `FIELD:desc` | Apply the global watchlist sort through the same handler as the gear popover controls; field IDs are listed in [`watchlists.md`](watchlists.md) |
| `dev-watch-sort-popover` | `on` or `off` | Open or close the watchlist sorting gear popover |
| `dev-move-watch-row` | `LIST_ID\|FROM_SYMBOL\|TO_SYMBOL` | Invoke the real row-move handler, including drag-to-Manual behavior |
| `dev-set-watch-quote` | `SYMBOL\|PRICE` or `SYMBOL\|PRICE\|now` | Inject a deterministic regular/extended watchlist quote; `now` flushes and re-sorts synchronously |
| `dev-set-scroll-motion` | `on` or `off` | Apply and persist **Smooth scrolling**; disabling cancels active easing immediately |
| `dev-set-gtk-animations` | `on` or `off` | Set GTK's system animation property for reduced-motion UI tests; does not change the saved app preference |
| `dev-search` | query | Open the asset-search modal, type a query, and show results |
| `dev-activate-search` | none | Activate the selected search result after results load |
| `dev-clear-search` | none | Clear only the modal query, preserving its category and open state |
| `dev-close-search` | none | Close the asset-search modal and restore focus |
| `dev-search-category` | `all`, `stocks`, `funds`, or `crypto` | Select a supported asset-search category |
| `dev-open-overview` | symbol | Open the stock overview tab for that symbol |
| `dev-overview-tab` | tab name | Switch the open overview to `overview`, `fundamentals`, `technicals`, `company`, `news`, or `earnings` |
| `dev-close-overview` | none | Close every overview tab |
| `dev-open-heatmap` | none | Open the market heatmap tab |
| `dev-close-heatmap` | none | Close the heatmap tab |
| `dev-heatmap-source` | `portfolio`, `index:<id>`, or `custom:<name>` | Select a heatmap source |
| `dev-heatmap-tile` | ticker or qualified symbol | Activate a heatmap tile as if clicked |
| `dev-heatmap-editor` | none | Open the custom heatmap editor prefilled from the current map |
| `dev-open-devtools` | none | Open the developer network panel |
| `dev-export-network` | file path | Export captured network events as JSONL |

Indicator IDs are `sma`, `ema`, `wma`, `vwap`, `bollinger`, `rsi`,
`macd`, `atr`, and `volume-ma`. Adding a separate-pane indicator when four
panes are already visible is rejected.

## Example

```bash
export DBUS_SESSION_BUS_ADDRESS=...
call() {
  gdbus call --session \
    --dest markets.alphacanvas.AlpaCanvas \
    --object-path /markets/alphacanvas/AlpaCanvas \
    --method org.gtk.Actions.Activate "$1" "$2" "{}"
}

call dev-set-theme "[<'catppuccin-latte'>]"
call dev-open-theme-editor "[<'new'>]"
call dev-set-token "[<'bg=#101820'>]"
call dev-save-theme "[<'Screenshot Theme'>]"
```

No-parameter actions still take an empty parameter array:

```bash
call dev-open-settings "[]"
```

`dev-export-active` reflects live editor previews, while `dev-export-theme`
exports the saved selection. That difference makes it useful for checking that
Cancel and window close restore the previous palette.

## Adding an action

Each feature owns a module under `apps/alpaca/src/gui/dev_actions/` that
exposes `register(app)`. `registry.rs` lists the features with the actions
they register and the `dev-status` keys they contribute; the installer and the
status writer both walk that table, so a new feature is one module plus one
entry rather than another block in each central function. The `dev-status`
document also names the registered features under `features`.

## Notes

- The actions only exist when `ALPA_DEV_ACTIONS=1` is set before startup.
- They are driven on the GTK main thread through `GtkApplication`.
- Theme actions still go through the same validation, persistence, and
  redraw paths as the UI.
