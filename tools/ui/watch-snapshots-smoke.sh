#!/usr/bin/env bash
# Offline checks for the optional Webull snapshot popover.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"
mkdir -p "$UI_CONFIG/alpa"

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null
"$here/key.sh" w ctrl shift
sleep 1

# Webull is off by default, so the button is hidden until the fixture opens it.
"$here/wait.sh" 's["watch_snapshots"]["visible"] is False' 5 >/dev/null
"$here/action.sh" dev-watch-snapshots
"$here/wait.sh" 's["watch_snapshots"]["open"] and len(s["watch_snapshots"]["rows"]) == 3' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/snapshots.json" >/dev/null
python3 - "$UI_RUN_DIR/snapshots.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_snapshots"]
rows = {row["symbol"]: row for row in state["rows"]}
assert state["visible"] is False, state
assert state["open"] is True, state
assert state["error"] is None, state
aapl = rows["AAPL"]
assert aapl["price"] == 345.67, aapl
assert aapl["change_ratio"] == 0.0095, aapl
assert aapl["age"].endswith("d ago"), aapl
assert aapl["quote_at"], aapl
spy = rows["SPY"]
assert spy["price"] is None, spy
assert "No snapshot returned" in spy["note"], spy
assert spy["age"] == "", spy
assert "fixture" in state["source"], state
print("snapshot rows, ages, and missing returns passed")
PY
sleep 0.4
"$here/shot.sh" "$UI_RUN_DIR/watch-snapshots.png" 1200x760+0+0 >/dev/null

# A failed refresh keeps the last rows and states the failure.
"$here/action.sh" dev-watch-snapshots-error
"$here/wait.sh" 's["watch_snapshots"]["error"] and len(s["watch_snapshots"]["rows"]) == 3' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/snapshots-error.json" >/dev/null
python3 - "$UI_RUN_DIR/snapshots-error.json" <<'PY'
import json
import sys

state = json.load(open(sys.argv[1]))["watch_snapshots"]
assert "provider unavailable" in state["error"], state
assert len(state["rows"]) == 3, state
print("failed refresh keeps the last snapshot")
PY
"$here/key.sh" Escape
echo "Watchlist snapshots smoke test passed."
