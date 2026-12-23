#!/usr/bin/env bash
# Verify real watchlist-picker drag reordering, click handling, and persistence.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export FINNHUB_API_KEY=""
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

stop_and_wait() {
  # Avoid terminating the app during its delayed, non-atomic config write.
  sleep 1.2
  "$here/stop.sh" >/dev/null 2>&1 || true
  for _ in $(seq 1 50); do
    if ! pgrep -f "^$UI_BIN gui$" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  echo "GUI did not exit before restart" >&2
  return 1
}

stop_and_wait
"$here/start.sh" --reset
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null
stop_and_wait
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
text = path.read_text()
assert text.strip(), "GUI config was empty after shutdown"
assert "\n[motion]" in text
addition = """
[[watchlists]]
name = "Second"
symbols = ["AMD", "AMZN", "AAPL"]

[[watchlists]]
name = "Third"
symbols = ["NVDA", "MSFT"]
"""
assert 'name = "Second"' not in text
text = text.replace("\n[motion]", addition + "\n[motion]", 1)
text = text.replace('look = "classic"', 'look = "tradingview"', 1)
text = text.replace("watch_open = false", "watch_open = true", 1)
path.write_text(text)
PY

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and len(s["watch_sort"]["lists"]) == 3' 20 >/dev/null
"$here/action.sh" dev-open-watch-picker
"$here/wait.sh" 's["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/order-initial.json" >/dev/null
python3 - "$UI_RUN_DIR/order-initial.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert state["ids"] == [0, 1, 2], state
assert state["buttons"] == state["ids"], state
assert state["names"] == ["Main", "Second", "Third"], state
assert state["selected"] == 0 and state["picker_open"], state
print("initial picker model and button order passed")
PY

# Drag Main from the first row onto the bottom half of Third. The model must
# not move until the drop, and the popover must survive the drag release.
python3 - "$DISPLAY" "$UI_ACTION_DEST" "$UI_ACTION_PATH" "$UI_RUN_DIR/order-drag-mid.json" <<'PY'
import subprocess
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, dest, path, mid_file = sys.argv[1:]
d = display.Display(screen)

def action(name, value=None):
    params = "[]" if value is None else f"[<'{value}'>]"
    subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", dest,
            "--object-path", path, "--method", "org.gtk.Actions.Activate",
            name, params, "{}",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )

xtest.fake_input(d, X.MotionNotify, x=1080, y=182)
d.sync()
time.sleep(0.1)
xtest.fake_input(d, X.ButtonPress, 1)
d.sync()
time.sleep(0.15)
try:
    for step in range(1, 16):
        y = round(182 + (270 - 182) * step / 15)
        xtest.fake_input(d, X.MotionNotify, x=1080, y=y)
        d.sync()
        time.sleep(0.035)
    action("dev-status", mid_file)
finally:
    xtest.fake_input(d, X.ButtonRelease, 1)
    d.sync()
PY
python3 - "$UI_RUN_DIR/order-drag-mid.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert state["drag_active"] and state["click_suppressed"], state
assert state["ids"] == [0, 1, 2] and state["buttons"] == [0, 1, 2], state
assert state["picker_open"] and state["selected"] == 0, state
print("held drag keeps model, selection, and popover unchanged")
PY
"$here/wait.sh" 's["watch_sort"]["watch_order"]["ids"] == [1, 2, 0] and s["watch_sort"]["watch_order"]["buttons"] == [1, 2, 0] and not s["watch_sort"]["watch_order"]["drag_active"]' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/order-drag-final.json" >/dev/null
"$here/shot.sh" "$UI_RUN_DIR/order-drag-final.png" 1200x760+0+0
python3 - "$UI_RUN_DIR/order-drag-final.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert state["names"] == ["Second", "Third", "Main"], state
assert state["selected"] == 0 and state["picker_open"], state
assert state["click_suppressed"], state
print("drop reorders model/buttons and preserves selection/popover")
PY

# A genuine press in blank picker space also clears drag-click suppression.
# The release closes the popover without changing selection or order.
"$here/click.sh" 970 280
"$here/wait.sh" 'not s["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/order-blank-click.json" >/dev/null
python3 - "$UI_RUN_DIR/order-blank-click.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert not state["click_suppressed"] and not state["drag_active"], state
assert state["selected"] == 0 and state["ids"] == [1, 2, 0], state
assert state["buttons"] == [1, 2, 0] and not state["picker_open"], state
print("blank post-drag click clears suppression and closes the picker")
PY

# Reopen the picker and verify the rail-button path as well. Clicking Second
# (now the first row) selects it and closes the popover normally.
"$here/action.sh" dev-open-watch-picker
"$here/wait.sh" 's["watch_sort"]["watch_picker_open"]' 5 >/dev/null
python3 - "$DISPLAY" <<'PY'
import sys
import time
from Xlib import X, display
from Xlib.ext import xtest

d = display.Display(sys.argv[1])
xtest.fake_input(d, X.MotionNotify, x=1080, y=182)
d.sync()
time.sleep(0.05)
xtest.fake_input(d, X.ButtonPress, 1)
d.sync()
time.sleep(0.05)
xtest.fake_input(d, X.ButtonRelease, 1)
d.sync()
PY
"$here/wait.sh" 's["watch_sort"]["watch_order"]["selected"] == 1 and not s["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/order-next-click.json" >/dev/null
python3 - "$UI_RUN_DIR/order-next-click.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert not state["click_suppressed"] and not state["drag_active"], state
assert state["ids"] == [1, 2, 0] and state["buttons"] == [1, 2, 0], state
print("post-drag click suppression clears on the next genuine press")
PY

# Save a non-trivial order with Main selected, then restart. IDs are assigned
# from saved order at load, while selection is restored by the list name.
"$here/action.sh" dev-select-watch-list Main
"$here/action.sh" dev-reorder-watch-list '2|1|before'
"$here/wait.sh" 's["watch_sort"]["watch_order"]["ids"] == [2, 1, 0] and s["watch_sort"]["watch_order"]["selected"] == 0' 5 >/dev/null
sleep 0.8
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import sys
import tomllib

with open(sys.argv[1], "rb") as stream:
    config = tomllib.load(stream)
assert [list["name"] for list in config["watchlists"]] == ["Third", "Second", "Main"]
print("reordered watchlist vector is saved")
PY
stop_and_wait
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and s["watch_sort"]["watch_order"]["names"] == ["Third", "Second", "Main"]' 20 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/order-restarted.json" >/dev/null
python3 - "$UI_RUN_DIR/order-restarted.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert state["ids"] == [0, 1, 2] and state["buttons"] == [0, 1, 2], state
assert state["names"] == ["Third", "Second", "Main"], state
assert state["selected"] == 2 and state["names"][state["selected"]] == "Main", state
print("restart preserves order and restores Main selection by name")
PY

# Closed-picker scrolling reads the reordered vector. Main is last, so one
# downward notch wraps to Third, now first.
"$here/scroll.sh" 1050 130 down 1
"$here/wait.sh" 's["watch_sort"]["watch_order"]["selected"] == 0' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/order-scroll.json" >/dev/null
python3 - "$UI_RUN_DIR/order-scroll.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_sort"]["watch_order"]
assert state["selected"] == 0 and state["names"][0] == "Third", state
print("picker scrolling follows the reordered watchlist vector")
PY
