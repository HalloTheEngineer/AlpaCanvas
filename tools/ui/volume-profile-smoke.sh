#!/usr/bin/env bash
# End-to-end Volume Profile check using the offline market fixtures.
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
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20
"$here/wait.sh" 'not s["chart"]["volume_profile"]["enabled"] and s["chart"]["volume_profile"]["rows"] == 40 and s["chart"]["volume_profile"]["value_area"] == 70 and s["chart"]["volume_profile"]["split"]' 5

# Exercise the real popover switch in both directions.
"$here/click.sh" 560 195
sleep 0.3
"$here/click.sh" 680 255
"$here/wait.sh" 's["chart"]["volume_profile"]["enabled"] and s["chart"]["volume_profile"]["calculated"] and s["chart"]["volume_profile"]["computed_rows"] == 40' 5
"$here/click.sh" 680 255
"$here/wait.sh" 'not s["chart"]["volume_profile"]["enabled"] and not s["chart"]["volume_profile"]["calculated"]' 5
"$here/click.sh" 680 255
"$here/wait.sh" 's["chart"]["volume_profile"]["enabled"] and s["chart"]["volume_profile"]["calculated"]' 5
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-popover.png" 1200x760+0+0
"$here/click.sh" 560 195
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-visible.png" 1200x760+0+0
"$here/action.sh" dev-volume-profile rows:12
"$here/wait.sh" 's["chart"]["volume_profile"]["computed_rows"] == 12 and len(s["chart"]["volume_profile"]["row_volumes"]) == 12 and s["chart"]["volume_profile"]["total_volume"] > 0' 5

# Cancel one selection, then complete another through the actual popover button.
"$here/action.sh" dev-volume-profile fixed
"$here/wait.sh" 's["chart"]["volume_profile"]["range"] == "fixed" and not s["chart"]["volume_profile"]["calculated"]' 5
"$here/action.sh" dev-volume-profile arm
"$here/click.sh" 400 450
"$here/wait.sh" 's["chart"]["volume_profile"]["anchor"] is not None' 5
"$here/key.sh" Escape
"$here/wait.sh" 'not s["chart"]["volume_profile"]["armed"] and s["chart"]["volume_profile"]["anchor"] is None' 5
"$here/click.sh" 560 195
sleep 0.3
"$here/click.sh" 650 340
"$here/wait.sh" 's["chart"]["volume_profile"]["armed"]' 5
"$here/click.sh" 400 450
"$here/wait.sh" 's["chart"]["volume_profile"]["anchor"] is not None' 5
"$here/click.sh" 700 450
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is not None and s["chart"]["volume_profile"]["calculated"]' 5
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-fixed.png" 1200x760+0+0
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-wide.png" 1200x760+0+0
sleep 1
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-wide.png" 1200x760+0+0

# Fixed calculations do not depend on the viewport.
"$here/action.sh" dev-volume-profile range:100:150
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is not None and s["chart"]["volume_profile"]["calculated"]' 5
"$here/status.sh" > "$UI_RUN_DIR/vp-fixed-before-pan.json"
"$here/drag.sh" 500 500 600 500
sleep 1
"$here/status.sh" > "$UI_RUN_DIR/vp-fixed-after-pan.json"
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
before = json.loads((root / "vp-fixed-before-pan.json").read_text())["chart"]
after = json.loads((root / "vp-fixed-after-pan.json").read_text())["chart"]
assert before["offset"] != after["offset"] or before["visible"] != after["visible"]
assert before["volume_profile"]["row_volumes"] == after["volume_profile"]["row_volumes"]
print("fixed viewport independence passed")
PY

# A fixed range is hidden until the replay cursor reaches its inclusive end.
"$here/action.sh" dev-replay start:120
"$here/wait.sh" 's["chart"]["replay"]["active"] and s["chart"]["volume_profile"]["replay_blocked"] and not s["chart"]["volume_profile"]["calculated"]' 5
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-replay-blocked.png" 1200x760+0+0
"$here/action.sh" dev-volume-profile visible
"$here/wait.sh" 'not s["chart"]["volume_profile"]["replay_blocked"] and s["chart"]["volume_profile"]["calculated"]' 5
"$here/action.sh" dev-volume-profile fixed
"$here/wait.sh" 's["chart"]["volume_profile"]["replay_blocked"] and not s["chart"]["volume_profile"]["calculated"]' 5
"$here/action.sh" dev-replay start:150
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 150 and not s["chart"]["volume_profile"]["replay_blocked"] and s["chart"]["volume_profile"]["calculated"]' 5
"$here/action.sh" dev-replay backward
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 149 and s["chart"]["volume_profile"]["replay_blocked"] and not s["chart"]["volume_profile"]["calculated"]' 5
"$here/action.sh" dev-replay forward
"$here/wait.sh" 's["chart"]["replay"]["cursor"] == 150 and s["chart"]["volume_profile"]["calculated"]' 5

# Visible Range uses only the replay prefix across raw updates and refreshes.
"$here/action.sh" dev-volume-profile visible
"$here/status.sh" > "$UI_RUN_DIR/vp-replay-before-raw.json"
raw_close=$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1]))["chart"]["raw_last_close"])' "$UI_RUN_DIR/vp-replay-before-raw.json")
"$here/wait.sh" 's["chart"]["raw_last_close"] != '"$raw_close" 5
"$here/status.sh" > "$UI_RUN_DIR/vp-replay-after-raw.json"
"$here/key.sh" F5
sleep 1
"$here/status.sh" > "$UI_RUN_DIR/vp-replay-after-refresh.json"
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
before = json.loads((root / "vp-replay-before-raw.json").read_text())["chart"]
raw = json.loads((root / "vp-replay-after-raw.json").read_text())["chart"]
refresh = json.loads((root / "vp-replay-after-refresh.json").read_text())["chart"]
assert before["raw_last_close"] != raw["raw_last_close"]
for key in ["row_volumes", "total_volume", "poc_price", "value_area_low", "value_area_high"]:
    assert before["volume_profile"][key] == raw["volume_profile"][key], ("raw", key)
    assert before["volume_profile"][key] == refresh["volume_profile"][key], ("refresh", key)
assert before["replay"] == raw["replay"] == refresh["replay"]
print("visible replay isolation passed")
PY
"$here/action.sh" dev-replay exit
"$here/action.sh" dev-volume-profile fixed
"$here/wait.sh" 'not s["chart"]["replay"]["active"] and s["chart"]["volume_profile"]["fixed"] is not None and s["chart"]["volume_profile"]["calculated"]' 5

# Log/manual scaling and visible viewport changes recompute the profile.
"$here/action.sh" dev-volume-profile visible
"$here/action.sh" dev-set-log on
"$here/wait.sh" 's["chart"]["log_scale"] and s["chart"]["volume_profile"]["calculated"] and s["chart"]["range"][0] > 0' 5
"$here/click.sh" 600 400
"$here/status.sh" > "$UI_RUN_DIR/vp-before-manual.json"
"$here/scroll.sh" 400 500 down 1 alt
"$here/wait.sh" 'not s["chart"]["auto_scale"] and s["chart"]["price_range"] is not None and s["chart"]["volume_profile"]["calculated"]' 5
sleep 1
"$here/status.sh" > "$UI_RUN_DIR/vp-after-manual.json"
"$here/status.sh" > "$UI_RUN_DIR/vp-visible-before-pan.json"
"$here/drag.sh" 600 500 500 500
sleep 1
"$here/status.sh" > "$UI_RUN_DIR/vp-visible-after-pan.json"
python3 - "$UI_RUN_DIR" <<'PY'
import json
import pathlib
import sys
root = pathlib.Path(sys.argv[1])
load = lambda name: json.loads((root / name).read_text())["chart"]
before = load("vp-before-manual.json")
manual = load("vp-after-manual.json")
assert before["volume_profile"]["row_volumes"] != manual["volume_profile"]["row_volumes"]
pan_before = load("vp-visible-before-pan.json")
pan_after = load("vp-visible-after-pan.json")
assert pan_before["offset"] != pan_after["offset"] or pan_before["visible"] != pan_after["visible"]
assert pan_before["volume_profile"]["row_volumes"] != pan_after["volume_profile"]["row_volumes"]
print("scaling and visible viewport recomputation passed")
PY
"$here/action.sh" dev-set-log off

# Context changes clear anchors but retain the saved preferences.
"$here/action.sh" dev-volume-profile range:100:150
"$here/click.sh" 600 400
"$here/key.sh" 2
"$here/wait.sh" 's["chart"]["timeframe"] == "5Min" and s["chart"]["volume_profile"]["fixed"] is None' 5
"$here/key.sh" 5
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["raw_bars"] >= 240 and s["chart"]["volume_profile"]["fixed"] is None' 10
"$here/action.sh" dev-volume-profile range:100:150
"$here/action.sh" dev-set-extended off
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is None' 5
"$here/action.sh" dev-set-extended on
"$here/action.sh" dev-volume-profile range:100:150
"$here/action.sh" dev-set-market-data tradingview
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is None' 5
"$here/action.sh" dev-set-market-data alpaca
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 15
"$here/action.sh" dev-volume-profile range:100:150
"$here/action.sh" dev-toggle-account
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is None' 5
"$here/action.sh" dev-toggle-account
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is None' 5
"$here/action.sh" dev-volume-profile range:100:150
"$here/action.sh" dev-search AAPL
"$here/action.sh" dev-activate-search
"$here/wait.sh" 's["chart"]["symbol"] == "AAPL" and s["chart"]["volume_profile"]["fixed"] is None' 10
"$here/action.sh" dev-search SPY
"$here/action.sh" dev-activate-search
"$here/wait.sh" 's["chart"]["symbol"] == "SPY" and s["chart"]["raw_bars"] >= 240 and s["chart"]["volume_profile"]["fixed"] is None' 15

# Preferences survive restart; fixed anchors do not.
"$here/action.sh" dev-volume-profile rows:24
"$here/action.sh" dev-volume-profile value-area:80
"$here/action.sh" dev-volume-profile split:off
"$here/action.sh" dev-volume-profile opacity:50
"$here/action.sh" dev-volume-profile width:25
"$here/action.sh" dev-volume-profile range:100:150
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is not None and s["chart"]["volume_profile"]["rows"] == 24 and s["chart"]["volume_profile"]["value_area"] == 80 and not s["chart"]["volume_profile"]["split"] and s["chart"]["volume_profile"]["opacity"] == 50 and s["chart"]["volume_profile"]["width"] == 25' 5
"$here/stop.sh"
"$here/start.sh"
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20
"$here/wait.sh" 's["chart"]["volume_profile"]["enabled"] and s["chart"]["volume_profile"]["range"] == "fixed" and s["chart"]["volume_profile"]["rows"] == 24 and s["chart"]["volume_profile"]["value_area"] == 80 and not s["chart"]["volume_profile"]["split"] and s["chart"]["volume_profile"]["opacity"] == 50 and s["chart"]["volume_profile"]["width"] == 25 and s["chart"]["volume_profile"]["fixed"] is None and not s["chart"]["volume_profile"]["calculated"]' 5
python3 - "$UI_RUN_DIR" <<'PY'
import pathlib
import sys
import tomllib
root = pathlib.Path(sys.argv[1])
with (root / "config" / "alpa" / "ui.toml").open("rb") as stream:
    ui = tomllib.load(stream)
prefs = ui["chart_style"]["volume_profile"]
assert prefs["enabled"] is True
assert prefs["range"] == "fixed"
assert prefs["rows"] == 24
assert prefs["value_area"] == 80
assert prefs["split"] is False
assert prefs["opacity"] == 50
assert prefs["width"] == 25
assert "start" not in prefs and "end" not in prefs
workspace = (root / "config" / "alpa" / "workspace.toml").read_text()
assert "volume_profile" not in workspace
print("preference persistence and session-only anchors passed")
PY

# Restart at a real narrow window size; shot.sh crops only and cannot resize.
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
"$here/action.sh" dev-activate-tab 0
"$here/key.sh" 5
"$here/wait.sh" 's["chart"]["timeframe"] == "1Day" and s["chart"]["raw_bars"] >= 240' 10
"$here/action.sh" dev-volume-profile range:100:150
"$here/wait.sh" 's["chart"]["volume_profile"]["fixed"] is not None and s["chart"]["volume_profile"]["calculated"]' 5
sleep 1
"$here/shot.sh" "$UI_RUN_DIR/volume-profile-narrow.png" 900x600+0+0
"$here/stop.sh"
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
import pathlib
import sys
import tomllib
with pathlib.Path(sys.argv[1]).open("rb") as stream:
    layout = tomllib.load(stream)["layout"]
assert layout["window_width"] == 900, layout
assert layout["window_height"] == 600, layout
print("real 900x600 narrow-layout check passed")
PY

echo "Volume Profile UI smoke test passed."
