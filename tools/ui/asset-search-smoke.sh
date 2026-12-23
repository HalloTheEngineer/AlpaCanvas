#!/usr/bin/env bash
# Verify the global asset-search modal with real GTK and offline market data.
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
  for _ in $(seq 1 80); do
    if ! pgrep -f "^$UI_BIN gui$" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  echo "GUI did not exit before restart" >&2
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
  "$here/action.sh" dev-status "$1"
}
assert_trigger() {
  python3 - "$1" "$2" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
scale = int(sys.argv[2])
trigger = state["asset_search"]["trigger"]
assert state["ui_scale"] == scale, (state["ui_scale"], scale)
expected = 160 * scale / 100
width = trigger["width"]
tolerance = max(2.0, expected * 0.04)
assert abs(width - expected) <= tolerance, (scale, trigger, expected)
assert trigger["height"] > 0, trigger
if scale == 100:
    assert 150 <= width <= 170, trigger
PY
}

click_center() {
  local snapshot="$1"
  local widget="$2"
  local button="${3:-1}"
  local x y
  read -r x y < <(python3 - "$snapshot" "$widget" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["asset_search"]
key = sys.argv[2]
rect = state["chip_rects"][key[5:]] if key.startswith("chip:") else state[key]
assert rect, (key, state)
print(int(rect["x"] + rect["width"] / 2), int(rect["y"] + rect["height"] / 2))
PY
  )
  "$here/click.sh" "$x" "$y" "$button"
}

reset_app
status "$UI_RUN_DIR/search-closed.json"
click_center "$UI_RUN_DIR/search-closed.json" trigger
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["focus"] == "asset-search-input"' 5 >/dev/null
status "$UI_RUN_DIR/search-empty.json"
python3 - "$UI_RUN_DIR/search-empty.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["asset_search"]
assert state["query"] == "" and state["hits"] == 0, state
assert state["categories"] == ["all", "stocks", "crypto"], state
assert not state["background_sensitive"] and state["scrim_visible"], state
assert not state["compact"], state
panel, overlay = state["panel"], state["overlay"]
assert abs(2 * panel["x"] + panel["width"] - overlay["width"]) <= 2, state
assert abs(2 * panel["y"] + panel["height"] - overlay["height"]) <= 2, state
PY
"$here/key.sh" Escape
"$here/wait.sh" 'not s["asset_search"]["visible"] and s["asset_search"]["background_sensitive"] and s["asset_search"]["focus"] == "asset-search-trigger"' 5 >/dev/null

# Both default shortcuts use the same configurable Search action.
"$here/key.sh" f ctrl
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["focus"] == "asset-search-input"' 5 >/dev/null
"$here/key.sh" Escape
"$here/wait.sh" 'not s["asset_search"]["visible"] and s["asset_search"]["focus"] == "asset-search-trigger"' 5 >/dev/null
"$here/key.sh" slash
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["query"] == ""' 5 >/dev/null
"$here/key.sh" Escape
"$here/wait.sh" 'not s["asset_search"]["visible"]' 5 >/dev/null

# Clear empties only the query; category filtering happens before rendering.
"$here/action.sh" dev-search MSFT >/dev/null
"$here/wait.sh" 's["asset_search"]["symbols"] == ["MSFT"]' 10 >/dev/null
"$here/action.sh" dev-clear-search >/dev/null
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["query"] == "" and s["asset_search"]["hits"] == 0 and s["asset_search"]["focus"] == "asset-search-input"' 5 >/dev/null
"$here/action.sh" dev-search BTC >/dev/null
"$here/wait.sh" 's["asset_search"]["hits"] >= 1' 10 >/dev/null
status "$UI_RUN_DIR/search-category.json"
click_center "$UI_RUN_DIR/search-category.json" chip:stocks
"$here/wait.sh" 's["asset_search"]["category"] == "stocks" and s["asset_search"]["hits"] == 0' 5 >/dev/null
click_center "$UI_RUN_DIR/search-category.json" chip:crypto
"$here/wait.sh" 's["asset_search"]["category"] == "crypto" and s["asset_search"]["symbols"] == ["BTC/USD"]' 5 >/dev/null
"$here/action.sh" dev-clear-search >/dev/null
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["query"] == "" and s["asset_search"]["category"] == "crypto"' 5 >/dev/null
"$here/action.sh" dev-search-category all >/dev/null

# Up/Down wrap and keep the selected row inside the scrolled viewport.
"$here/action.sh" dev-search a >/dev/null
"$here/wait.sh" 's["asset_search"]["hits"] > 8 and s["asset_search"]["selected_index"] == 0' 10 >/dev/null
status "$UI_RUN_DIR/search-dark.json"
assert_trigger "$UI_RUN_DIR/search-dark.json" 100
"$here/shot.sh" "$UI_RUN_DIR/asset-search-dark.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Up
"$here/wait.sh" 's["asset_search"]["selected_index"] == s["asset_search"]["hits"] - 1' 5 >/dev/null
status "$UI_RUN_DIR/search-wrap.json"
python3 - "$UI_RUN_DIR/search-wrap.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["asset_search"]
row, scroll = state["selected_row"], state["scroll"]
assert state["scroll_value"] > 0, state
assert row["y"] >= scroll["y"] - 1, state
assert row["y"] + row["height"] <= scroll["y"] + scroll["height"] + 1, state
PY
"$here/key.sh" Down
"$here/wait.sh" 's["asset_search"]["selected_index"] == 0 and s["asset_search"]["scroll_value"] == 0' 5 >/dev/null

# Enter reuses the Chart; middle-click opens exactly one new Chart tab.
"$here/action.sh" dev-search MSFT >/dev/null
"$here/wait.sh" 's["asset_search"]["symbols"] == ["MSFT"]' 10 >/dev/null
"$here/key.sh" Return
"$here/wait.sh" 'not s["asset_search"]["visible"] and s["chart"]["symbol"] == "MSFT" and len(s["tabs"]) == 1' 10 >/dev/null
"$here/action.sh" dev-search AAPL >/dev/null
"$here/wait.sh" 's["asset_search"]["symbols"] == ["AAPL"]' 10 >/dev/null
status "$UI_RUN_DIR/search-middle.json"
click_center "$UI_RUN_DIR/search-middle.json" first_row 2
"$here/wait.sh" 'not s["asset_search"]["visible"] and len(s["tabs"]) == 2 and s["chart"]["symbol"] == "AAPL"' 10 >/dev/null
status "$UI_RUN_DIR/search-middle-after.json"
python3 - "$UI_RUN_DIR/search-middle-after.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert state["tabs"][0].startswith("MSFT"), state["tabs"]
assert state["tabs"][1].startswith("AAPL"), state["tabs"]
assert state["active_index"] == 1, state["active_index"]
PY

# The scrim dismisses without activating the query or changing the Chart.
"$here/action.sh" dev-search MSFT >/dev/null
"$here/wait.sh" 's["asset_search"]["visible"] and s["asset_search"]["hits"] == 1' 10 >/dev/null
"$here/click.sh" 20 400
"$here/wait.sh" 'not s["asset_search"]["visible"] and s["asset_search"]["background_sensitive"] and s["chart"]["symbol"] == "AAPL" and len(s["tabs"]) == 2' 5 >/dev/null

# Light uses the same layout and tokens, not a separate native popup.
"$here/action.sh" dev-set-theme light >/dev/null
"$here/action.sh" dev-search a >/dev/null
"$here/wait.sh" 's["asset_search"]["hits"] > 8' 10 >/dev/null
sleep 0.3
status "$UI_RUN_DIR/search-light.json"
"$here/shot.sh" "$UI_RUN_DIR/asset-search-light.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Escape
"$here/wait.sh" 'not s["asset_search"]["visible"]' 5 >/dev/null
"$here/action.sh" dev-set-theme dark >/dev/null

# Restart at a real narrow size; shot.sh alone only crops the root window.
stop_and_wait
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import re
import sys
path = Path(sys.argv[1])
text = path.read_text()
text, widths = re.subn(r"(?m)^window_width = [0-9]+$", "window_width = 900", text, count=1)
text, heights = re.subn(r"(?m)^window_height = [0-9]+$", "window_height = 600", text, count=1)
assert widths == heights == 1, (widths, heights)
path.write_text(text)
PY
"$here/start.sh" >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null
"$here/action.sh" dev-set-market-data alpaca >/dev/null
"$here/action.sh" dev-search a >/dev/null
"$here/wait.sh" 's["asset_search"]["hits"] > 8' 10 >/dev/null
status "$UI_RUN_DIR/search-narrow.json"
assert_trigger "$UI_RUN_DIR/search-narrow.json" 100
"$here/shot.sh" "$UI_RUN_DIR/asset-search-narrow.png" 900x600+0+0 >/dev/null
python3 - "$UI_RUN_DIR/search-narrow.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["asset_search"]
assert state["compact"], state
panel, overlay = state["panel"], state["overlay"]
assert overlay["width"] <= 900 and overlay["height"] <= 600, state
assert panel["x"] >= 0 and panel["y"] >= 0, state
assert panel["x"] + panel["width"] <= overlay["width"] + 1, state
assert panel["y"] + panel["height"] <= overlay["height"] + 1, state
PY
"$here/key.sh" Escape

# The flattened TradingView look keeps the same modal and offline behavior.
stop_and_wait
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import re
import sys
path = Path(sys.argv[1])
text = path.read_text()
text, looks = re.subn(r'(?m)^look = "classic"$', 'look = "tradingview"', text, count=1)
text, widths = re.subn(r"(?m)^window_width = [0-9]+$", "window_width = 1200", text, count=1)
text, heights = re.subn(r"(?m)^window_height = [0-9]+$", "window_height = 760", text, count=1)
assert looks == widths == heights == 1, (looks, widths, heights)
path.write_text(text)
PY
"$here/start.sh" >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null
"$here/action.sh" dev-set-market-data alpaca >/dev/null
"$here/action.sh" dev-search a >/dev/null
"$here/wait.sh" 's["asset_search"]["hits"] > 8' 10 >/dev/null
status "$UI_RUN_DIR/search-tradingview.json"
assert_trigger "$UI_RUN_DIR/search-tradingview.json" 100
"$here/shot.sh" "$UI_RUN_DIR/asset-search-tradingview.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Escape
"$here/wait.sh" 'not s["asset_search"]["visible"]' 5 >/dev/null
for scale in 125 150 175 200 100; do
  "$here/action.sh" dev-set-ui-scale "$scale" >/dev/null
  "$here/wait.sh" "s['ui_scale'] == $scale" 5 >/dev/null
  sleep 0.15
  status "$UI_RUN_DIR/search-trigger-$scale.json"
  assert_trigger "$UI_RUN_DIR/search-trigger-$scale.json" "$scale"
done
python3 - "$UI_RUN_DIR" <<'PY'
from pathlib import Path
from PIL import Image, ImageStat
import sys
root = Path(sys.argv[1])
expected = {
    "asset-search-dark.png": (1200, 760),
    "asset-search-light.png": (1200, 760),
    "asset-search-narrow.png": (900, 600),
    "asset-search-tradingview.png": (1200, 760),
}
for name, size in expected.items():
    path = root / name
    assert path.stat().st_size > 10_000, path
    with Image.open(path) as image:
        assert image.size == size, (path, image.size)
        image.verify()
with Image.open(root / "asset-search-dark.png") as image:
    dark = sum(ImageStat.Stat(image.convert("RGB")).mean) / 3
with Image.open(root / "asset-search-light.png") as image:
    light = sum(ImageStat.Stat(image.convert("RGB")).mean) / 3
assert light > dark + 20, (dark, light)
print(f"asset-search modal passed; Dark/Light mean brightness {dark:.1f}/{light:.1f}")
PY
