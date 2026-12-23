#!/usr/bin/env bash
# Verify watchlist width survives startup, tab switches, and drag/close/restart.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source "$here/env.sh"
export UI_NEWS_SOURCES=local
unset FINNHUB_API_KEY FINNHUB_BASE_URL

cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
}
trap cleanup EXIT

stop_app() {
  local pid="" state=""
  if [[ -f "$UI_RUN_DIR/app.pid" ]]; then
    pid="$(cat "$UI_RUN_DIR/app.pid")"
  fi
  "$here/stop.sh" >/dev/null 2>&1 || true
  if [[ -n "$pid" ]]; then
    for _ in $(seq 1 50); do
      if ! kill -0 "$pid" 2>/dev/null; then
        break
      fi
      state="$(ps -o stat= -p "$pid" 2>/dev/null | tr -d ' ')"
      if [[ "$state" == Z* ]]; then
        break
      fi
      sleep 0.1
    done
  fi
}

start_app() {
  "$here/start.sh" >/dev/null
  sleep 1.2
}

layout_width() {
  python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import sys
import tomllib
with open(sys.argv[1], "rb") as stream:
    print(tomllib.load(stream)["layout"]["watch_width"])
PY
}

assert_width() {
  local expected="$1" actual
  actual="$(layout_width)"
  if [[ "$actual" != "$expected" ]]; then
    echo "watch width: expected $expected, got $actual" >&2
    exit 1
  fi
}

seed_width() {
  python3 - "$UI_CONFIG/alpa/ui.toml" "$1" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
width = sys.argv[2]
values = {
    "window_width": "1200",
    "window_height": "760",
    "watch_open": "true",
    "watch_width": width,
}
lines = path.read_text().splitlines()
seen = set()
for index, line in enumerate(lines):
    for key, value in values.items():
        if line.startswith(key + " = "):
            lines[index] = key + " = " + value
            seen.add(key)
assert seen == set(values), (seen, set(values))
path.write_text(chr(10).join(lines) + chr(10))
PY
}

"$here/start.sh" --reset >/dev/null
sleep 1
"$here/action.sh" dev-set-ui-scale 100 >/dev/null
sleep 1
stop_app
seed_width 400
start_app
assert_width 400

"$here/action.sh" dev-open-overview AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview"' 15 >/dev/null
sleep 1
assert_width 400
"$here/action.sh" dev-activate-tab SPY >/dev/null
"$here/wait.sh" 's["active_index"] == 0' 15 >/dev/null
sleep 1
assert_width 400

# The classic 1200px shell has a 55px right rail/handle allowance.
divider=$((1145 - 400))
"$here/drag.sh" "$divider" 400 "$((divider - 100))" 400 >/dev/null
"$here/click.sh" 1160 35 >/dev/null
sleep 1
stop_app
saved="$(layout_width)"
python3 - "$saved" <<'PY'
import sys
width = int(sys.argv[1])
assert width > 440, width
PY
start_app
assert_width "$saved"

"$here/action.sh" dev-activate-tab AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview"' 15 >/dev/null
sleep 1
assert_width "$saved"
"$here/action.sh" dev-activate-tab SPY >/dev/null
"$here/wait.sh" 's["active_index"] == 0' 15 >/dev/null
sleep 1
assert_width "$saved"

echo "watchlist width startup, tab-switch, drag/close, and restart checks passed"
