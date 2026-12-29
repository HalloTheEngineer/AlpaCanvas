#!/usr/bin/env bash
# End-to-end configurable latest-candle offset checks using offline fixtures.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

finish() {
  code=$?
  if [ "$code" -ne 0 ]; then
    echo "--- status ---" >&2
    "$here/status.sh" >&2 || true
    for log in app mock feed; do
      echo "--- $log.log ---" >&2
      tail -40 "$UI_RUN_DIR/$log.log" >&2 || true
    done
  fi
  "$here/stop.sh"
  exit "$code"
}
trap finish EXIT

"$here/start.sh" --reset
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and s["chart"]["candle_offset"] == 0 and s["chart"]["offset"] == 0 and s["chart"]["right_blank"] == 0' 20

# Use the real spin button, including its buttons and focus behavior.
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page chart
"$here/wait.sh" 's["settings"]["open"] and s["settings"]["page"] == "chart"' 10
"$here/click.sh" 770 533
"$here/key.sh" a ctrl
"$here/type.sh" 10
"$here/key.sh" Return
"$here/wait.sh" 's["chart"]["candle_offset"] == 10 and s["chart"]["offset"] == -10 and s["chart"]["relative_offset"] == 0 and s["chart"]["right_blank"] == 10' 5

# Clicking a non-focusable row clears the editor; later typing is inert.
"$here/click.sh" 300 525
"$here/type.sh" 99
"$here/key.sh" Return
sleep 0.2
"$here/status.sh" > "$UI_RUN_DIR/offset-outside-click.json"
python3 - "$UI_RUN_DIR/offset-outside-click.json" <<'PY'
import json
import sys
chart = json.load(open(sys.argv[1]))["chart"]
assert chart["candle_offset"] == 10 and chart["offset"] == -10, chart
PY

# Blank space in the same row is outside the editor too.
"$here/click.sh" 770 533
"$here/key.sh" a ctrl
"$here/type.sh" 10
"$here/key.sh" Return
"$here/click.sh" 600 533
"$here/type.sh" 88
"$here/key.sh" Return
sleep 0.2
"$here/status.sh" > "$UI_RUN_DIR/offset-blank-row.json"
python3 - "$UI_RUN_DIR/offset-blank-row.json" <<'PY'
import json
import sys
chart = json.load(open(sys.argv[1]))["chart"]
assert chart["candle_offset"] == 10 and chart["offset"] == -10, chart
PY
"$here/shot.sh" "$UI_RUN_DIR/offset-settings.png" 1200x760+0+0

# Focus-out commits without Enter, and the native +/- buttons adjust by one.
"$here/click.sh" 770 533
"$here/key.sh" a ctrl
"$here/type.sh" 12
"$here/click.sh" 300 525
"$here/wait.sh" 's["chart"]["candle_offset"] == 12 and s["chart"]["offset"] == -12 and s["chart"]["right_blank"] == 12' 5
"$here/click.sh" 885 533
"$here/wait.sh" 's["chart"]["candle_offset"] == 13 and s["chart"]["offset"] == -13' 5
"$here/click.sh" 851 533
"$here/wait.sh" 's["chart"]["candle_offset"] == 12 and s["chart"]["offset"] == -12' 5
"$here/action.sh" dev-close-settings
echo "real spin button, +/- buttons, and outside-click focus loss passed"

# There is no artificial 100-candle maximum.
"$here/action.sh" dev-set-candle-offset 1000
"$here/wait.sh" 's["chart"]["candle_offset"] == 1000 and s["chart"]["offset"] == -1000' 5
"$here/action.sh" dev-set-candle-offset 10
"$here/wait.sh" 's["chart"]["offset"] == -10 and s["chart"]["right_blank"] == 10' 5

# Fit includes the margin while retaining every loaded bar within the limit.
"$here/key.sh" f
"$here/wait.sh" 'not s["chart"]["animated"] and s["chart"]["offset"] == -10 and s["chart"]["right_blank"] == 10 and s["chart"]["visible"] >= s["chart"]["raw_bars"] + 10' 10
"$here/status.sh" > "$UI_RUN_DIR/offset-fit.json"
python3 - "$UI_RUN_DIR/offset-fit.json" <<'PY'
import json
import sys
chart = json.load(open(sys.argv[1]))["chart"]
assert chart["visible"] == chart["raw_bars"] + 10, chart
assert chart["relative_offset"] == 0, chart
PY
"$here/shot.sh" "$UI_RUN_DIR/offset-fit.png" 1200x760+0+0
echo "unbounded input and Fit behavior passed"

# Manual pan survives a preference change as the same tab-relative position.
"$here/wait.sh" 'not s["chart"]["history_loading"]' 10
"$here/status.sh" > "$UI_RUN_DIR/offset-pan-before.json"
"$here/drag.sh" 600 500 500 500
# Let flick momentum and any requested backfill settle before sampling.
sleep 1.5
"$here/wait.sh" 'not s["chart"]["history_loading"]' 10
"$here/status.sh" > "$UI_RUN_DIR/offset-pan-after.json"
"$here/action.sh" dev-set-candle-offset 15
"$here/wait.sh" 's["chart"]["candle_offset"] == 15 and not s["chart"]["animated"]' 5
"$here/status.sh" > "$UI_RUN_DIR/offset-pan-rebased.json"
relative=$(python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
load = lambda name: json.loads((root / name).read_text())["chart"]
before = load("offset-pan-before.json")
after = load("offset-pan-after.json")
rebased = load("offset-pan-rebased.json")
assert before["offset"] != after["offset"], (before, after)
assert rebased["offset"] == after["offset"] + 10 - 15, (after, rebased)
assert rebased["relative_offset"] == after["relative_offset"], (after, rebased)
print(rebased["relative_offset"])
PY
)

# Inactive tabs retain their relative positions when the global value changes.
"$here/action.sh" dev-open-tab chart:AAPL
"$here/wait.sh" 's["chart"]["symbol"] == "AAPL" and s["chart"]["raw_bars"] >= 240' 20
"$here/wait.sh" 's["chart"]["candle_offset"] == 15 and s["chart"]["offset"] == -15 and s["chart"]["relative_offset"] == 0 and s["chart"]["visible"] == 140' 5
"$here/action.sh" dev-set-candle-offset 20
"$here/wait.sh" 's["chart"]["offset"] == -20 and s["chart"]["relative_offset"] == 0' 5
"$here/action.sh" dev-activate-tab SPY
"$here/wait.sh" 's["chart"]["symbol"] == "SPY" and s["chart"]["candle_offset"] == 20' 5
expected_offset=$((relative - 20))
"$here/wait.sh" 's["chart"]["offset"] == '"$expected_offset"' and s["chart"]["relative_offset"] == '"$relative" 5

# Restart restores both the global preference and each tab's relative offset.
"$here/wait.sh" 'not s["workspace_save_pending"]' 10
"$here/stop.sh"
"$here/start.sh"
"$here/wait.sh" 's["chart"]["symbol"] == "SPY" and s["chart"]["raw_bars"] >= 240' 20
"$here/wait.sh" 's["chart"]["candle_offset"] == 20 and s["chart"]["offset"] == '"$expected_offset"' and s["chart"]["relative_offset"] == '"$relative" 5
"$here/action.sh" dev-activate-tab AAPL
"$here/wait.sh" 's["chart"]["symbol"] == "AAPL" and s["chart"]["offset"] == -20 and s["chart"]["relative_offset"] == 0' 5
echo "manual pan, tabs, and restart persistence passed"

# Live appends and Replay retain the latest-bar margin and exact return view.
"$here/action.sh" dev-open-tab chart:MSFT
"$here/wait.sh" 's["chart"]["symbol"] == "MSFT" and s["chart"]["raw_bars"] >= 240' 20
"$here/wait.sh" 's["chart"]["offset"] == -20 and s["chart"]["relative_offset"] == 0 and s["chart"]["visible"] == 140' 5
"$here/status.sh" > "$UI_RUN_DIR/offset-live-before.json"
raw_close=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["chart"]["raw_last_close"])' "$UI_RUN_DIR/offset-live-before.json")
"$here/wait.sh" 's["chart"]["raw_last_close"] != '"$raw_close" 10
"$here/wait.sh" 's["chart"]["offset"] == -20 and s["chart"]["right_blank"] == 20 and s["chart"]["relative_offset"] == 0' 5
"$here/action.sh" dev-replay start:50
"$here/wait.sh" 's["chart"]["replay"]["active"] and s["chart"]["replay"]["cursor"] == 50 and s["chart"]["offset"] == -20 and s["chart"]["right_blank"] == 20' 5
"$here/action.sh" dev-replay forward
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 51 and s["chart"]["offset"] == -20 and s["chart"]["right_blank"] == 20' 5
"$here/shot.sh" "$UI_RUN_DIR/offset-replay.png" 1200x760+0+0
"$here/action.sh" dev-set-candle-offset 25
"$here/wait.sh" 's["chart"]["candle_offset"] == 25 and s["chart"]["offset"] == -25 and s["chart"]["relative_offset"] == 0' 5
"$here/action.sh" dev-replay exit
"$here/wait.sh" 'not s["chart"]["replay"]["active"] and s["chart"]["offset"] == -25 and s["chart"]["relative_offset"] == 0 and s["chart"]["right_blank"] == 25' 5
echo "live update and Replay behavior passed"

# A visible Replay selection keeps its window, and Exit restores that exact view.
"$here/status.sh" > "$UI_RUN_DIR/offset-replay-visible-live.json"
visible_index=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["chart"]["raw_bars"] - 20)' "$UI_RUN_DIR/offset-replay-visible-live.json")
"$here/action.sh" dev-replay "start:$visible_index"
"$here/wait.sh" 's["chart"]["replay"]["active"] and s["chart"]["replay"]["cursor"] == '"$visible_index" 5
"$here/status.sh" > "$UI_RUN_DIR/offset-replay-visible.json"
python3 - "$UI_RUN_DIR/offset-replay-visible.json" <<'PY'
import json
import sys
chart = json.load(open(sys.argv[1]))["chart"]
replay = chart["replay"]
returned = replay["return_view"]
old_first = replay["snapshot_bars"] - returned["offset"] - returned["visible"]
new_first = replay["display_bars"] - chart["offset"] - chart["visible"]
assert old_first <= replay["cursor"] < old_first + returned["visible"], chart
assert new_first == old_first, (old_first, new_first, chart)
assert chart["visible"] == returned["visible"], chart
PY
"$here/action.sh" dev-replay forward
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == '"$((visible_index + 1))" 5
"$here/status.sh" > "$UI_RUN_DIR/offset-replay-visible-step.json"
"$here/action.sh" dev-replay exit
"$here/wait.sh" 'not s["chart"]["replay"]["active"]' 5
"$here/status.sh" > "$UI_RUN_DIR/offset-replay-visible-exit.json"
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
before = json.loads((root / "offset-replay-visible.json").read_text())["chart"]
step = json.loads((root / "offset-replay-visible-step.json").read_text())["chart"]
after = json.loads((root / "offset-replay-visible-exit.json").read_text())["chart"]
assert step["offset"] == before["offset"], (before, step)
returned = before["replay"]["return_view"]
for field in ["offset", "visible", "price_range"]:
    assert after[field] == returned[field], (field, returned[field], after[field])
print("visible Replay selection and exact Exit restoration passed")
PY

# The viewport offset is shared by every price presentation.
for style in filled hollow bars heikin-ashi line area; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/wait.sh" "s[\"chart\"][\"style\"] == \"$style\" and s[\"chart\"][\"offset\"] == -25 and s[\"chart\"][\"right_blank\"] == 25" 5
done

# A final real-input change survives another restart.
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page chart
"$here/click.sh" 770 533
"$here/key.sh" a ctrl
"$here/type.sh" 7
"$here/key.sh" Return
"$here/wait.sh" 's["chart"]["candle_offset"] == 7 and s["chart"]["offset"] == -7 and s["chart"]["right_blank"] == 7' 5
"$here/action.sh" dev-close-settings
"$here/wait.sh" 'not s["workspace_save_pending"]' 10
"$here/stop.sh"
"$here/start.sh"
"$here/wait.sh" 's["chart"]["symbol"] == "MSFT" and s["chart"]["raw_bars"] >= 240' 20
"$here/wait.sh" 's["chart"]["candle_offset"] == 7 and s["chart"]["offset"] == -7 and s["chart"]["relative_offset"] == 0 and s["chart"]["right_blank"] == 7' 5
grep -q '^chart_candle_offset = 7$' "$UI_CONFIG/alpa/ui.toml"

echo "Candle offset UI smoke test passed."
