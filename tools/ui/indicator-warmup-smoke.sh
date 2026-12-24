#!/usr/bin/env bash
# Indicator warmup: a 200-period average must have prior bars even when the
# viewport is shifted away from the newest candle.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"
export UI_NEWS_SOURCES=local

cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
}
trap cleanup EXIT

"$here/start.sh" --reset >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 200' 20 >/dev/null

"$here/action.sh" dev-clear-indicators
"$here/action.sh" dev-add-indicator sma:200
"$here/action.sh" dev-set-candle-offset 120
"$here/wait.sh" 's["chart"]["indicator_warmup"] == 200 and not s["chart"]["history_loading"] and s["chart"]["raw_bars"] - s["chart"]["offset"] - s["chart"]["visible"] >= 200' 30 >/dev/null

"$here/status.sh" >/dev/null
python3 - "$UI_RUN_DIR/status.json" <<'PY'
import json
import sys
chart = json.load(open(sys.argv[1]))["chart"]
prefix = chart["raw_bars"] - chart["offset"] - chart["visible"]
assert chart["indicator_warmup"] == 200
assert prefix >= 200, (chart["raw_bars"], chart["offset"], chart["visible"], prefix)
assert not chart["history_loading"]
print("200-period indicator has", prefix, "warmup bars before the visible window")
PY

"$here/shot.sh" "$UI_RUN_DIR/indicator-warmup.png" 1200x760+0+0 >/dev/null
echo "Indicator warmup smoke test passed."
