#!/usr/bin/env bash
# Verify tab-strip placement and real middle-click navigation with offline data.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export FINNHUB_API_KEY=""
export UI_NEWS_SOURCES=local
export HTTPS_PROXY=http://127.0.0.1:9
export https_proxy=http://127.0.0.1:9
export NO_PROXY=127.0.0.1,localhost
export no_proxy=127.0.0.1,localhost
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

stop_and_wait() {
  # Avoid stopping during the delayed, non-atomic configuration write.
  sleep 1.2
  "$here/stop.sh" >/dev/null 2>&1 || true
  for _ in $(seq 1 50); do
    if ! pgrep -f "^$UI_BIN gui$" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  echo "GUI did not exit before reset" >&2
  return 1
}

reset_app() {
  stop_and_wait
  "$here/start.sh" --reset >/dev/null
  "$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null
  "$here/action.sh" dev-set-market-data alpaca >/dev/null
  "$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 15 >/dev/null
}

status() {
  "$here/status.sh" "$1" >/dev/null
}

# The plus button lives beside the last tab, opens a launcher, and middle-click
# closes exactly the intended tab without activating another one.
reset_app
status "$UI_RUN_DIR/middle-plus-one.json"
python3 - "$UI_RUN_DIR/middle-plus-one.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["tab_strip"]
assert state["plus_mapped"], state
assert state["plus_x"] >= state["last_tab_right"], state
assert 0 <= state["plus_x"] - state["last_tab_right"] <= 4, state
assert state["plus_x"] < 300, state
PY
"$here/click.sh" 140 146
"$here/wait.sh" 'len(s["tabs"]) == 2 and s["active_title"] == "New tab"' 5 >/dev/null
"$here/click.sh" 175 146 2
"$here/wait.sh" 'len(s["tabs"]) == 1 and s["active_index"] == 0' 5 >/dev/null
"$here/action.sh" dev-open-screener >/dev/null
"$here/wait.sh" 'len(s["tabs"]) == 2' 5 >/dev/null
sleep 0.3
status "$UI_RUN_DIR/middle-plus-two.json"
"$here/shot.sh" "$UI_RUN_DIR/middle-plus-two.png" 1200x760+0+0 >/dev/null
python3 - "$UI_RUN_DIR/middle-plus-two.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["tab_strip"]
assert state["plus_mapped"], state
assert state["plus_x"] >= state["last_tab_right"], state
assert 0 <= state["plus_x"] - state["last_tab_right"] <= 4, state
assert state["plus_x"] < 600, state
assert len(snapshot["tabs"]) == 2, snapshot["tabs"]
PY
"$here/click.sh" 60 146 2
"$here/wait.sh" 'len(s["tabs"]) == 1 and s["tabs"][0] == "Screener"' 5 >/dev/null
"$here/click.sh" 60 146 2
"$here/wait.sh" 'len(s["tabs"]) == 1 and s["active_title"] == "New tab"' 5 >/dev/null
status "$UI_RUN_DIR/middle-last-tab.json"
python3 - "$UI_RUN_DIR/middle-last-tab.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert state["tabs"] == ["New tab"], state["tabs"]
assert len(state["tab_ids"]) == 1 and state["active_index"] == 0, state
PY
echo "plus placement, exact middle-click closing, and last-tab launcher replacement passed"

# Watchlist and top-bar search middle-clicks create one new Chart tab, preserve
# the source tab, and leave normal primary activation untouched.
reset_app
"$here/key.sh" w ctrl shift
sleep 0.4
"$here/click.sh" 950 290 2
"$here/wait.sh" 'len(s["tabs"]) == 2 and s["chart"]["symbol"] == "QQQ"' 10 >/dev/null
status "$UI_RUN_DIR/middle-watchlist.json"
python3 - "$UI_RUN_DIR/middle-watchlist.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert state["tabs"][0].startswith("SPY"), state["tabs"]
assert state["tabs"][1].startswith("QQQ"), state["tabs"]
assert state["active_index"] == 1, state["active_index"]
assert state["watch_sort"]["lists"]["0"]["selected"] == "QQQ", state["watch_sort"]
PY
"$here/action.sh" dev-search MSFT >/dev/null
"$here/wait.sh" 's["asset_search"]["symbols"] == ["MSFT"]' 10 >/dev/null
status "$UI_RUN_DIR/middle-search-open.json"
read -r search_x search_y < <(python3 - "$UI_RUN_DIR/middle-search-open.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["asset_search"]
row = state["first_row"]
assert row, state
print(int(row["x"] + row["width"] / 2), int(row["y"] + row["height"] / 2))
PY
)
"$here/click.sh" "$search_x" "$search_y" 2
"$here/wait.sh" 'not s["asset_search"]["visible"] and len(s["tabs"]) == 3 and s["chart"]["symbol"] == "MSFT"' 10 >/dev/null
status "$UI_RUN_DIR/middle-search.json"
python3 - "$UI_RUN_DIR/middle-search.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert len(state["tabs"]) == 3, state["tabs"]
assert state["tabs"][0].startswith("SPY") and state["tabs"][1].startswith("QQQ"), state["tabs"]
assert state["tabs"][2].startswith("MSFT") and state["active_index"] == 2, state
PY
echo "watchlist and search middle-click new Chart tabs passed"

# Screener, Portfolio heatmap, and Account rows keep their source tabs open.
reset_app
"$here/action.sh" dev-open-screener >/dev/null
"$here/wait.sh" 's["screener"]["generation"] >= 1' 10 >/dev/null
"$here/scroll.sh" 140 270 down 1
"$here/wait.sh" 's["screener"]["provider"] == "local" and not s["screener"]["loading"]' 30 >/dev/null
sleep 0.3
"$here/click.sh" 100 570 2
"$here/wait.sh" 'len(s["tabs"]) == 3 and s["chart"]["symbol"] == "SPY"' 10 >/dev/null
status "$UI_RUN_DIR/middle-screener.json"
python3 - "$UI_RUN_DIR/middle-screener.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert "Screener" in state["tabs"], state["tabs"]
assert state["tabs"][-1].startswith("SPY") and state["active_index"] == 2, state
PY
"$here/action.sh" dev-open-heatmap >/dev/null
"$here/wait.sh" 'len(s["tabs"]) == 4' 5 >/dev/null
"$here/action.sh" dev-heatmap-source portfolio >/dev/null
sleep 0.6
"$here/click.sh" 510 480 2
"$here/wait.sh" 'len(s["tabs"]) == 5 and s["chart"]["symbol"] == "MSFT"' 10 >/dev/null
status "$UI_RUN_DIR/middle-heatmap.json"
python3 - "$UI_RUN_DIR/middle-heatmap.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert any("Portfolio" in title or "Heatmap" in title for title in state["tabs"]), state["tabs"]
assert state["tabs"][-1].startswith("MSFT") and state["active_index"] == 4, state
PY
"$here/action.sh" dev-open-tab account >/dev/null
"$here/wait.sh" 'len(s["tabs"]) == 6 and s["active_title"] == "Account"' 5 >/dev/null
sleep 0.4
"$here/click.sh" 25 195
sleep 0.4
"$here/click.sh" 100 265 2
"$here/wait.sh" 'len(s["tabs"]) == 7 and s["chart"]["symbol"] == "MSFT"' 10 >/dev/null
status "$UI_RUN_DIR/middle-positions.json"
python3 - "$UI_RUN_DIR/middle-positions.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert "Account" in state["tabs"], state["tabs"]
assert state["tabs"][-1].startswith("MSFT") and state["active_index"] == 6, state
PY
"$here/action.sh" dev-open-tab account >/dev/null
"$here/wait.sh" 'len(s["tabs"]) == 7 and s["active_title"] == "Account"' 5 >/dev/null
sleep 0.4
"$here/click.sh" 25 245
sleep 0.4
"$here/click.sh" 100 265 2
"$here/wait.sh" 'len(s["tabs"]) == 8 and s["chart"]["symbol"] == "AAPL"' 10 >/dev/null
status "$UI_RUN_DIR/middle-orders.json"
python3 - "$UI_RUN_DIR/middle-orders.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert "Account" in state["tabs"], state["tabs"]
account_index = state["tabs"].index("Account")
assert state["tabs"][account_index + 1].startswith("AAPL"), state["tabs"]
assert state["active_index"] == account_index + 1, state
assert any(title.startswith("MSFT") for title in state["tabs"]), state["tabs"]
PY
echo "screener, heatmap, Positions, and Orders middle-click new Chart tabs passed"

# An empty launcher is adopted rather than left behind as a blank tab.
reset_app
"$here/action.sh" dev-new-tab >/dev/null
"$here/wait.sh" 'len(s["tabs"]) == 2 and s["active_title"] == "New tab"' 5 >/dev/null
sleep 0.3
"$here/click.sh" 125 685 2
"$here/wait.sh" 'len(s["tabs"]) == 2 and s["chart"]["symbol"] == "SPY" and s["active_title"] != "New tab"' 10 >/dev/null
status "$UI_RUN_DIR/middle-launcher.json"
python3 - "$UI_RUN_DIR/middle-launcher.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert len(state["tabs"]) == 2, state["tabs"]
assert state["tabs"][-1].startswith("SPY") and state["active_index"] == 1, state
assert all(title != "New tab" for title in state["tabs"]), state["tabs"]
PY
echo "launcher recent-symbol middle-click adoption passed"

# Overflow keeps + beside the last tab. At the 24-tab limit a symbol
# middle-click is a no-op rather than rebinding the current Chart through the
# subsequent row-selection sync. The same strip geometry survives restart.
reset_app
expected=2
for symbol in AAPL MSFT NVDA AMD META GOOGL TSLA QQQ SPY AAPL MSFT NVDA AMD META GOOGL TSLA QQQ SPY AAPL MSFT NVDA AMD META; do
  "$here/action.sh" dev-open-tab "chart:$symbol" >/dev/null
  "$here/wait.sh" "len(s[\"tabs\"]) == $expected" 10 >/dev/null
  expected=$((expected + 1))
done
status "$UI_RUN_DIR/middle-overflow-before.json"
python3 - "$UI_RUN_DIR/middle-overflow-before.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert len(state["tabs"]) == 24, state["tabs"]
strip = state["tab_strip"]
assert strip["plus_mapped"], strip
assert 0 <= strip["plus_x"] - strip["last_tab_right"] <= 4, strip
assert strip["plus_x"] > 1200 and strip["row_width"] > 1200, strip
PY
"$here/action.sh" dev-search MSFT >/dev/null
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["symbols"] == ["MSFT"]' 10 >/dev/null
status "$UI_RUN_DIR/middle-overflow-search.json"
read -r search_x search_y < <(python3 - "$UI_RUN_DIR/middle-overflow-search.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["asset_search"]
row = state["first_row"]
assert row and state["symbols"] == ["MSFT"], state
print(int(row["x"] + row["width"] / 2), int(row["y"] + row["height"] / 2))
PY
)
"$here/click.sh" "$search_x" "$search_y" 2
"$here/wait.sh" 'not s["asset_search"]["visible"]' 5 >/dev/null
sleep 0.6
status "$UI_RUN_DIR/middle-overflow-limit.json"
python3 - "$UI_RUN_DIR/middle-overflow-before.json" "$UI_RUN_DIR/middle-overflow-limit.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))
after = json.load(open(sys.argv[2]))
assert not after["asset_search"]["visible"], after["asset_search"]
assert after["asset_search"]["background_sensitive"], after["asset_search"]
for key in ("tabs", "tab_ids", "active_id", "active_index", "active_title"):
    assert after[key] == before[key], (key, before[key], after[key])
assert after["chart"]["symbol"] == before["chart"]["symbol"], (before["chart"], after["chart"])
assert len(after["tabs"]) == 24, after["tabs"]
PY
stop_and_wait
"$here/start.sh" >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and len(s["tabs"]) == 24' 20 >/dev/null
sleep 0.4
status "$UI_RUN_DIR/middle-overflow-restarted.json"
python3 - "$UI_RUN_DIR/middle-overflow-before.json" "$UI_RUN_DIR/middle-overflow-restarted.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))
after = json.load(open(sys.argv[2]))
assert after["tabs"] == before["tabs"], (before["tabs"], after["tabs"])
assert after["tab_ids"] == before["tab_ids"], (before["tab_ids"], after["tab_ids"])
assert after["active_id"] == before["active_id"], (before["active_id"], after["active_id"])
assert after["tab_strip"] == before["tab_strip"], (before["tab_strip"], after["tab_strip"])
PY
echo "overflow, tab-limit, and restart middle-click checks passed"

echo "Tab and symbol middle-click UI smoke test passed."
