#!/usr/bin/env bash
# Offline checks for earnings markers on the price chart.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"
mkdir -p "$UI_CONFIG/alpa"

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null
# Freeze periodic refreshes so the injected bars and markers stay put.
"$here/action.sh" dev-set-refresh 300
sleep 0.5

"$here/action.sh" dev-chart-events
"$here/wait.sh" 'len(s["chart"]["events"]["markers"]) == 4' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/chart-events.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-events.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
markers = chart["events"]["markers"]
assert len(markers) == 4, chart
assert chart["events"]["source"] == "fixture", chart
earnings = [m for m in markers if m["kind"] == "earnings"]
dividends = [m for m in markers if m["kind"] == "dividend"]
splits = [m for m in markers if m["kind"] == "split"]
assert len(earnings) == 2 and len(dividends) == 1 and len(splits) == 1, markers
reported = [m for m in earnings if m["reported"]]
scheduled = [m for m in earnings if not m["reported"]]
# Every marker keeps its own figures: EPS for earnings, cash for a dividend,
# a ratio for a split.
assert len(reported) == 1 and len(scheduled) == 1, earnings
assert reported[0]["label"] == "FY2026 Q2", earnings
assert reported[0]["actual_eps"] is not None, earnings
assert scheduled[0]["label"] == "FY2026 Q3", earnings
assert scheduled[0]["actual_eps"] is None, earnings
assert dividends[0]["amount"] == 0.27, dividends
assert dividends[0]["ratio"] is None, dividends
assert splits[0]["ratio"] == "10:1", splits
assert splits[0]["actual_eps"] is None and splits[0]["amount"] is None, splits
print("earnings, dividend, and split markers keep their own figures")
PY
sleep 0.4
"$here/shot.sh" "$UI_RUN_DIR/chart-events.png" 1200x760+0+0 >/dev/null

# A fallback series is display-only, but markers describe the listing, so
# they stay visible on it without changing anything else.
"$here/action.sh" dev-webull-fallback
"$here/wait.sh" 's["chart"]["fallback"]' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/chart-events-fallback.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-events-fallback.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["fallback"] is True, chart
assert len(chart["events"]["markers"]) == 4, chart
print("markers survive the fallback series without mixing providers")
PY
echo "Chart events smoke test passed."
