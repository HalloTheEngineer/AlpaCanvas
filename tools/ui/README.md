# UI harness

A repeatable Xvfb setup for driving the GUI with the developer D-Bus actions.
It starts a private display, session bus, mock Alpaca server, a local RSS
fixture server, and `alpa gui` with an isolated config.

```bash
cargo build -p alpa
tools/ui/start.sh --reset        # boot (reset wipes the harness config)
tools/ui/action.sh dev-open-news
tools/ui/shot.sh /tmp/news.png 1200x760+0+0
tools/ui/click.sh 300 365
tools/ui/click.sh 600 670 1 shift  # start a measure inside the volume strip
tools/ui/drag.sh 600 670 500 670  # horizontal chart pan
tools/ui/hover.sh 300 365          # pointer only, for :hover screenshots
tools/ui/scroll.sh 280 600 down 5
tools/ui/scroll.sh 280 600 up 1 alt  # Alt+scroll: animated Y-axis zoom
tools/ui/scroll-probe.sh 280 600 down 5 /tmp/opencode/preview.json
tools/ui/type.sh "AAPL"
tools/ui/key.sh Return           # also accepts Escape and optional modifiers
tools/ui/status.sh               # dev-status JSON snapshot
tools/ui/wait.sh 's["news"]["reader"]["mode"] == "native"' 20
tools/ui/stop.sh
```

`tools/ui/smoke.sh` runs the whole end-to-end check: the local article renders
natively, the short fixture falls back to WebKit, and both font settings
persist. It is safe to run without network access.

`tools/ui/ai-settings-smoke.sh` uses an isolated display and a loopback
OpenAI-compatible `/models` fixture to verify Settings → AI, catalog/custom
model switching, persistence, unauthenticated local discovery, Research's
shared selector, duration controls, and stale-refresh invalidation. It never
contacts an external AI provider.

`tools/ui/research-smoke.sh` runs the offline agent twice, verifies local run
persistence and reload, checks the result-first report/rating and per-run
deadline metadata, and exercises history search/rating filters, evidence
filtering, collapsed raw logs, and activity scroll pause/new-event counting/
resume. It restarts at a real 900×760 narrow size and captures wide and narrow
screenshots. Research files stay under the isolated harness directory.

`tools/ui/overview-smoke.sh` verifies all six stock-overview tabs against
loopback-only Alpaca and Finnhub fixtures. It checks every fixture route and
lazy-render revision, captures full-data pages at 1200×900, and restarts at a
real 900×600 narrow size. The dummy Finnhub endpoint is gated by developer
actions; normal application use is unchanged.

`tools/ui/overview-middle-click-smoke.sh` verifies real Overview picker and
peer-chip middle-clicks, opening separate symbol tabs, focusing an existing
Overview without duplication, and preserving primary-click current-tab rebinding.

`tools/ui/layout-smoke.sh` checks watchlist width across startup, chart/overview
switches, a real divider drag followed by close, and restart. It seeds a known
width to catch transient GTK allocations being written back to `ui.toml`.

`tools/ui/tab-scroll-smoke.sh` checks workspace and overview wheel cycling,
wrapping, multi-notch burst coalescing, lazy-page isolation, and click
cancellation. Both suites use the isolated offline harness.

`tools/ui/tab-recent-smoke.sh` verifies real Ctrl/Shift key events for
default-off tab-bar order, full MRU traversal and reversal, one-save Ctrl-release
commit, Escape and focus-loss cancellation, direct activation, closed-tab
pruning, preference persistence, and session-only history reset on restart.

`tools/ui/tab-middle-click-smoke.sh` checks **+** placement beside the last
tab, exact middle-click tab closing, last-tab launcher replacement, and new Chart
tabs from watchlists, search, Screener, heatmap, Positions, Orders, and launcher
recents. It also covers source-tab preservation, empty-launcher adoption, the
24-tab no-rebind limit, overflowing strip geometry, and restart persistence.

`tools/ui/asset-search-smoke.sh` verifies the centered global search modal
with offline data: trigger and configurable shortcuts, focus restoration,
Clear, supported categories, wrapping/scrolling, Enter and middle-click
activation, outside-click dismissal, Dark/Light rendering, a real 900×600
layout, and the TradingView look. It also asserts the compact trigger at 100%
and every supported UI scale in both looks. It writes four screenshots under
`$UI_RUN_DIR`.
`tools/ui/scroll-motion-smoke.sh` verifies shared scrolling with real GTK
input: intermediate and final frames, native wheel steps, reverse accumulation,
programmatic interruption, Motion/GTK reduced-motion fallback, Settings and
watchlist containers, nested boundary propagation, and horizontal/Shift+wheel
routing. It uses offline search, watchlist, and local Screener fixtures. The
harness injects discrete X11 wheel events; smooth touchpad/trackpoint delta
normalization is covered by unit tests, not physical trackpad hardware.

`tools/ui/replay-smoke.sh` verifies Bar Replay cursor and native/script
indicator cutoffs, keyboard stepping and playback, raw-update and refresh
isolation, log scaling, exact manual-view restoration, session-only workspace
persistence, every context exit, and out-of-view entry using offline fixtures.
It also writes wide and narrow replay screenshots under `$UI_RUN_DIR`.

`tools/ui/volume-profile-smoke.sh` verifies the real VP popover and two-click
fixed-range selection, cancellation, calculations, viewport and log/manual
scaling updates, fixed-range replay blocking, visible-prefix isolation across
raw updates and refreshes, context cleanup, and restart persistence with
session-only anchors. It writes popover, visible, fixed, replay-blocked, and
real 900×600 narrow-window screenshots under `$UI_RUN_DIR`.

`tools/ui/chart-styles-smoke.sh` verifies the real Settings style selector,
HA formulas and replay-prefix stability, raw indicator/last-price invariance,
dual crosshair rendering, fixed Volume Profile stability, log/manual scaling,
navigation, drawings, measuring, extended hours, restart persistence for all
six styles, and real 900×600 narrow layouts. Screenshots are written under
`$UI_RUN_DIR`.

`tools/ui/candle-offset-smoke.sh` verifies the real numeric Settings spin
button, **− / +** buttons, focus-out commit, outside-click focus loss, values
above 100, exact right-side padding, Fit with all loaded bars, manual-pan
rebasing, tab-relative restoration, restart persistence, live updates, Replay
entry/step/exit, and all six price presentations.

`tools/ui/watchlist-order-smoke.sh` verifies real TradingView picker dragging,
held-drag model/selection/popover stability, drop reordering, post-drag click
suppression, restart persistence with selection restored by name, and picker
scrolling in the reordered vector.

`tools/ui/watchlist-sort-smoke.sh` verifies the real gear and sort popovers,
the ASC/DESC toggle and Manual sensitivity, closed-dropdown and custom-picker
scroll cycling/wrapping (including overview symbols), open-menu guards,
Escape/outside-click dismissal, every field in ASC and DESC, missing-value/tie
handling, live quote re-sorting, selection preservation, sorted-row chart
activation/removal/re-add, canceled
and same-row drag-to-Manual, two independent manual lists, restart persistence,
and real 900×600 layouts in both looks. It uses REST-only mock
data for deterministic quote hooks and writes wide/narrow screenshots under
`$UI_RUN_DIR`.

`tools/ui/watchlist-motion-smoke.sh` verifies explicit-sort and automatic
live-quote/metric-arrival row animation, pair swaps, rapid generation replacement
and visual retargeting, unchanged-flush continuity, hidden-list and active-drag
immediacy, and disabled-preference automatic swaps. It also covers real
held-drag/drag-to-Manual behavior, 160 ms watchlist stack transitions and rapid
retargeting, initial/same-list/open-menu guards, chart and selection
preservation, GTK reduced motion, and persistence of the default-on **Watchlist
animations** preference. It writes real mid-transition screenshots under
`$UI_RUN_DIR`.

`tools/ui/dropdown-scroll-smoke.sh` drives real multi-notch bursts over the
screener provider, news scope, and overview symbol picker. It checks immediate
visible previews against unchanged committed state, final wrap-around
selections, exactly one request generation, one scanner/feed request, no
intermediate overview loads, and immediate-click cancellation. The watchlist
sorting suite covers the same preview boundary for the custom watchlist picker.
`scroll-probe.sh` reads status in the input process to avoid shell timing races;
its optional `click` argument injects an immediate primary click. Local fixtures
are used where possible, and a loopback-only proxy blocks external HTTPS requests.

`tools/ui/dropdown-style-smoke.sh` captures static and model-backed dropdowns
in Dark and Light themes, selects them by keyboard, checks a real 900×600 narrow
window, and guards the popup edges against native black margin/corner artifacts.

`wait.sh` polls every 0.2 seconds by default. Set `UI_WAIT_INTERVAL` to a
smaller number for short animation windows, and set `UI_WAIT_STATUS_FILE` to
save the exact JSON snapshot that satisfied the expression without a second
status-request race.

State lives in `$UI_RUN_DIR` (default `/tmp/opencode/alpacanvas-ui`);
override it with `UI_RUN_DIR` to keep multiple configurations around.

On CI runners and other hosts where WebKit's bubblewrap sandbox cannot create
a user namespace, export `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1` before
starting. The smoke test sets it itself because it only loads local fixtures.

Xvfb has no compositing manager, so popovers and tooltips render their
transparent corners as black. That band belongs to the harness, not the app;
take popover screenshots on a desktop session when the corners matter.
