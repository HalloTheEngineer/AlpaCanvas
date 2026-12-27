#!/usr/bin/env bash
# Verify watchlist switch and sorted-row animations using real GTK controls.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export FINNHUB_API_KEY=""
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

wait_reorder_active() {
  UI_WAIT_INTERVAL=0.01 "$here/wait.sh" \
    's["watch_sort"]["lists"]["0"]["motion"]["active"] and s["watch_sort"]["lists"]["0"]["motion"]["offset_max"] > 0' \
    3 >/dev/null
}

wait_reorder_done() {
  UI_WAIT_INTERVAL=0.01 "$here/wait.sh" \
    'not s["watch_sort"]["lists"]["0"]["motion"]["active"] and s["watch_sort"]["lists"]["0"]["motion"]["offset_max"] == 0 and all(not row["animating"] for row in s["watch_sort"]["lists"]["0"]["motion"]["rows"].values())' \
    3 >/dev/null
}

"$here/start.sh" --reset
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and s["watch_sort"]["field"] == "manual"' 20 >/dev/null
"$here/key.sh" w ctrl shift
UI_WAIT_INTERVAL=0.02 "$here/wait.sh" 's["watch_sort"]["lists"]["0"]["motion"]["rows"]["QQQ"]["y"] > 0' 5 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-initial.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-initial.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["animations_enabled"] is True, state
assert state["watchlist_animations_pref"] is True, state
assert state["gtk_animations_enabled"] is True, state
assert not state["watch_transition_running"], state
for rows in state["lists"].values():
    motion = rows["motion"]
    assert not motion["active"] and motion["offset_max"] == 0, motion
    assert all(not row["animating"] for row in motion["rows"].values()), motion
print("initial population and restored list do not animate")
PY

# Explicit field changes animate the visual transition while the model and
# manual order are already final. Repeating the same sort is a no-op.
"$here/action.sh" dev-set-watch-sort symbol:asc
wait_reorder_active
"$here/status.sh" "$UI_RUN_DIR/motion-sort-asc-mid.json" >/dev/null
"$here/shot.sh" "$UI_RUN_DIR/motion-sort-asc-mid.png" 1200x760+0+0
python3 - "$UI_RUN_DIR/motion-sort-asc-mid.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
rows = state["lists"]["0"]
assert state["animations_enabled"] is True, state
assert state["field"] == "symbol" and not state["descending"], state
assert rows["rows"] == sorted(rows["manual"]), rows
assert rows["manual"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"], rows
assert rows["selected"] == "SPY", rows
assert rows["motion"]["active"] and rows["motion"]["offset_max"] > 0, rows["motion"]
assert all(row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
assert state["watchlist_animations_pref"] is True, state
assert state["gtk_animations_enabled"] is True, state
print("ascending sort: active offsets with final model and selection passed")
PY
wait_reorder_done
"$here/status.sh" "$UI_RUN_DIR/motion-sort-asc-done.json" >/dev/null
"$here/action.sh" dev-set-watch-sort symbol:asc
"$here/status.sh" "$UI_RUN_DIR/motion-sort-noop.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-sort-asc-done.json" "$UI_RUN_DIR/motion-sort-noop.json" <<'PY'
import json
import sys
done = json.load(open(sys.argv[1]))["watch_sort"]["lists"]["0"]["motion"]
noop = json.load(open(sys.argv[2]))["watch_sort"]["lists"]["0"]["motion"]
assert not noop["active"] and noop["offset_max"] == 0, noop
assert noop["generation"] == done["generation"], (done, noop)
print("unchanged sort does not start another animation")
PY

"$here/action.sh" dev-set-watch-sort symbol:desc
wait_reorder_active
"$here/status.sh" "$UI_RUN_DIR/motion-sort-desc-mid.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-sort-desc-mid.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
rows = state["lists"]["0"]
assert state["descending"] is True, state
assert rows["rows"] == sorted(rows["manual"], reverse=True), rows
assert rows["motion"]["active"] and rows["motion"]["offset_max"] > 0, rows["motion"]
print("descending reversal: final order with active transition passed")
PY
old_generation=$(python3 - "$UI_RUN_DIR/motion-sort-desc-mid.json" <<'PY'
import json
import sys
print(json.load(open(sys.argv[1]))["watch_sort"]["lists"]["0"]["motion"]["generation"])
PY
)
"$here/action.sh" dev-set-watch-sort symbol:asc
UI_WAIT_INTERVAL=0.005 "$here/wait.sh" "s[\"watch_sort\"][\"lists\"][\"0\"][\"motion\"][\"generation\"] > $old_generation and s[\"watch_sort\"][\"lists\"][\"0\"][\"motion\"][\"active\"] and s[\"watch_sort\"][\"lists\"][\"0\"][\"motion\"][\"offset_max\"] > 0" 3 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-sort-retarget.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-sort-retarget.json" "$old_generation" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
rows = state["lists"]["0"]
assert state["field"] == "symbol" and not state["descending"], state
assert rows["rows"] == sorted(rows["manual"]), rows
assert rows["motion"]["generation"] > int(sys.argv[2]), rows["motion"]
assert rows["motion"]["active"] and rows["motion"]["offset_max"] > 0, rows["motion"]
print("rapid explicit re-sort supersedes the older generation")
PY
wait_reorder_done

# Live-quote changes animate actual order swaps. Establish a deterministic
# descending order, then exchange only the adjacent AMD/META pair.
"$here/action.sh" dev-set-watch-sort last_price:desc
wait_reorder_done
for quote in SPY:800 QQQ:700 AAPL:600 MSFT:500 NVDA:400 TSLA:300 AMD:200 META:100; do
  symbol="${quote%%:*}"
  price="${quote##*:}"
  "$here/action.sh" dev-set-watch-quote "$symbol|$price|now"
done
wait_reorder_done
"$here/status.sh" "$UI_RUN_DIR/motion-quote-baseline.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-quote-baseline.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]["lists"]["0"]
expected = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"]
assert state["rows"] == expected, state
assert not state["motion"]["active"] and state["motion"]["offset_max"] == 0, state
print("deterministic quote-sort baseline settled")
PY
old_generation=$(python3 - "$UI_RUN_DIR/motion-quote-baseline.json" <<'PY'
import json
import sys
print(json.load(open(sys.argv[1]))["watch_sort"]["lists"]["0"]["motion"]["generation"])
PY
)
"$here/action.sh" dev-set-watch-quote 'META|250|now'
wait_reorder_active
"$here/status.sh" "$UI_RUN_DIR/motion-quote-swap-mid.json" >/dev/null

# An identical flush during the pair swap must not cancel or replace it.
"$here/action.sh" dev-set-watch-quote 'META|250|now'
"$here/status.sh" "$UI_RUN_DIR/motion-quote-unchanged.json" >/dev/null

# Reverse the pair while the first swap is still running. The new generation
# starts from current visual offsets rather than jumping to logical allocations.
"$here/action.sh" dev-set-watch-quote 'AMD|275|now'
UI_WAIT_INTERVAL=0.005 "$here/wait.sh" 's["watch_sort"]["lists"]["0"]["motion"]["generation"] > '"$old_generation"' and s["watch_sort"]["lists"]["0"]["motion"]["active"] and s["watch_sort"]["lists"]["0"]["motion"]["offset_max"] > 0' 3 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-quote-retarget.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-quote-swap-mid.json" "$UI_RUN_DIR/motion-quote-unchanged.json" "$UI_RUN_DIR/motion-quote-retarget.json" "$old_generation" <<'PY'
import json
import sys
mid = json.load(open(sys.argv[1]))["watch_sort"]["lists"]["0"]
unchanged = json.load(open(sys.argv[2]))["watch_sort"]["lists"]["0"]
retarget = json.load(open(sys.argv[3]))["watch_sort"]["lists"]["0"]
old_generation = int(sys.argv[4])
expected_swap = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "META", "AMD"]
assert mid["rows"] == expected_swap, mid
assert mid["motion"]["generation"] > old_generation, mid["motion"]
assert mid["motion"]["active"] and mid["motion"]["offset_max"] > 0, mid["motion"]
moving = {symbol for symbol, row in mid["motion"]["rows"].items() if abs(row["offset"]) > 0.01}
assert moving == {"AMD", "META"}, moving
assert unchanged["motion"]["generation"] == mid["motion"]["generation"], (mid, unchanged)
assert unchanged["motion"]["active"] and unchanged["motion"]["offset_max"] > 0, unchanged
assert unchanged["rows"] == expected_swap, unchanged
expected_retarget = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"]
assert retarget["rows"] == expected_retarget, retarget
assert retarget["motion"]["generation"] > mid["motion"]["generation"], retarget["motion"]
assert retarget["motion"]["active"] and retarget["motion"]["offset_max"] > 0, retarget["motion"]
print("quote pair swap, unchanged-flush continuity, and visual retarget passed")
PY
wait_reorder_done

# Advanced-metric completion uses the same animator when arrival changes order.
"$here/action.sh" dev-set-watch-sort rsi:asc
UI_WAIT_STATUS_FILE="$UI_RUN_DIR/motion-metric-loading.json" UI_WAIT_INTERVAL=0.005 "$here/wait.sh" 's["watch_sort"]["loading"]' 5 >/dev/null
"$here/wait.sh" 's["watch_sort"]["metric_count"] == 8 and not s["watch_sort"]["loading"]' 30 >/dev/null
wait_reorder_active
"$here/status.sh" "$UI_RUN_DIR/motion-metric-arrived.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-metric-loading.json" "$UI_RUN_DIR/motion-metric-arrived.json" <<'PY'
import json
import sys
before = json.load(open(sys.argv[1]))["watch_sort"]
after = json.load(open(sys.argv[2]))["watch_sort"]
assert after["metric_generation"] == before["metric_generation"], (before, after)
old_motion = before["lists"]["0"]["motion"]
rows = after["lists"]["0"]
new_motion = rows["motion"]
assert new_motion["generation"] > old_motion["generation"], (old_motion, new_motion)
assert new_motion["active"] and new_motion["offset_max"] > 0, new_motion
values = after["values"]
expected = sorted(rows["manual"], key=lambda symbol: (
    values[symbol] is None,
    values[symbol] if values[symbol] is not None else 0,
    symbol,
))
assert rows["rows"] == expected, (rows["rows"], expected)
print("metric arrival animates the final sorted order")
PY
wait_reorder_done

# Hold a real drag, request explicit and live-quote sorts while it is active,
# then cancel the drop outside the rows. Every path must remain immediate.
python3 - "$DISPLAY" "$UI_RUN_DIR/motion-drag-sort.json" "$UI_RUN_DIR/motion-drag-quote.json" "$UI_RUN_DIR/motion-drag-final.json" "$UI_ACTION_DEST" "$UI_ACTION_PATH" <<'PY'
import subprocess
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, mid_file, quote_file, final_file, dest, path = sys.argv[1:]
d = display.Display(screen)

def action(name, value=None):
    params = "[]" if value is None else f"[<'{value}'>]"
    subprocess.run(
        [
            "gdbus", "call", "--session", "--dest", dest,
            "--object-path", path, "--method", "org.gtk.Actions.Activate",
            name, params, "{}",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )

xtest.fake_input(d, X.MotionNotify, x=950, y=260)
d.sync()
time.sleep(0.15)
xtest.fake_input(d, X.ButtonPress, 1)
d.sync()
try:
    time.sleep(0.05)
    for step in range(1, 13):
        x = round(950 + (400 - 950) * step / 12)
        y = round(260 + (420 - 260) * step / 12)
        xtest.fake_input(d, X.MotionNotify, x=x, y=y)
        d.sync()
        time.sleep(0.025)
    action("dev-set-watch-sort", "symbol:asc")
    action("dev-status", mid_file)
    action("dev-set-watch-sort", "last_price:desc")
    action("dev-set-watch-quote", "META|10000|now")
    action("dev-status", quote_file)
finally:
    xtest.fake_input(d, X.ButtonRelease, 1)
    d.sync()
time.sleep(0.25)
action("dev-status", final_file)
PY
python3 - "$UI_RUN_DIR/motion-drag-sort.json" "$UI_RUN_DIR/motion-drag-quote.json" "$UI_RUN_DIR/motion-drag-final.json" <<'PY'
import json
import sys
mid_snapshot = json.load(open(sys.argv[1]))
mid = mid_snapshot["watch_sort"]
assert mid["dragging"] is True, mid
assert mid["field"] == "symbol" and not mid["descending"], mid
assert mid["lists"]["0"]["rows"] == sorted(mid["lists"]["0"]["manual"]), mid
for rows in mid["lists"].values():
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
quote = json.load(open(sys.argv[2]))["watch_sort"]
assert quote["dragging"] is True, quote
assert quote["field"] == "last_price" and quote["descending"], quote
expected_quote = ["META", "SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD"]
assert quote["lists"]["0"]["rows"] == expected_quote, quote["lists"]["0"]
assert quote["lists"]["0"]["manual"] == mid["lists"]["0"]["manual"], quote
for rows in quote["lists"].values():
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
final_snapshot = json.load(open(sys.argv[3]))
final = final_snapshot["watch_sort"]
expected = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"]
assert final_snapshot["chart"]["symbol"] == "SPY", final_snapshot["chart"]
assert final["dragging"] is False and final["field"] == "manual", final
assert final["lists"]["0"]["manual"] == expected, final
assert final["lists"]["0"]["rows"] == expected, final
for rows in final["lists"].values():
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
print("active drag keeps explicit/quote sorts immediate and preserves order/chart")
PY
"$here/stop.sh"

# Add a second list and use the narrow TradingView layout for the real picker.
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import re
import sys
path = Path(sys.argv[1])
text = path.read_text()
addition = """
[[watchlists]]
name = "Second"
symbols = ["AMD", "AMZN", "AAPL"]
"""
assert 'name = "Second"' not in text
marker = "[motion]"
assert marker in text
text = text.replace(marker, addition + marker, 1)
text = text.replace('look = "classic"', 'look = "tradingview"', 1)
# 940 keeps the five watchlist columns inside the window.
text, widths = re.subn(r"(?m)^window_width = [0-9]+$", "window_width = 950", text, count=1)
text, heights = re.subn(r"(?m)^window_height = [0-9]+$", "window_height = 600", text, count=1)
assert widths == heights == 1
path.write_text(text)
PY
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and len(s["watch_sort"]["lists"]) == 2' 20 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-two-list-initial.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-two-list-initial.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["selected_list"] == 0 and state["watch_visible_list"] == "0", state
assert not state["watch_transition_running"], state
for rows in state["lists"].values():
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
print("two-list startup restores pages and rows without animation")
PY

# The label previews first; the stack transition starts only at the commit.
"$here/scroll-probe.sh" 798 130 down 1 "$UI_RUN_DIR/motion-switch-preview.json"
python3 - "$UI_RUN_DIR/motion-switch-preview.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["selected_list"] == 0 and state["watch_visible_list"] == "0", state
assert not state["watch_transition_running"], state
print("watchlist preview leaves the committed stack page and chart unchanged")
PY
UI_WAIT_INTERVAL=0.005 "$here/wait.sh"   's["watch_sort"]["selected_list"] == 1 and s["watch_sort"]["watch_transition_running"]'   3 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-switch-mid.json" >/dev/null
"$here/shot.sh" "$UI_RUN_DIR/motion-switch-mid.png" 950x600+0+0
python3 - "$UI_RUN_DIR/motion-switch-mid.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["selected_list"] == 1 and state["watch_visible_list"] == "1", state
assert state["watch_transition_running"], state
print("watchlist commit runs the stack transition without changing the chart")
PY
UI_WAIT_INTERVAL=0.01 "$here/wait.sh" 'not s["watch_sort"]["watch_transition_running"]' 3 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-switch-done.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-switch-done.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["lists"]["0"]["selected"] == "SPY", state["lists"]
assert state["lists"]["1"]["selected"] is None, state["lists"]
print("completed watchlist transition preserves chart and row selection")
PY

# Scrolling over an open menu is rejected and cannot leave a deferred switch.
"$here/action.sh" dev-open-watch-picker
"$here/wait.sh" 's["watch_sort"]["watch_picker_open"]' 5 >/dev/null
"$here/scroll.sh" 798 130 down 1
sleep 0.2
"$here/status.sh" "$UI_RUN_DIR/motion-switch-rejected.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-switch-rejected.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["selected_list"] == 1 and state["watch_visible_list"] == "1", state
assert state["watch_picker_open"], state
assert not state["watch_transition_running"], state
print("rejected open-menu scrolling leaves the committed page unchanged")
PY
"$here/action.sh" dev-close-watch-picker
"$here/wait.sh" 'not s["watch_sort"]["watch_picker_open"]' 5 >/dev/null

# Selecting the already-visible list is a no-op.
"$here/action.sh" dev-select-watch-list Second
"$here/status.sh" "$UI_RUN_DIR/motion-switch-same.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-switch-same.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["selected_list"] == 1 and state["watch_visible_list"] == "1", state
assert not state["watch_transition_running"], state
print("same-list selection does not start a transition")
PY

# A second committed choice retargets the still-running GTK stack transition.
"$here/action.sh" dev-select-watch-list Main
UI_WAIT_INTERVAL=0.005 "$here/wait.sh" 's["watch_sort"]["selected_list"] == 0 and s["watch_sort"]["watch_transition_running"]' 3 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-switch-retarget-first.json" >/dev/null
"$here/action.sh" dev-select-watch-list Second
"$here/status.sh" "$UI_RUN_DIR/motion-switch-retarget-second.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-switch-retarget-first.json" "$UI_RUN_DIR/motion-switch-retarget-second.json" <<'PY'
import json
import sys
first = json.load(open(sys.argv[1]))
second = json.load(open(sys.argv[2]))
assert first["watch_sort"]["watch_transition_running"], first["watch_sort"]
state = second["watch_sort"]
assert second["chart"]["symbol"] == "SPY", second["chart"]
assert state["selected_list"] == 1 and state["watch_visible_list"] == "1", state
assert state["watch_transition_running"], state
print("rapid watchlist choice retargets the active stack transition")
PY
UI_WAIT_INTERVAL=0.01 "$here/wait.sh" 'not s["watch_sort"]["watch_transition_running"]' 3 >/dev/null

# Return to Main. Explicit sorting animates only the mapped page; the hidden
# page receives the same final model order without visual offsets.
"$here/action.sh" dev-select-watch-list Main
UI_WAIT_INTERVAL=0.005 "$here/wait.sh" 's["watch_sort"]["selected_list"] == 0' 3 >/dev/null
UI_WAIT_INTERVAL=0.01 "$here/wait.sh" 'not s["watch_sort"]["watch_transition_running"]' 3 >/dev/null
"$here/action.sh" dev-set-watch-sort symbol:asc
wait_reorder_active
"$here/status.sh" "$UI_RUN_DIR/motion-hidden-list-mid.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-hidden-list-mid.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
visible = state["lists"]["0"]
hidden = state["lists"]["1"]
assert visible["motion"]["active"] and visible["motion"]["offset_max"] > 0, visible["motion"]
assert hidden["rows"] == sorted(hidden["manual"]), hidden
assert not hidden["motion"]["active"] and hidden["motion"]["offset_max"] == 0, hidden["motion"]
assert all(not row["animating"] for row in hidden["motion"]["rows"].values()), hidden["motion"]
assert visible["manual"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"], visible
assert hidden["manual"] == ["AMD", "AMZN", "AAPL"], hidden
print("hidden list sorts immediately while only the visible page animates")
PY
wait_reorder_done

# A hidden list also applies automatic quote swaps immediately. An unrelated
# hidden-list update must not cancel the visible list's active pair swap.
"$here/action.sh" dev-set-watch-sort last_price:desc
wait_reorder_done
for quote in SPY:800 QQQ:700 AAPL:600 MSFT:500 NVDA:400 TSLA:300 AMD:200 META:100 AMZN:500; do
  symbol="${quote%%:*}"
  price="${quote##*:}"
  "$here/action.sh" dev-set-watch-quote "$symbol|$price|now"
done
wait_reorder_done
"$here/status.sh" "$UI_RUN_DIR/motion-hidden-quote-baseline.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-hidden-quote-baseline.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
visible = state["lists"]["0"]
hidden = state["lists"]["1"]
assert visible["rows"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"], visible
assert hidden["rows"] == ["AAPL", "AMZN", "AMD"], hidden
for rows in state["lists"].values():
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
print("hidden automatic-sort baseline settled")
PY
"$here/action.sh" dev-set-watch-quote 'META|250|now'
wait_reorder_active
"$here/status.sh" "$UI_RUN_DIR/motion-hidden-quote-visible-mid.json" >/dev/null
"$here/action.sh" dev-set-watch-quote 'AMZN|100|now'
"$here/status.sh" "$UI_RUN_DIR/motion-hidden-quote-after.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-hidden-quote-baseline.json" "$UI_RUN_DIR/motion-hidden-quote-visible-mid.json" "$UI_RUN_DIR/motion-hidden-quote-after.json" <<'PY'
import json
import sys
baseline = json.load(open(sys.argv[1]))["watch_sort"]
mid = json.load(open(sys.argv[2]))["watch_sort"]
after = json.load(open(sys.argv[3]))["watch_sort"]
expected_visible = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "META", "AMD"]
assert mid["lists"]["0"]["rows"] == expected_visible, mid["lists"]["0"]
assert mid["lists"]["0"]["motion"]["generation"] > baseline["lists"]["0"]["motion"]["generation"]
visible = after["lists"]["0"]
assert visible["rows"] == expected_visible, visible
assert visible["motion"]["generation"] == mid["lists"]["0"]["motion"]["generation"], (mid, after)
assert visible["motion"]["active"] and visible["motion"]["offset_max"] > 0, visible["motion"]
hidden = after["lists"]["1"]
assert hidden["rows"] == ["AAPL", "AMD", "AMZN"], hidden
assert hidden["motion"]["generation"] > baseline["lists"]["1"]["motion"]["generation"], hidden["motion"]
assert not hidden["motion"]["active"] and hidden["motion"]["offset_max"] == 0, hidden["motion"]
assert all(not row["animating"] for row in hidden["motion"]["rows"].values()), hidden["motion"]
print("hidden quote swap is immediate and preserves visible pair motion")
PY
wait_reorder_done

# GTK's system animation property overrides the default-on app preference for
# both explicit sorting and list switches, without changing final state.
"$here/action.sh" dev-set-gtk-animations off
UI_WAIT_INTERVAL=0.01 "$here/wait.sh" 'not s["watch_sort"]["gtk_animations_enabled"] and not s["watch_sort"]["animations_enabled"]' 3 >/dev/null
"$here/action.sh" dev-set-watch-sort symbol:desc
"$here/status.sh" "$UI_RUN_DIR/motion-gtk-disabled-sort.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-gtk-disabled-sort.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["watchlist_animations_pref"] is True, state
assert state["gtk_animations_enabled"] is False, state
assert state["animations_enabled"] is False, state
for rows in state["lists"].values():
    assert rows["rows"] == sorted(rows["manual"], reverse=True), rows
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
print("GTK reduced motion disables explicit-sort animation only")
PY
"$here/action.sh" dev-select-watch-list Second
"$here/status.sh" "$UI_RUN_DIR/motion-gtk-disabled-switch.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-gtk-disabled-switch.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["selected_list"] == 1 and state["watch_visible_list"] == "1", state
assert not state["watch_transition_running"], state
print("GTK reduced motion disables the watchlist stack transition")
PY
"$here/action.sh" dev-set-gtk-animations on
UI_WAIT_INTERVAL=0.01 "$here/wait.sh" 's["watch_sort"]["gtk_animations_enabled"] and s["watch_sort"]["animations_enabled"]' 3 >/dev/null

# Leave a changed, settled sort for the persisted-preference-disabled restart.
"$here/action.sh" dev-set-watch-sort manual:asc
UI_WAIT_INTERVAL=0.01 "$here/wait.sh" 'all(not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0 and all(not row["animating"] for row in rows["motion"]["rows"].values()) for rows in s["watch_sort"]["lists"].values())' 3 >/dev/null
"$here/status.sh" "$UI_RUN_DIR/motion-before-disabled-restart.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-before-disabled-restart.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["field"] == "manual", state
for rows in state["lists"].values():
    assert rows["rows"] == rows["manual"], rows
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
print("re-enabled motion settles cleanly before the preference restart")
PY
"$here/stop.sh"

# Disabled mode keeps exactly the same final state with no active transition.
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import re
import sys
path = Path(sys.argv[1])
text = path.read_text()
assert "watchlist_animations = true" in text
text = text.replace("watchlist_animations = true", "watchlist_animations = false", 1)
text, count = re.subn(r"(?m)^selected_list = .*$", 'selected_list = "Main"', text, count=1)
assert count == 1
path.write_text(text)
PY
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and len(s["watch_sort"]["lists"]) == 2' 20 >/dev/null
"$here/action.sh" dev-set-watch-sort symbol:asc
"$here/status.sh" "$UI_RUN_DIR/motion-disabled-sort.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-disabled-sort.json" <<'PY'
import json
import sys
state = json.load(open(sys.argv[1]))["watch_sort"]
assert state["animations_enabled"] is False, state
assert state["watchlist_animations_pref"] is False, state
assert state["gtk_animations_enabled"] is True, state
assert state["selected_list"] == 0, state
for rows in state["lists"].values():
    assert rows["rows"] == sorted(rows["manual"]), rows
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
print("disabled sort applies final order without animation")
PY

# Automatic quote swaps use the same immediate path when the saved motion
# preference is off, then restore the explicit sort used by the final checks.
"$here/action.sh" dev-set-watch-sort last_price:desc
for quote in SPY:800 QQQ:700 AAPL:600 MSFT:500 NVDA:400 TSLA:300 AMD:200 META:100; do
  symbol="${quote%%:*}"
  price="${quote##*:}"
  "$here/action.sh" dev-set-watch-quote "$symbol|$price|now"
done
"$here/status.sh" "$UI_RUN_DIR/motion-disabled-quote-baseline.json" >/dev/null
"$here/action.sh" dev-set-watch-quote 'META|250|now'
"$here/status.sh" "$UI_RUN_DIR/motion-disabled-quote-after.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-disabled-quote-baseline.json" "$UI_RUN_DIR/motion-disabled-quote-after.json" <<'PY'
import json
import sys
baseline = json.load(open(sys.argv[1]))["watch_sort"]
after = json.load(open(sys.argv[2]))["watch_sort"]
assert baseline["lists"]["0"]["rows"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META"], baseline
assert after["field"] == "last_price" and after["descending"], after
assert after["animations_enabled"] is False and after["watchlist_animations_pref"] is False, after
assert after["lists"]["0"]["rows"] == ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "META", "AMD"], after["lists"]["0"]
for rows in after["lists"].values():
    assert not rows["motion"]["active"] and rows["motion"]["offset_max"] == 0, rows["motion"]
    assert all(not row["animating"] for row in rows["motion"]["rows"].values()), rows["motion"]
print("disabled preference applies automatic quote swaps without animation")
PY
"$here/action.sh" dev-set-watch-sort symbol:asc
"$here/scroll.sh" 798 130 down 1
UI_WAIT_INTERVAL=0.005 "$here/wait.sh" 's["watch_sort"]["selected_list"] == 1' 3 >/dev/null
sleep 0.2
"$here/status.sh" "$UI_RUN_DIR/motion-disabled-switch.json" >/dev/null
python3 - "$UI_RUN_DIR/motion-disabled-switch.json" <<'PY'
import json
import sys
snapshot = json.load(open(sys.argv[1]))
state = snapshot["watch_sort"]
assert snapshot["chart"]["symbol"] == "SPY", snapshot["chart"]
assert state["selected_list"] == 1 and state["watch_visible_list"] == "1", state
assert not state["watch_transition_running"], state
print("disabled watchlist switch commits without animation or chart activation")
PY
"$here/stop.sh"

python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import sys
import tomllib
with open(sys.argv[1], "rb") as stream:
    config = tomllib.load(stream)
assert config["motion"]["watchlist_animations"] is False
assert config["watch_sort"] == "symbol"
assert config["watch_sort_descending"] is False
assert config["look"] == "tradingview"
assert len(config["watchlists"]) == 2
print("motion preference and final state persistence passed")
PY

echo "Watchlist motion UI smoke test passed."
