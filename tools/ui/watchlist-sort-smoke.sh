#!/usr/bin/env bash
# Offline end-to-end watchlist sorting checks using the real GTK rows/controls.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
# Keep mock stream ticks from overwriting deterministic quote-hook values.
export ALPACA_STREAM_URL=ws://127.0.0.1:9
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

check_order() {
  local field="$1" direction="$2" file="$3" list_id="${4:-0}"
  python3 - "$field" "$direction" "$file" "$list_id" <<'PY'
import json
import math
import sys

field, direction, path, list_id = sys.argv[1:]
state = json.load(open(path))["watch_sort"]
assert state["field"] == field, state
assert state["descending"] == (direction == "desc"), state
rows = state["lists"][list_id]["rows"]
values = state["values"]
present = [
    symbol for symbol in rows
    if values.get(symbol) is not None and math.isfinite(values[symbol])
]
missing = [symbol for symbol in rows if symbol not in present]
assert rows == present + missing, (field, direction, list_id, rows, values)
ordered = [values[symbol] for symbol in present]
for left, right in zip(ordered, ordered[1:]):
    assert left >= right if direction == "desc" else left <= right, (
        field, direction, list_id, ordered
    )
# Equal values and missing values use an ascending symbol tie-break in both
# directions. Missing values never move ahead of a real value.
for group in (present, missing):
    for index, left in enumerate(group):
        for right in group[index + 1:]:
            if left in missing or values[left] == values[right]:
                assert left < right, (field, direction, list_id, left, right)
if list_id == "0":
    assert state["lists"][list_id]["selected"] == "SPY", state["lists"][list_id]
print(field, direction, "list", list_id, "passed:", len(present), "values,", len(missing), "missing")
PY
}

"$here/start.sh" --reset

"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and s["watch_sort"]["field"] == "manual"' 20
"$here/status.sh" "$UI_RUN_DIR/sort-initial.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-initial.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
expected = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"]
assert state["lists"]["0"]["manual"] == expected
assert state["lists"]["0"]["rows"] == expected
assert state["lists"]["0"]["selected"] == "SPY"
assert state["metric_count"] == 0
print("manual default passed")
PY

# The custom overview symbol picker cycles unique watchlist symbols without a
# click, wraps in both directions, and leaves an already-open menu unchanged.
"$here/action.sh" dev-open-overview SPY
"$here/wait.sh" 's["active_title"] == "SPY overview"' 10 >/dev/null
"$here/scroll.sh" 125 224 up 1
"$here/wait.sh" 's["active_title"] == "META overview"' 10 >/dev/null
"$here/scroll.sh" 125 224 down 1
"$here/wait.sh" 's["active_title"] == "SPY overview"' 10 >/dev/null
"$here/scroll.sh" 125 224 down 1
"$here/wait.sh" 's["active_title"] == "QQQ overview"' 10 >/dev/null
"$here/click.sh" 125 224
sleep 0.3
"$here/scroll.sh" 125 224 down 1
sleep 0.3
"$here/wait.sh" 's["active_title"] == "QQQ overview"' 2 >/dev/null
"$here/key.sh" Escape
"$here/action.sh" dev-close-overview
"$here/wait.sh" 's["active_index"] == 0' 5 >/dev/null
echo "closed overview picker cycling, wrapping, and open-menu guard passed"

# Classic starts with the pane closed. Open it and exercise the real gear,
# field dropdown, and direction toggle.
"$here/key.sh" w ctrl shift
sleep 0.4
"$here/click.sh" 1124 197
"$here/wait.sh" 's["watch_sort"]["popover_open"]' 5
"$here/click.sh" 1070 330
"$here/wait.sh" 's["watch_sort"]["field"] == "manual" and s["watch_sort"]["descending"] and s["watch_sort"]["popover_open"]' 5
"$here/scroll.sh" 970 286 down 1
"$here/wait.sh" 's["watch_sort"]["field"] == "symbol" and s["watch_sort"]["descending"] and s["watch_sort"]["popover_open"]' 5
"$here/shot.sh" "$UI_RUN_DIR/watchlist-sort-scroll.png" 1200x760+0+0
"$here/scroll.sh" 970 286 up 1
"$here/wait.sh" 's["watch_sort"]["field"] == "manual" and s["watch_sort"]["popover_open"]' 5
"$here/click.sh" 970 286
"$here/click.sh" 880 373
"$here/wait.sh" 's["watch_sort"]["field"] == "symbol" and s["watch_sort"]["descending"]' 5
"$here/click.sh" 1070 330
"$here/wait.sh" 's["watch_sort"]["field"] == "symbol" and not s["watch_sort"]["descending"]' 5
"$here/click.sh" 1070 330
"$here/wait.sh" 's["watch_sort"]["field"] == "symbol" and s["watch_sort"]["descending"]' 5
"$here/click.sh" 1070 330
"$here/wait.sh" 's["watch_sort"]["field"] == "symbol" and not s["watch_sort"]["descending"]' 5
"$here/status.sh" "$UI_RUN_DIR/sort-real-controls.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-real-controls.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["lists"]["0"]["rows"] == sorted(state["lists"]["0"]["manual"])
assert state["popover_open"] is True
print("real gear, field dropdown, direction toggle, and Manual sensitivity passed")
PY
"$here/shot.sh" "$UI_RUN_DIR/watchlist-sort-classic.png" 1200x760+0+0
"$here/key.sh" Escape
"$here/wait.sh" 'not s["watch_sort"]["popover_open"]' 5
"$here/click.sh" 1124 197
"$here/wait.sh" 's["watch_sort"]["popover_open"]' 5
"$here/click.sh" 400 400
"$here/wait.sh" 'not s["watch_sort"]["popover_open"]' 5
echo "Escape and outside-click dismissal passed"

# Ending a real drag outside every row restores Manual without changing the
# saved order. A same-symbol move through the drop handler does the same.
"$here/drag.sh" 950 260 400 420
"$here/wait.sh" 's["watch_sort"]["field"] == "manual"' 5
"$here/status.sh" "$UI_RUN_DIR/sort-canceled-drag.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-canceled-drag.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["lists"]["0"]["rows"] == state["lists"]["0"]["manual"]
assert state["lists"]["0"]["manual"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"]
PY
"$here/action.sh" dev-set-watch-sort symbol:asc
"$here/action.sh" dev-move-watch-row '0|AAPL|AAPL'
"$here/wait.sh" 's["watch_sort"]["field"] == "manual"' 5

# Activating sorted rows still changes the chart and preserves row selection.
"$here/action.sh" dev-set-watch-sort symbol:asc
"$here/wait.sh" 's["watch_sort"]["lists"]["0"]["rows"][0] == "AAPL"' 5
"$here/click.sh" 950 260
"$here/wait.sh" 's["chart"]["symbol"] == "AAPL" and s["watch_sort"]["lists"]["0"]["selected"] == "AAPL"' 10
"$here/click.sh" 950 440
"$here/wait.sh" 's["chart"]["symbol"] == "SPY" and s["watch_sort"]["lists"]["0"]["selected"] == "SPY"' 10
echo "canceled/same-row drag and sorted-row activation passed"

"$here/action.sh" dev-set-watch-sort symbol:desc
"$here/status.sh" "$UI_RUN_DIR/sort-symbol-desc.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-symbol-desc.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["lists"]["0"]["rows"] == sorted(state["lists"]["0"]["manual"], reverse=True)
PY
"$here/action.sh" dev-set-watch-sort manual:desc
"$here/status.sh" "$UI_RUN_DIR/sort-manual-restored.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-manual-restored.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["lists"]["0"]["rows"] == state["lists"]["0"]["manual"]
print("manual restoration passed")
PY

# Dragging a sorted row switches the global mode to Manual and changes only
# the persisted manual order, not the other list's future sort preference.
"$here/action.sh" dev-set-watch-sort symbol:desc
"$here/action.sh" dev-move-watch-row '0|TSLA|AAPL'
"$here/status.sh" "$UI_RUN_DIR/sort-drag-manual.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-drag-manual.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
expected = ["SPY", "QQQ", "TSLA", "AAPL", "MSFT", "NVDA", "AMD", "META"]
assert state["field"] == "manual"
assert state["lists"]["0"]["manual"] == expected
assert state["lists"]["0"]["rows"] == expected
assert state["lists"]["0"]["selected"] == "SPY"
print("drag-to-Manual passed")
PY

# Quote flushing re-sorts existing rows and preserves selection.
"$here/action.sh" dev-set-watch-sort last_price:desc
"$here/action.sh" dev-set-watch-quote 'AAPL|1'
"$here/wait.sh" 's["watch_sort"]["values"]["AAPL"] == 1 and s["watch_sort"]["lists"]["0"]["rows"][-1] == "AAPL"' 5
"$here/action.sh" dev-set-watch-quote 'AAPL|99999'
"$here/wait.sh" 's["watch_sort"]["values"]["AAPL"] == 99999 and s["watch_sort"]["lists"]["0"]["rows"][0] == "AAPL"' 5
"$here/status.sh" "$UI_RUN_DIR/sort-live-quote.json" >/dev/null
check_order last_price desc "$UI_RUN_DIR/sort-live-quote.json"

for field in last_price daily_change extended_change; do
  for direction in desc asc; do
    "$here/action.sh" dev-set-watch-sort "$field:$direction"
    sleep 0.25
    "$here/status.sh" "$UI_RUN_DIR/sort-$field-$direction.json" >/dev/null
    check_order "$field" "$direction" "$UI_RUN_DIR/sort-$field-$direction.json"
  done
done

# The first advanced field loads only the eight watchlist symbols. Later
# fields reuse that snapshot. Market cap is intentionally unavailable with
# fundamentals off, exercising the all-missing tie path in both directions.
for field in volume average_volume market_cap relative_volume rsi sma50 sma200 macd macd_histogram return_1m return_3m return_6m return_1y; do
  for direction in desc asc; do
    "$here/action.sh" dev-set-watch-sort "$field:$direction"
    "$here/wait.sh" 's["watch_sort"]["metric_count"] == 8 and not s["watch_sort"]["loading"]' 30 >/dev/null
    "$here/status.sh" "$UI_RUN_DIR/sort-$field-$direction.json" >/dev/null
    check_order "$field" "$direction" "$UI_RUN_DIR/sort-$field-$direction.json"
  done
done

# Remove a sorted row with its real Delete handler, then re-add the current
# chart symbol with the pane's + button. Advanced metrics follow the union.
"$here/action.sh" dev-set-watch-sort symbol:asc
"$here/wait.sh" 's["watch_sort"]["lists"]["0"]["rows"][-1] == "TSLA"' 5
"$here/click.sh" 950 470
"$here/wait.sh" 's["chart"]["symbol"] == "TSLA" and s["watch_sort"]["lists"]["0"]["selected"] == "TSLA"' 10
"$here/action.sh" dev-set-watch-sort rsi:asc
"$here/wait.sh" 's["watch_sort"]["metric_count"] == 8 and not s["watch_sort"]["loading"]' 30 >/dev/null
"$here/key.sh" Delete
"$here/wait.sh" 's["watch_sort"]["lists"]["0"]["manual"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "AMD", "META"] and s["watch_sort"]["metric_count"] == 7 and not s["watch_sort"]["loading"]' 30
"$here/action.sh" dev-search TSLA
sleep 0.5
"$here/action.sh" dev-activate-search
"$here/wait.sh" 's["chart"]["symbol"] == "TSLA"' 10
"$here/click.sh" 1090 197
"$here/wait.sh" 's["watch_sort"]["lists"]["0"]["manual"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "AMD", "META", "TSLA"] and s["watch_sort"]["metric_count"] == 8 and not s["watch_sort"]["loading"]' 30
"$here/action.sh" dev-move-watch-row '0|TSLA|AAPL'
"$here/click.sh" 950 260
"$here/wait.sh" 's["chart"]["symbol"] == "SPY" and s["watch_sort"]["lists"]["0"]["selected"] == "SPY"' 10
echo "sorted-row removal and re-add passed"

# Persist RSI/ASC and the dragged manual order across a real restart.
"$here/action.sh" dev-set-watch-sort rsi:asc
"$here/wait.sh" 's["watch_sort"]["metric_count"] == 8 and not s["watch_sort"]["loading"]' 30 >/dev/null
"$here/stop.sh"
"$here/start.sh"
"$here/wait.sh" 's["watch_sort"]["field"] == "rsi" and not s["watch_sort"]["descending"] and s["watch_sort"]["metric_count"] == 8 and not s["watch_sort"]["loading"]' 30
"$here/status.sh" "$UI_RUN_DIR/sort-restart.json" >/dev/null
check_order rsi asc "$UI_RUN_DIR/sort-restart.json"
python3 - "$UI_RUN_DIR/sort-restart.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["lists"]["0"]["manual"] == ["SPY", "QQQ", "TSLA", "AAPL", "MSFT", "NVDA", "AMD", "META"]
print("restart persistence passed")
PY
grep -q '^watch_sort = "rsi"$' "$UI_CONFIG/alpa/ui.toml"
grep -q '^watch_sort_descending = false$' "$UI_CONFIG/alpa/ui.toml"

# Add a second list while stopped. The same global field/direction applies to
# both, the metric union grows to nine, and manual orders remain independent.
"$here/stop.sh"
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
addition = '\n[[watchlists]]\nname = "Second"\nsymbols = ["AMD", "AMZN", "AAPL"]\n'
assert 'name = "Second"' not in text
assert "\n[motion]" in text
path.write_text(text.replace("\n[motion]", addition + "\n[motion]", 1))
PY
"$here/start.sh"
"$here/wait.sh" 's["watch_sort"]["metric_count"] == 9 and not s["watch_sort"]["loading"]' 30
"$here/status.sh" "$UI_RUN_DIR/sort-two-lists.json" >/dev/null
check_order rsi asc "$UI_RUN_DIR/sort-two-lists.json" 0
check_order rsi asc "$UI_RUN_DIR/sort-two-lists.json" 1

# Capture real narrow windows, not just crops of a wide window.
"$here/stop.sh"
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import re
import sys
path = Path(sys.argv[1])
text = path.read_text()
# The Next earnings column sets a wider minimum than the old four columns.
text, widths = re.subn(r"(?m)^window_width = \d+$", "window_width = 950", text, count=1)
text, heights = re.subn(r"(?m)^window_height = \d+$", "window_height = 600", text, count=1)
assert widths == heights == 1
path.write_text(text)
PY
"$here/start.sh"
"$here/wait.sh" 's["watch_sort"]["metric_count"] == 9 and not s["watch_sort"]["loading"]' 30 >/dev/null
"$here/action.sh" dev-watch-sort-popover on
"$here/wait.sh" 's["watch_sort"]["popover_open"]' 5
"$here/shot.sh" "$UI_RUN_DIR/watchlist-sort-classic-narrow.png" 950x600+0+0
"$here/action.sh" dev-watch-sort-popover off
"$here/wait.sh" 'not s["watch_sort"]["popover_open"]' 5

"$here/stop.sh"
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import sys
path = Path(sys.argv[1])
text = path.read_text()
assert 'look = "classic"' in text
path.write_text(text.replace('look = "classic"', 'look = "tradingview"', 1))
PY
"$here/start.sh"
"$here/wait.sh" 's["watch_sort"]["metric_count"] == 9 and not s["watch_sort"]["loading"]' 30 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/sort-picker-before.json" >/dev/null
"$here/scroll-probe.sh" 798 130 down 1 "$UI_RUN_DIR/sort-picker-preview.json"
python3 - "$UI_RUN_DIR/sort-picker-before.json" "$UI_RUN_DIR/sort-picker-preview.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))
preview = json.load(open(sys.argv[2]))
assert before["watch_sort"]["selected_list"] == 0, before
assert preview["watch_sort"]["selected_list"] == 0, preview
assert preview["dropdowns"]["watchlist-picker"]["labels"][1] == "Second", preview
print("watchlist live preview: visible Second, committed Main passed")
PY
"$here/wait.sh" 's["watch_sort"]["selected_list"] == 1 and not s["watch_sort"]["watch_picker_open"]' 5
"$here/scroll.sh" 798 130 down 1
"$here/wait.sh" 's["watch_sort"]["selected_list"] == 0 and not s["watch_sort"]["watch_picker_open"]' 5
"$here/scroll.sh" 798 130 up 1
"$here/wait.sh" 's["watch_sort"]["selected_list"] == 1 and not s["watch_sort"]["watch_picker_open"]' 5
"$here/scroll.sh" 798 130 down 1
"$here/wait.sh" 's["watch_sort"]["selected_list"] == 0 and not s["watch_sort"]["watch_picker_open"]' 5
echo "closed watchlist picker cycling and wrapping passed"
"$here/scroll-probe.sh" 798 130 down 1 "$UI_RUN_DIR/sort-picker-cancel-click.json" click
sleep 0.35
"$here/status.sh" "$UI_RUN_DIR/sort-picker-cancel-after.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-picker-cancel-click.json" "$UI_RUN_DIR/sort-picker-cancel-after.json" <<'PY'
import json
import sys
for path in sys.argv[1:]:
    state = json.load(open(path))
    assert state["watch_sort"]["selected_list"] == 0, state
    assert state["dropdowns"]["watchlist-picker"]["labels"][1] == "Main", state
print("watchlist immediate-click cancellation passed")
PY
"$here/key.sh" Escape
"$here/action.sh" dev-open-watch-picker
"$here/wait.sh" 's["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/scroll.sh" 798 130 down 1
sleep 0.3
"$here/wait.sh" 's["watch_sort"]["selected_list"] == 0 and s["watch_sort"]["watch_picker_open"]' 2 >/dev/null
"$here/action.sh" dev-close-watch-picker
"$here/wait.sh" 'not s["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/action.sh" dev-open-watch-picker
"$here/wait.sh" 's["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/scroll.sh" 798 130 down 1
"$here/action.sh" dev-close-watch-picker
sleep 0.35
"$here/status.sh" "$UI_RUN_DIR/sort-picker-quick-close.json" >/dev/null
python3 - "$UI_RUN_DIR/sort-picker-quick-close.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))
assert state["watch_sort"]["selected_list"] == 0, state
assert not state["watch_sort"]["watch_picker_open"], state
assert state["dropdowns"]["watchlist-picker"]["labels"][1] == "Main", state
print("open-menu scroll leaves no deferred commit after quick close")
PY
echo "open watchlist picker guard passed"
"$here/action.sh" dev-watch-sort-popover on
"$here/wait.sh" 's["watch_sort"]["popover_open"]' 5
"$here/shot.sh" "$UI_RUN_DIR/watchlist-sort-tradingview-narrow.png" 950x600+0+0
"$here/action.sh" dev-watch-sort-popover off
"$here/wait.sh" 'not s["watch_sort"]["popover_open"]' 5
"$here/stop.sh"

python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import sys
import tomllib
with open(sys.argv[1], "rb") as stream:
    config = tomllib.load(stream)
assert config["watch_sort"] == "rsi"
assert config["watch_sort_descending"] is False
assert config["look"] == "tradingview"
# The window cannot be narrower than the five watchlist columns.
assert config["layout"]["window_width"] >= 900, config["layout"]["window_width"]
assert config["layout"]["window_height"] == 600, config["layout"]["window_height"]
assert len(config["watchlists"]) == 2
assert config["watchlists"][0]["symbols"] == ["SPY", "QQQ", "TSLA", "AAPL", "MSFT", "NVDA", "AMD", "META"]
assert config["watchlists"][1]["symbols"] == ["AMD", "AMZN", "AAPL"]
print("two-list, narrow-layout, and final persistence checks passed")
PY

echo "Watchlist sorting UI smoke test passed."
