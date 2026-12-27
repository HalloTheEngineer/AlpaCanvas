#!/usr/bin/env bash
# End-to-end Bar Replay check using the offline market fixtures.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

finish() {
  code=$?
  if [ "$code" -ne 0 ]; then
    echo "--- status ---" >&2
    "$here/status.sh" >&2 || true
    for log in app mock feed; do
      echo "--- $log.log ---" >&2
      tail -40 "$UI_RUN_DIR/$log.log" >&2 || true
    done
  fi
  "$here/stop.sh"
  exit "$code"
}
trap finish EXIT

"$here/start.sh" --reset
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20
"$here/action.sh" dev-add-indicator sma
"$here/action.sh" dev-add-indicator script
"$here/status.sh" > "$UI_RUN_DIR/replay-live.json"
"$here/click.sh" 600 400
"$here/action.sh" dev-replay arm
"$here/wait.sh" 's["chart"]["replay"]["armed"]' 5
"$here/key.sh" Escape
"$here/wait.sh" 'not s["chart"]["replay"]["armed"] and not s["chart"]["replay"]["active"]' 5

"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"] and s["chart"]["replay"]["cursor"] == 150 and s["chart"]["bars"] == 151 and s["chart"]["indicator_points"] == [151, 151] and s["chart"]["last_time"] == s["chart"]["replay"]["cursor_time"]' 5
"$here/key.sh" Right
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 151 and s["chart"]["indicator_points"] == [152, 152]' 5
"$here/key.sh" Left
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 150 and s["chart"]["indicator_points"] == [151, 151]' 5

"$here/action.sh" dev-replay 'speed:4×'
"$here/key.sh" space
"$here/wait.sh" 's["chart"]["replay"]["playing"] and s["chart"]["replay"]["cursor"] >= 153' 5
"$here/key.sh" space
"$here/wait.sh" 'not s["chart"]["replay"]["playing"]' 5
"$here/status.sh" > "$UI_RUN_DIR/replay-before-refresh.json"
raw_close=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["chart"]["raw_last_close"])' "$UI_RUN_DIR/replay-before-refresh.json")
"$here/wait.sh" 's["chart"]["raw_last_close"] != '"$raw_close" 5
"$here/status.sh" > "$UI_RUN_DIR/replay-after-raw.json"
"$here/key.sh" F5
sleep 1
"$here/status.sh" > "$UI_RUN_DIR/replay-after-refresh.json"
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
before = json.loads((root / "replay-before-refresh.json").read_text())["chart"]
after_raw = json.loads((root / "replay-after-raw.json").read_text())["chart"]
after = json.loads((root / "replay-after-refresh.json").read_text())["chart"]
assert after_raw["raw_last_close"] != before["raw_last_close"]
fields = [
    "bars", "last_time", "last_close", "indicator_last_values",
    "indicator_points", "offset", "visible", "price_range", "range", "replay",
]
for field in fields:
    assert before[field] == after_raw[field], ("raw", field, before[field], after_raw[field])
    assert before[field] == after[field], ("refresh", field, before[field], after[field])
print("raw-update and refresh isolation passed")
PY

"$here/action.sh" dev-set-log on
"$here/wait.sh" 's["chart"]["log_scale"] and s["chart"]["range"][0] > 0' 5
"$here/action.sh" dev-set-log off
"$here/wait.sh" 'not s["chart"]["log_scale"] and s["chart"]["range"][0] > 0' 5
"$here/shot.sh" "$UI_RUN_DIR/replay-wide.png" 1200x760+0+0
"$here/shot.sh" "$UI_RUN_DIR/replay-narrow.png" 700x600+0+0

"$here/key.sh" Escape
"$here/wait.sh" 'not s["chart"]["replay"]["active"] and s["chart"]["bars"] == s["chart"]["raw_bars"]' 5
"$here/scroll.sh" 400 500 down 1 alt
"$here/wait.sh" 'not s["chart"]["auto_scale"] and s["chart"]["price_range"] is not None' 5
"$here/status.sh" > "$UI_RUN_DIR/replay-manual-before.json"
"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"]' 5
"$here/scroll.sh" 400 500 up 1 alt
sleep 1
"$here/action.sh" dev-replay exit
"$here/status.sh" > "$UI_RUN_DIR/replay-manual-after.json"
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys

root = pathlib.Path(sys.argv[1])
before = json.loads((root / "replay-manual-before.json").read_text())["chart"]
after = json.loads((root / "replay-manual-after.json").read_text())["chart"]
for field in ["offset", "visible", "price_range"]:
    assert before[field] == after[field], (field, before[field], after[field])
assert after["bars"] == after["raw_bars"]
print("manual viewport restoration passed")
PY

"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"]' 5
"$here/action.sh" dev-toggle-account
"$here/wait.sh" 'not s["chart"]["replay"]["active"] and not s["workspace_save_pending"] and not s["workspace_save_error"]' 5
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
import tomllib

root = pathlib.Path(sys.argv[1])
before = json.loads((root / "replay-manual-after.json").read_text())["chart"]
with (root / "config" / "alpa" / "workspace.toml").open("rb") as stream:
    workspace = tomllib.load(stream)
chart = next(tab for tab in workspace["tabs"] if tab["kind"] == "chart")
assert chart["offset"] == before["offset"]
assert chart["visible"] == before["visible"]
assert (chart["price_low"], chart["price_high"]) == tuple(before["price_range"])
assert all("replay" not in key for tab in workspace["tabs"] for key in tab)
print("session-only workspace persistence passed")
PY
"$here/action.sh" dev-toggle-account
"$here/wait.sh" 'not s["chart"]["replay"]["active"]' 5

"$here/action.sh" dev-replay start:50
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 50 and s["chart"]["offset"] == 0 and s["chart"]["range"][0] > 0' 5
"$here/action.sh" dev-replay exit
"$here/wait.sh" 'not s["chart"]["replay"]["active"]' 5

# Every context change terminates replay and restores the normal live chart.
"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"]' 5
"$here/click.sh" 600 400
"$here/key.sh" 2
"$here/wait.sh" 'not s["chart"]["replay"]["active"] and s["chart"]["timeframe"] == "5Min"' 5
"$here/key.sh" 5
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["raw_bars"] >= 240' 10

"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"]' 5
"$here/action.sh" dev-set-extended off
"$here/wait.sh" 'not s["chart"]["replay"]["active"]' 5
"$here/action.sh" dev-set-extended on
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 5

"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"]' 5
"$here/action.sh" dev-set-market-data tradingview
"$here/wait.sh" 'not s["chart"]["replay"]["active"]' 5
"$here/action.sh" dev-set-market-data alpaca
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 15

"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"]' 5
"$here/action.sh" dev-search AAPL
"$here/action.sh" dev-activate-search
"$here/wait.sh" 'not s["chart"]["replay"]["active"] and s["chart"]["symbol"] == "AAPL"' 10
"$here/action.sh" dev-search SPY
"$here/action.sh" dev-activate-search
"$here/wait.sh" 's["chart"]["symbol"] == "SPY" and s["chart"]["raw_bars"] >= 240' 15
"$here/wait.sh" 'not s["chart"]["replay"]["active"]' 5

echo "Bar Replay UI smoke test passed."
