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

# Each marker carries a clickable badge above the time axis.
"$here/status.sh" "$UI_RUN_DIR/chart-badges.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-badges.json" <<'PY'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
assert chart["badges"] == 4, chart["badges"]
assert chart["badge_popover"] is False, chart
print("every marker has a badge")
PY
click_badge() {
  "$here/status.sh" "$UI_RUN_DIR/chart-badges.json" >/dev/null
  read -r x y < <(python3 - "$UI_RUN_DIR/chart-badges.json" <<'PYBADGE'
import json
import sys

chart = json.load(open(sys.argv[1]))["chart"]
centers = chart["badge_centers"]
assert centers and len(centers) == chart["badges"], (centers, chart["badges"])
x, y = centers[len(centers) // 2]
print(round(x), round(y))
PYBADGE
  )
  "$here/click.sh" "$x" "$y"
  "$here/wait.sh" 's["chart"]["badge_popover"]' 5 >/dev/null
  "$here/shot.sh" "$UI_RUN_DIR/$1.png" 1200x760+0+0 >/dev/null
  "$here/action.sh" dev-chart-badge-close
  "$here/wait.sh" 'not s["chart"]["badge_popover"]' 5 >/dev/null
}

click_badge chart-events
# Zoom and pan through the real chart input, then open a badge at 150% UI scale.
"$here/scroll.sh" 650 350 up 2
"$here/wait.sh" 'not s["chart"]["animated"] and s["chart"]["visible"] < 140' 10 >/dev/null
"$here/drag.sh" 620 390 715 390
"$here/wait.sh" 'not s["chart"]["animated"] and s["chart"]["relative_offset"] > 0' 10 >/dev/null
"$here/action.sh" dev-set-ui-scale 150
"$here/wait.sh" 's["ui_scale"] == 150 and s["chart"]["badges"] > 0' 10 >/dev/null
click_badge chart-events-scaled
"$here/action.sh" dev-set-ui-scale 100
echo "badge clicks open event details at default scale and after zoom, pan, and UI scaling"

# A fallback answer that reaches the panel after the primary series must be
# dropped: it would replace a full series and switch indicators off.
"$here/status.sh" "$UI_RUN_DIR/chart-primary.json" >/dev/null
"$here/action.sh" dev-webull-late-fallback
sleep 0.6
"$here/status.sh" "$UI_RUN_DIR/chart-late-fallback.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-primary.json" "$UI_RUN_DIR/chart-late-fallback.json" <<'PY'
import json
import sys

before = json.load(open(sys.argv[1]))["chart"]
after = json.load(open(sys.argv[2]))["chart"]
assert before["fallback"] is False, before
assert after["fallback"] is False, after
assert after["raw_bars"] == before["raw_bars"], (before["raw_bars"], after["raw_bars"])
# The live tail keeps moving, so only the series identity and its length are
# compared here.
assert after["status"].find("Webull fallback") < 0, after["status"]
print("a fallback that lands after the primary series is dropped")
PY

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
assert chart["raw_bars"] == 120, chart["raw_bars"]
assert len(chart["events"]["markers"]) == 4, chart
print("markers survive the fallback series without mixing providers")
PY

# An older fallback answer must not undo the one on screen, and the primary
# provider still replaces a fallback series whole.
"$here/status.sh" "$UI_RUN_DIR/chart-stale-before.json" >/dev/null
"$here/action.sh" dev-webull-stale
sleep 0.6
"$here/status.sh" "$UI_RUN_DIR/chart-stale-after.json" >/dev/null
python3 - "$UI_RUN_DIR/chart-stale-before.json" "$UI_RUN_DIR/chart-stale-after.json" <<'PY'
import json
import sys

before = json.load(open(sys.argv[1]))["chart"]
after = json.load(open(sys.argv[2]))["chart"]
assert after["fallback"] is True, after
assert after["raw_bars"] == before["raw_bars"], (before["raw_bars"], after["raw_bars"])
assert after["raw_last_close"] == before["raw_last_close"], after
assert after["raw_last_time"] == before["raw_last_time"], after
print("an older fallback answer does not replace a newer one")
PY
"$here/action.sh" dev-webull-primary
# The primary series replaces the fallback; a newer live bar may sit on top.
"$here/wait.sh" 'not s["chart"]["fallback"] and s["chart"]["raw_bars"] >= 130' 5 >/dev/null
echo "the primary series replaces the fallback whole"
echo "Chart events smoke test passed."
