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

`tools/ui/watchlist-motion-smoke.sh` verifies explicit-sort start/finish and
rapid generation replacement, unchanged and hidden-list orders, live-quote and
metric-arrival immediate sorting, real held-drag/drag-to-Manual behavior, 160 ms
watchlist stack transitions and rapid retargeting, initial/same-list/open-menu
guards, chart and selection preservation, GTK reduced motion, and persistence
of the default-on **Watchlist animations** preference. It writes real mid-transition
screenshots under `$UI_RUN_DIR`.

`tools/ui/dropdown-scroll-smoke.sh` drives real multi-notch bursts over the
screener provider, news scope, and overview symbol picker. It checks immediate
visible previews against unchanged committed state, final wrap-around
selections, exactly one request generation, one scanner/feed request, no
intermediate overview loads, and immediate-click cancellation. The watchlist
sorting suite covers the same preview boundary for the custom watchlist picker.
`scroll-probe.sh` reads status in the input process to avoid shell timing races;
its optional `click` argument injects an immediate primary click. Local fixtures
are used where possible, and a loopback-only proxy blocks external HTTPS requests.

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
