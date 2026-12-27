#!/usr/bin/env bash
# Verify the allocated drawer and chart, as well as the saved preference.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"
export UI_NEWS_SOURCES=local
export HTTPS_PROXY=http://127.0.0.1:9 https_proxy=http://127.0.0.1:9
export NO_PROXY=127.0.0.1,localhost no_proxy=127.0.0.1,localhost
unset FINNHUB_API_KEY FINNHUB_BASE_URL
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

close_app() {
  local pid state
  pid="$(cat "$UI_RUN_DIR/app.pid")"
  "$here/action.sh" dev-close-window >/dev/null
  for _ in $(seq 1 50); do
    state="$(ps -o stat= -p "$pid" | tr -d ' ' || true)"
    if [[ -z "$state" || "$state" == Z* ]]; then
      "$here/stop.sh" >/dev/null
      return
    fi
    sleep 0.1
  done
  echo "AlpaCanvas did not close normally" >&2
  return 1
}

start_app() {
  "$here/start.sh" >/dev/null
  "$here/wait.sh" 's["watch_drawer"]["chart_width"] >= 500' 15 >/dev/null
}

assert_saved_width() {
  python3 - "$UI_CONFIG/alpa/ui.toml" "$1" <<'PY'
import sys
import tomllib
with open(sys.argv[1], "rb") as stream:
    width = tomllib.load(stream)["layout"]["watch_width"]
assert width == int(sys.argv[2]), (width, sys.argv[2])
PY
}

seed_layout() {
  python3 - "$UI_CONFIG/alpa/ui.toml" "$@" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
width, window_width, watch_open, maximized = sys.argv[2:]
values = {
    "window_width": window_width,
    "window_height": "760",
    "window_maximized": maximized,
    "watch_open": watch_open,
    "watch_width": width,
}
lines = path.read_text().splitlines()
seen = set()
for index, line in enumerate(lines):
    for key, value in values.items():
        if line.startswith(key + " = "):
            lines[index] = f"{key} = {value}"
            seen.add(key)
assert seen == values.keys(), (seen, values.keys())
path.write_text("\n".join(lines) + "\n")
PY
}

wait_width() {
  "$here/wait.sh" "s['watch_drawer']['open'] and s['watch_drawer']['width'] == $1 and s['watch_drawer']['preferred_width'] == $1 and s['watch_drawer']['chart_width'] >= 500" 12 >/dev/null
}

wait_narrow() {
  "$here/wait.sh" "s['watch_drawer']['open'] and 0 < s['watch_drawer']['width'] < $1 and s['watch_drawer']['preferred_width'] == $1 and s['watch_drawer']['chart_width'] >= 500" 12 >/dev/null
}

resize_window() {
  python3 - "$1" <<'PY'
import sys
from Xlib import X, display
conn = display.Display()
for window in conn.screen().root.query_tree().children:
    if window.get_wm_name() == "AlpaCanvas" and window.get_attributes().map_state == X.IsViewable and window.get_geometry().width >= 500:
        window.configure(width=int(sys.argv[1]), height=760)
        conn.sync()
        break
else:
    raise SystemExit("AlpaCanvas window not found")
PY
}

drag_drawer() {
  local x y delta="$1"
  "$here/status.sh" "$UI_RUN_DIR/layout-status.json" >/dev/null
  read -r x y < <(python3 - "$UI_RUN_DIR/layout-status.json" <<'PY'
import json
from pathlib import Path
import sys
point = json.loads(Path(sys.argv[1]).read_text())["watch_drawer"]["divider"]
print(*(round(coordinate) for coordinate in point))
PY
)
  "$here/drag.sh" "$x" "$y" "$((x + delta))" "$y" >/dev/null
}

"$here/start.sh" --reset >/dev/null
"$here/action.sh" dev-set-ui-scale 100 >/dev/null
close_app
seed_layout 400 1200 true false
start_app
wait_width 400
"$here/action.sh" dev-open-overview AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview"' 15 >/dev/null
wait_width 400
"$here/action.sh" dev-activate-tab SPY >/dev/null
"$here/wait.sh" 's["active_index"] == 0' 15 >/dev/null
wait_width 400

drag_drawer -100
"$here/wait.sh" 's["watch_drawer"]["width"] >= 480 and s["watch_drawer"]["width"] == s["watch_drawer"]["preferred_width"]' 6 >/dev/null
# Close immediately after the second drag, before the debounced writer runs.
drag_drawer 40
"$here/status.sh" "$UI_RUN_DIR/layout-status.json" >/dev/null
saved="$(python3 - "$UI_RUN_DIR/layout-status.json" <<'PYWIDTH'
import json
from pathlib import Path
import sys
watch = json.loads(Path(sys.argv[1]).read_text())["watch_drawer"]
assert 440 <= watch["width"] <= 475, watch
assert watch["width"] == watch["preferred_width"], watch
print(watch["width"])
PYWIDTH
)"
close_app
assert_saved_width "$saved"
start_app
wait_width "$saved"

resize_window 920
wait_narrow "$saved"
sleep 1
assert_saved_width "$saved"
resize_window 1200
wait_width "$saved"
resize_window 920
wait_narrow "$saved"
close_app
assert_saved_width "$saved"
start_app
wait_narrow "$saved"
resize_window 1200
wait_width "$saved"
close_app

# Cover the launch path for a saved maximized window. The bare Xvfb harness
# has no window manager, so also exercise its late allocation explicitly.
seed_layout "$saved" 920 true true
start_app
wait_narrow "$saved"
resize_window 1200
wait_width "$saved"
close_app
assert_saved_width "$saved"

seed_layout "$saved" 1200 false false
start_app
"$here/wait.sh" 'not s["watch_drawer"]["open"]' 6 >/dev/null
"$here/key.sh" w ctrl shift
wait_width "$saved"
close_app
assert_saved_width "$saved"

echo "watchlist width persists across drag, restart, window size changes, and reopening"
