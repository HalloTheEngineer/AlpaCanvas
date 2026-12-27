#!/usr/bin/env bash
# Offline checks for the display-only Webull chart fallback.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

"$here/stop.sh" >/dev/null 2>&1 || true
rm -rf "$UI_CONFIG" "$UI_CACHE"
mkdir -p "$UI_CONFIG/alpa"

"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 25 >/dev/null
# Freeze periodic refreshes so an injected series is not replaced mid-check.
"$here/action.sh" dev-set-refresh 300
sleep 0.5
"$here/action.sh" dev-add-indicator sma:20
"$here/wait.sh" 'sum(s["chart"]["indicator_points"]) > 0' 5 >/dev/null

# Webull fallback: own series, own label, and no indicators computed on it.
"$here/action.sh" dev-webull-fallback
"$here/wait.sh" 's["chart"]["fallback"] and s["chart"]["bars"] == 120' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/chart-fallback.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-fallback.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["fallback"] is True, chart
assert chart["bars"] == 120, chart
# The label names the source and the dates the series actually covers.
assert "Webull fallback" in chart["status"], chart
assert " – " in chart["status"], chart
assert sum(chart["indicator_points"]) == 0, chart
print("fallback series labelled and kept out of indicators")
PY
sleep 0.4
"$here/shot.sh" "$UI_RUN_DIR/chart-fallback.png" 1200x760+0+0 >/dev/null

# A backfill page from the primary provider cannot be merged into the
# fallback series: the page is dropped and the series stays as it was.
"$here/action.sh" dev-bars-older
"$here/status.sh" "$UI_RUN_DIR/chart-backfill.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-backfill.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["fallback"] is True, chart
assert chart["bars"] == 120, chart
print("backfill page of another provider is not merged into the fallback")
PY

# Recovery: the primary series replaces the whole fallback series, and the
# newer fallback tail does not survive as an extra bar. The fixture prices make
# that visible: fallback closes are near 100, primary closes near 200.
"$here/action.sh" dev-webull-primary
"$here/wait.sh" 'not s["chart"]["fallback"] and s["chart"]["bars"] >= 130' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/chart-primary.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-primary.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["fallback"] is False, chart
# A live bar from the primary provider may arrive during the check, so the
# count is a floor. A fallback candle surviving as the newest bar would close
# near 112 (fixture) instead of near the primary series or live prices.
assert chart["raw_last_close"] > 150.0, chart
assert chart["bars"] >= 130, chart
assert "Webull fallback" not in chart["status"], chart
assert sum(chart["indicator_points"]) > 0, chart
print("primary series replaces the fallback and restores indicators")
PY
echo "Chart fallback smoke test passed."
