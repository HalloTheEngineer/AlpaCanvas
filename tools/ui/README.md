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
tools/ui/hover.sh 300 365          # pointer only, for :hover screenshots
tools/ui/scroll.sh 280 600 down 5
tools/ui/type.sh "AAPL"
tools/ui/status.sh               # dev-status JSON snapshot
tools/ui/wait.sh 's["news"]["reader"]["mode"] == "native"' 20
tools/ui/stop.sh
```

`tools/ui/smoke.sh` runs the whole end-to-end check: the local article renders
natively, the short fixture falls back to WebKit, and both font settings
persist. It is safe to run without network access.

State lives in `$UI_RUN_DIR` (default `/tmp/opencode/alpacanvas-ui`);
override it with `UI_RUN_DIR` to keep multiple configurations around.

On CI runners and other hosts where WebKit's bubblewrap sandbox cannot create
a user namespace, export `WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1` before
starting. The smoke test sets it itself because it only loads local fixtures.

Xvfb has no compositing manager, so popovers and tooltips render their
transparent corners as black. That band belongs to the harness, not the app;
take popover screenshots on a desktop session when the corners matter.
