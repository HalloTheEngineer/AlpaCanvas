#!/usr/bin/env bash
# Verify shared dropdown styling, keyboard selection, and narrow layouts offline.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export ALPACA_STREAM_URL=ws://127.0.0.1:9
export FINNHUB_API_KEY=""
export UI_NEWS_SOURCES=local
trap '"$here/stop.sh" >/dev/null 2>&1 || true' EXIT

stop_and_wait() {
  # Let the delayed configuration write finish before stopping or restarting.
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

stop_and_wait
"$here/start.sh" --reset >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null

# Static string-model dropdown on the Screener.
"$here/action.sh" dev-open-screener >/dev/null
"$here/wait.sh" 's["screener"]["generation"] >= 1 and s["screener"]["provider"] == "tradingview"' 10 >/dev/null
"$here/click.sh" 140 270
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-provider-dark.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Escape

# Static Settings dropdown, then a model-backed theme dropdown. Keyboard
# Down/Return selects Light and verifies the real notify/persist path.
"$here/action.sh" dev-open-settings >/dev/null
"$here/action.sh" dev-settings-page appearance >/dev/null
sleep 0.3
"$here/click.sh" 865 250
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-settings-dark.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Escape
# Search for the Theme row and open it, so the dropdown sits at a stable place
# instead of depending on how far the Appearance page happens to be scrolled.
"$here/click.sh" 773 78
sleep 0.2
"$here/type.sh" "theme"
sleep 0.5
"$here/click.sh" 640 147
sleep 0.6
"$here/click.sh" 400 207
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-theme-dark.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Down
"$here/key.sh" Return
for _ in $(seq 1 30); do
  if grep -q '^theme = "light"' "$UI_CONFIG/alpa/ui.toml" 2>/dev/null; then
    break
  fi
  sleep 0.1
done
grep -q '^theme = "light"' "$UI_CONFIG/alpa/ui.toml"
"$here/click.sh" 400 207
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-theme-light.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Escape

# Return to the static UI-scale dropdown in Light and select 125% by keyboard.
# The dialog is reopened rather than scrolled, so the search that navigated to
# Theme cannot leave the Appearance controls filtered out.
sleep 0.2
"$here/action.sh" dev-close-settings >/dev/null
sleep 0.4
"$here/action.sh" dev-open-settings >/dev/null
"$here/action.sh" dev-settings-page appearance >/dev/null
sleep 0.4
"$here/click.sh" 865 250
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-settings-light.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Down
"$here/key.sh" Return
"$here/wait.sh" 's["ui_scale"] == 125' 5 >/dev/null
"$here/action.sh" dev-set-ui-scale 100 >/dev/null
"$here/wait.sh" 's["ui_scale"] == 100' 5 >/dev/null
"$here/action.sh" dev-close-settings >/dev/null

# Select Local on the static provider dropdown, also by keyboard.
"$here/action.sh" dev-open-screener >/dev/null
"$here/wait.sh" 's["screener"]["generation"] >= 1 and s["screener"]["provider"] == "tradingview"' 10 >/dev/null
"$here/click.sh" 140 270
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-provider-light.png" 1200x760+0+0 >/dev/null
"$here/key.sh" Down
"$here/key.sh" Return
"$here/wait.sh" 's["screener"]["provider"] == "local"' 10 >/dev/null
"$here/key.sh" Escape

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
"$here/action.sh" dev-open-screener >/dev/null
"$here/wait.sh" 's["screener"]["generation"] >= 1 and s["screener"]["provider"] == "local"' 10 >/dev/null
"$here/click.sh" 140 270
sleep 0.3
"$here/shot.sh" "$UI_RUN_DIR/dropdown-provider-narrow-light.png" 900x600+0+0 >/dev/null
"$here/key.sh" Escape

python3 - "$UI_RUN_DIR" "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
from PIL import Image
import re
import sys
root = Path(sys.argv[1])
expected = {
    "dropdown-provider-dark.png": (1200, 760),
    "dropdown-settings-dark.png": (1200, 760),
    "dropdown-theme-dark.png": (1200, 760),
    "dropdown-theme-light.png": (1200, 760),
    "dropdown-settings-light.png": (1200, 760),
    "dropdown-provider-light.png": (1200, 760),
    "dropdown-provider-narrow-light.png": (900, 600),
}
for name, size in expected.items():
    path = root / name
    assert path.stat().st_size > 10_000, path
    with Image.open(path) as image:
        assert image.size == size, (path, image.size)
        image.verify()

# GTK's native top margin and transparent rounded corners used to paint a
# pure-black band/triangles in Light. Guard the exact popup-edge regions.
for name, box in (
    ("dropdown-theme-light.png", (250, 515, 552, 530)),
    ("dropdown-provider-narrow-light.png", (75, 289, 225, 296)),
):
    with Image.open(root / name) as image:
        data = image.convert("RGB").crop(box).tobytes()
        black = sum(
            data[offset:offset + 3] == bytes((0, 0, 0))
            for offset in range(0, len(data), 3)
        )
        assert black == 0, (name, box, black)

layout = Path(sys.argv[2]).read_text()
assert re.search(r"(?m)^window_width = 900$", layout)
assert re.search(r"(?m)^window_height = 600$", layout)
print("dark/light, static/model-backed, keyboard, and narrow dropdown checks passed")
PY

echo "Dropdown style UI smoke test passed."
