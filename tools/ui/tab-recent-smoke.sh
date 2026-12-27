#!/usr/bin/env bash
# Verify optional held-Ctrl recently-used tab navigation with real key events.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export FINNHUB_API_KEY=""
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

stop_and_wait() {
  # Avoid terminating the app during its delayed config write.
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
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and len(s["tabs"]) == 1' 20 >/dev/null
expected=2
for symbol in AAPL MSFT NVDA; do
  "$here/action.sh" dev-open-tab "chart:$symbol"
  "$here/wait.sh" 'len(s["tabs"]) == '"$expected" 10 >/dev/null
  expected=$((expected + 1))
done

python3 - "$UI_ROOT" "$UI_RUN_DIR" "$DISPLAY" "$UI_CONFIG/alpa/workspace.toml" <<'PY'
import json
from pathlib import Path
import subprocess
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

root = Path(sys.argv[1])
run = Path(sys.argv[2])
workspace = Path(sys.argv[4])
ui = root / "tools/ui"
d = display.Display(sys.argv[3])


def action(name, value=None):
    command = [str(ui / "action.sh"), name]
    if value is not None:
        command.append(str(value))
    subprocess.run(command, check=True, stdout=subprocess.DEVNULL)


def status(name):
    path = run / f"recent-{name}.json"
    action("dev-status", path)
    return json.loads(path.read_text())


def wait(expression, timeout=5):
    subprocess.run(
        [str(ui / "wait.sh"), expression, str(timeout)],
        check=True,
        stdout=subprocess.DEVNULL,
    )


def activate(index):
    action("dev-activate-tab", index)
    wait(f's["active_index"] == {index}')


def keycode(name):
    return d.keysym_to_keycode(XK.string_to_keysym(name))


def down(name):
    xtest.fake_input(d, X.KeyPress, keycode(name))
    d.sync()
    time.sleep(0.04)


def up(name):
    xtest.fake_input(d, X.KeyRelease, keycode(name))
    d.sync()
    time.sleep(0.04)


def tap(name):
    down(name)
    up(name)
    time.sleep(0.12)


def ctrl_tab():
    down("Control_L")
    try:
        tap("Tab")
    finally:
        up("Control_L")
    time.sleep(0.12)


initial = status("initial")
assert initial["recent_tab_switching"] is False, initial
assert initial["recent_tabs"]["navigating"] is False, initial

# Default-off behavior remains literal tab-bar order: MSFT -> NVDA.
activate(2)
before = status("default-before")
ctrl_tab()
after = status("default-after")
assert after["active_index"] == 3, after
assert after["active_id"] == after["tab_ids"][3], after
assert after["recent_tabs"]["navigating"] is False, after
assert after["workspace_revision"] == before["workspace_revision"] + 1, (before, after)
print("default-off Ctrl+Tab follows tab-bar order")

# Establish MRU [MSFT, AAPL, SPY, NVDA], which differs from tab-bar order.
activate(0)
activate(1)
activate(2)
action("dev-set-recent-tab-switching", "on")
before = status("mru-before")
spy, aapl, msft, nvda = before["tab_ids"]
history = [msft, aapl, spy, nvda]
assert before["recent_tab_switching"] is True, before
assert before["recent_tabs"]["history"] == history, before
revision = before["workspace_revision"]
wait('not s["workspace_save_pending"]')
workspace_before = workspace.read_bytes()

# Hold Ctrl through forward, forward, and reverse steps. Neither history nor
# the workspace may change until the final Ctrl release.
down("Control_L")
shift_down = False
try:
    tap("Tab")
    first = status("mru-first")
    assert first["active_id"] == aapl and first["active_index"] == 1, first
    assert first["recent_tabs"]["navigating"] is True, first
    assert first["recent_tabs"]["original"] == msft, first
    assert first["recent_tabs"]["target"] == aapl, first

    tap("Tab")
    second = status("mru-second")
    assert second["active_id"] == spy and second["active_index"] == 0, second
    assert second["recent_tabs"]["target"] == spy, second

    down("Shift_L")
    shift_down = True
    tap("Tab")
    up("Shift_L")
    shift_down = False
    third = status("mru-third")
    assert third["active_id"] == aapl and third["active_index"] == 1, third
    assert third["recent_tabs"]["target"] == aapl, third

    for snapshot in (first, second, third):
        assert snapshot["recent_tabs"]["history"] == history, snapshot
        assert snapshot["workspace_revision"] == revision, snapshot
        assert workspace.read_bytes() == workspace_before
finally:
    if shift_down:
        up("Shift_L")
    up("Control_L")
time.sleep(0.15)
committed = status("mru-committed")
assert committed["active_id"] == aapl, committed
assert committed["recent_tabs"]["navigating"] is False, committed
assert committed["recent_tabs"]["history"] == [aapl, msft, spy, nvda], committed
assert committed["workspace_revision"] == revision + 1, (before, committed)
print("held Ctrl walks full MRU, Shift reverses, and release commits once")

# A subsequent short press starts from the newly committed MRU order.
before = committed
ctrl_tab()
after = status("mru-next")
assert after["active_id"] == msft and after["active_index"] == 2, after
assert after["recent_tabs"]["history"] == [msft, aapl, spy, nvda], after
assert after["workspace_revision"] == before["workspace_revision"] + 1, after

# Escape restores the original tab and releases nothing to commit afterward.
before = after
down("Control_L")
try:
    tap("Tab")
    preview = status("escape-preview")
    assert preview["active_id"] == aapl, preview
    assert preview["recent_tabs"]["navigating"] is True, preview
    tap("Escape")
    canceled = status("escape-canceled")
    assert canceled["active_id"] == msft and canceled["active_index"] == 2, canceled
    assert canceled["recent_tabs"]["navigating"] is False, canceled
    assert canceled["recent_tabs"]["history"] == before["recent_tabs"]["history"], canceled
    assert canceled["workspace_revision"] == before["workspace_revision"], canceled
finally:
    up("Control_L")
time.sleep(0.12)
after_escape = status("escape-released")
assert after_escape["workspace_revision"] == before["workspace_revision"], after_escape
assert after_escape["active_id"] == msft, after_escape
print("Escape cancels without history or workspace writes")

# Explicit activation during a preview commits that direct choice, and the
# later Ctrl release is a no-op.
before = after_escape
down("Control_L")
try:
    tap("Tab")
    assert status("direct-preview")["recent_tabs"]["navigating"] is True
    action("dev-activate-tab", 3)
    time.sleep(0.15)
    direct = status("direct-after")
finally:
    up("Control_L")
time.sleep(0.12)
direct_released = status("direct-released")
assert direct["active_id"] == nvda and direct["active_index"] == 3, direct
assert direct["recent_tabs"]["navigating"] is False, direct
assert direct["recent_tabs"]["history"] == [nvda, msft, aapl, spy], direct
assert direct["workspace_revision"] == before["workspace_revision"] + 1, direct
assert direct_released["workspace_revision"] == direct["workspace_revision"]
print("direct activation ends preview and records the chosen tab")

# Closing the previewed tab ends the session and prunes its stable ID.
before = direct_released
down("Control_L")
try:
    tap("Tab")
    preview = status("close-preview")
    assert preview["active_id"] == msft, preview
    assert preview["recent_tabs"]["navigating"] is True, preview
    action("dev-close-tab")
    time.sleep(0.15)
    closed = status("close-after")
finally:
    up("Control_L")
time.sleep(0.12)
closed_released = status("close-released")
assert closed["active_id"] == nvda and closed["active_index"] == 2, closed
assert msft not in closed["tab_ids"], closed
assert closed["recent_tabs"]["history"] == [nvda, aapl, spy], closed
assert closed["recent_tabs"]["navigating"] is False, closed
assert closed["workspace_revision"] == before["workspace_revision"] + 1, closed
assert closed_released["workspace_revision"] == closed["workspace_revision"]
print("tab closure ends preview and prunes closed IDs")

# Opening a dialog removes main-window focus and restores the original tab.
before = closed_released
down("Control_L")
try:
    tap("Tab")
    preview = status("focus-preview")
    assert preview["active_id"] == aapl, preview
    assert preview["recent_tabs"]["navigating"] is True, preview
    action("dev-open-settings")
    time.sleep(0.4)
    focused = status("focus-canceled")
finally:
    up("Control_L")
time.sleep(0.12)
focus_released = status("focus-released")
assert focused["settings"]["open"] is True, focused
assert focused["active_id"] == nvda and focused["active_index"] == 2, focused
assert focused["recent_tabs"]["navigating"] is False, focused
assert focused["recent_tabs"]["history"] == before["recent_tabs"]["history"], focused
assert focused["workspace_revision"] == before["workspace_revision"], focused
assert focus_released["workspace_revision"] == before["workspace_revision"]
action("dev-close-settings")
time.sleep(0.15)
print("focus loss cancels without history or workspace writes")

# Leave AAPL active with a non-default history for the restart assertion.
activate(1)
restart_before = status("restart-before")
assert restart_before["recent_tabs"]["history"] == [aapl, nvda, spy], restart_before
(run / "recent-restart-expected.json").write_text(json.dumps({
    "old_history": restart_before["recent_tabs"]["history"],
    "active_title": restart_before["active_title"],
}))
PY

stop_and_wait
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and len(s["tabs"]) == 3' 20 >/dev/null
python3 - "$UI_ROOT" "$UI_RUN_DIR" "$UI_CONFIG/alpa/ui.toml" <<'PY'
import json
from pathlib import Path
import subprocess
import sys
import tomllib

root = Path(sys.argv[1])
run = Path(sys.argv[2])
path = run / "recent-restarted.json"
subprocess.run(
    [str(root / "tools/ui/status.sh"), str(path)],
    check=True,
    stdout=subprocess.DEVNULL,
)
state = json.loads(path.read_text())
expected = json.loads((run / "recent-restart-expected.json").read_text())
ids = state["tab_ids"]
active = state["active_id"]
assert state["recent_tab_switching"] is True, state
assert state["active_title"] == expected["active_title"], (state, expected)
assert state["recent_tabs"]["navigating"] is False, state
assert state["recent_tabs"]["history"] == [active] + [id for id in ids if id != active], state
assert state["recent_tabs"]["history"] != expected["old_history"], state
assert state["workspace_revision"] == 0, state
with open(sys.argv[3], "rb") as stream:
    config = tomllib.load(stream)
assert config["recent_tab_switching"] is True
print("preference persists; MRU history resets from restored tab order")
PY
