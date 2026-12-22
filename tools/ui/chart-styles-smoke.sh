#!/usr/bin/env bash
# End-to-end Heikin Ashi, line, and area chart checks using offline fixtures.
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
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240 and s["chart"]["style"] == "filled"' 20
"$here/action.sh" dev-add-indicator sma
"$here/action.sh" dev-add-indicator script

# Select HA through the real Settings dropdown, not only the developer action.
"$here/action.sh" dev-open-settings
"$here/action.sh" dev-settings-page chart
"$here/click.sh" 865 180
sleep 0.3
"$here/click.sh" 880 335
"$here/wait.sh" 's["chart"]["style"] == "heikin-ashi"' 5
"$here/action.sh" dev-close-settings
"$here/hover.sh" 600 400
sleep 0.5
"$here/shot.sh" "$UI_RUN_DIR/style-heikin-ashi.png" 1200x760+0+0

# Freeze the display prefix and prove that style changes do not alter raw analysis.
"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["active"] and s["chart"]["replay"]["cursor"] == 150 and s["chart"]["bars"] == 151' 5
"$here/hover.sh" 100 400
"$here/status.sh" > "$UI_RUN_DIR/style-replay-ha-before.json"
raw_close=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["chart"]["raw_last_close"])' "$UI_RUN_DIR/style-replay-ha-before.json")
"$here/wait.sh" 's["chart"]["raw_last_close"] != '"$raw_close" 5
"$here/status.sh" > "$UI_RUN_DIR/style-replay-ha-raw.json"
"$here/key.sh" F5
sleep 1
"$here/status.sh" > "$UI_RUN_DIR/style-replay-ha-refresh.json"
for style in filled line area heikin-ashi; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/wait.sh" "s[\"chart\"][\"style\"] == \"$style\"" 5
  sleep 0.5
  "$here/status.sh" > "$UI_RUN_DIR/style-replay-$style.json"
done
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
load = lambda name: json.loads((root / name).read_text())["chart"]
base = load("style-replay-ha-before.json")
for name in [
    "style-replay-ha-raw.json",
    "style-replay-ha-refresh.json",
    "style-replay-heikin-ashi.json",
]:
    other = load(name)
    for key in [
        "presentation_last", "indicator_last_values", "indicator_points",
        "last_close", "last_time", "replay",
    ]:
        assert base[key] == other[key], (name, key)
raw_styles = [load(f"style-replay-{style}.json") for style in ["filled", "line", "area"]]
for other in raw_styles:
    assert other["presentation_last"] == raw_styles[0]["presentation_last"]
    assert other["indicator_last_values"] == base["indicator_last_values"]
    assert other["indicator_points"] == base["indicator_points"]
    assert other["last_close"] == base["last_close"]
raw = raw_styles[0]["presentation_last"]
ha = base["presentation_last"]
expected_close = (raw["open"] + raw["high"] + raw["low"] + raw["close"]) / 4
assert abs(ha["close"] - expected_close) < 1e-9, (ha, raw)
assert ha["high"] >= max(raw["high"], ha["open"], ha["close"]) - 1e-9
assert ha["low"] <= min(raw["low"], ha["open"], ha["close"]) + 1e-9
assert ha["volume"] == raw["volume"]
print("replay style isolation and HA formulas passed")
PY

# Fixed VP stays raw and identical while the presentation and HA bounds change.
"$here/action.sh" dev-volume-profile range:100:150
"$here/action.sh" dev-volume-profile rows:12
"$here/wait.sh" 's["chart"]["volume_profile"]["calculated"]' 5
"$here/hover.sh" 100 400
sleep 0.5
"$here/status.sh" > "$UI_RUN_DIR/style-replay-ha-vp.json"
"$here/shot.sh" "$UI_RUN_DIR/style-heikin-ashi-vp.png" 1200x760+0+0
for style in line area filled; do
  "$here/action.sh" dev-set-chart-style "$style"
  sleep 0.5
  "$here/status.sh" > "$UI_RUN_DIR/style-replay-$style-vp.json"
done
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
load = lambda name: json.loads((root / name).read_text())["chart"]["volume_profile"]
base = load("style-replay-ha-vp.json")
for style in ["line", "area", "filled"]:
    other = load(f"style-replay-{style}-vp.json")
    for key in ["row_volumes", "total_volume", "poc_price", "value_area_low", "value_area_high"]:
        assert base[key] == other[key], (style, key)
print("fixed Volume Profile style stability passed")
PY
"$here/action.sh" dev-set-chart-style area
"$here/action.sh" dev-replay backward
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 149 and s["chart"]["volume_profile"]["replay_blocked"] and not s["chart"]["volume_profile"]["calculated"] and s["chart"]["style"] == "area"' 5
"$here/action.sh" dev-replay forward
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 150 and s["chart"]["volume_profile"]["calculated"]' 5
"$here/action.sh" dev-replay exit
"$here/action.sh" dev-volume-profile off

# Log scaling, exact manual ranges, and horizontal navigation work in each new style.
for style in heikin-ashi line area; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/action.sh" dev-set-log on
  "$here/wait.sh" "s[\"chart\"][\"style\"] == \"$style\" and s[\"chart\"][\"log_scale\"] and s[\"chart\"][\"range\"][0] > 0" 5
  sleep 0.3
  "$here/action.sh" dev-set-log off
  "$here/wait.sh" 'not s["chart"]["log_scale"]' 5
  "$here/click.sh" 600 400
  "$here/scroll.sh" 400 500 down 1 alt
  "$here/wait.sh" 'not s["chart"]["auto_scale"] and s["chart"]["price_range"] is not None' 5
  "$here/status.sh" > "$UI_RUN_DIR/style-$style-manual-before.json"
  "$here/drag.sh" 600 500 500 500
  sleep 0.7
  "$here/status.sh" > "$UI_RUN_DIR/style-$style-manual-after.json"
  python3 - "$UI_RUN_DIR" "$style" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
style = sys.argv[2]
before = json.loads((root / f"style-{style}-manual-before.json").read_text())["chart"]
after = json.loads((root / f"style-{style}-manual-after.json").read_text())["chart"]
assert before["style"] == after["style"] == style
assert before["price_range"] == after["price_range"]
assert before["offset"] != after["offset"] or before["visible"] != after["visible"]
PY
  "$here/click.sh" 390 195
  "$here/wait.sh" 's["chart"]["auto_scale"]' 5
done
echo "log, manual range, and navigation checks passed"

# Add/delete a drawing and start/cancel a measurement in every new style.
for style in heikin-ashi line area; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/click.sh" 600 400
  "$here/key.sh" h
  "$here/click.sh" 200 400
  "$here/wait.sh" 's["chart"]["drawing_count"] == 1' 5
  "$here/key.sh" Delete
  "$here/wait.sh" 's["chart"]["drawing_count"] == 0' 5
  "$here/key.sh" v
  "$here/click.sh" 300 400 1 shift
  "$here/wait.sh" 's["chart"]["measuring"]' 5
  "$here/hover.sh" 500 450
  sleep 0.3
  "$here/shot.sh" "$UI_RUN_DIR/style-$style-measure.png" 1200x760+0+0
  "$here/key.sh" Escape
  "$here/wait.sh" 'not s["chart"]["measuring"]' 5
done
echo "drawing and measuring checks passed"

# Extended-hours filtering retains the selected presentation on intraday charts.
"$here/key.sh" 2
"$here/wait.sh" 's["chart"]["timeframe"] == "5Min" and s["chart"]["raw_bars"] >= 240' 10
for style in heikin-ashi line area; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/action.sh" dev-set-extended off
  "$here/wait.sh" "not s[\"chart\"][\"extended\"] and s[\"chart\"][\"style\"] == \"$style\"" 5
  sleep 0.3
  "$here/action.sh" dev-set-extended on
  "$here/wait.sh" "s[\"chart\"][\"extended\"] and s[\"chart\"][\"style\"] == \"$style\"" 5
  sleep 0.3
done
"$here/shot.sh" "$UI_RUN_DIR/style-area-extended.png" 1200x760+0+0
"$here/key.sh" 5
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["raw_bars"] >= 240' 10

# Every style survives a real restart.
for style in filled hollow bars heikin-ashi line area; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/wait.sh" "s[\"chart\"][\"style\"] == \"$style\"" 5
  "$here/stop.sh"
  "$here/start.sh"
  "$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20
  "$here/wait.sh" "s[\"chart\"][\"style\"] == \"$style\"" 5
done
echo "all-style restart persistence passed"

# Capture actual narrow windows; shot.sh itself only crops and cannot resize.
"$here/stop.sh"
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import pathlib
import re
import sys
path = pathlib.Path(sys.argv[1])
text = path.read_text()
text, width_count = re.subn(r"(?m)^window_width = \d+$", "window_width = 900", text, count=1)
text, height_count = re.subn(r"(?m)^window_height = \d+$", "window_height = 600", text, count=1)
assert width_count == height_count == 1
path.write_text(text)
PY
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20
for style in heikin-ashi line area; do
  "$here/action.sh" dev-set-chart-style "$style"
  "$here/wait.sh" "s[\"chart\"][\"style\"] == \"$style\"" 5
  sleep 0.5
  "$here/shot.sh" "$UI_RUN_DIR/style-$style-narrow.png" 900x600+0+0
done
"$here/stop.sh"
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import pathlib
import sys
import tomllib
with pathlib.Path(sys.argv[1]).open("rb") as stream:
    config = tomllib.load(stream)
assert config["layout"]["window_width"] == 900
assert config["layout"]["window_height"] == 600
assert config["chart_style"]["candle"] == "area"
print("real 900x600 narrow-layout and persistence checks passed")
PY

echo "Chart style UI smoke test passed."
