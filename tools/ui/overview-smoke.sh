#!/usr/bin/env bash
# Offline full-data and responsive checks for the stock overview redesign.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"
export UI_NEWS_SOURCES=local
export FINNHUB_API_KEY=fixture-key
export FINNHUB_BASE_URL=http://127.0.0.1:8770/api/v1
mkdir -p "$UI_RUN_DIR"

python3 "$here/overview-fixture.py" 8770 >"$UI_RUN_DIR/overview-fixture.log" 2>&1 &
fixture_pid=$!
cleanup() {
  "$here/stop.sh" >/dev/null 2>&1 || true
  kill "$fixture_pid" >/dev/null 2>&1 || true
  wait "$fixture_pid" 2>/dev/null || true
}
trap cleanup EXIT

ready=0
for _ in $(seq 1 50); do
  if curl -fsS http://127.0.0.1:8770/health >/dev/null 2>&1; then
    ready=1
    break
  fi
  sleep 0.1
done
if [[ "$ready" != 1 ]]; then
  echo "overview fixture did not start" >&2
  cat "$UI_RUN_DIR/overview-fixture.log" >&2
  exit 1
fi

capture() {
  local name="$1" tab="$2" revision="$3" geometry="$4" expression
  "$here/action.sh" dev-overview-tab "$tab" >/dev/null
  printf -v expression 's["overview"]["tab"] == "%s" and s["overview"]["loaded"] and s["overview"]["revision"] >= %s' "$tab" "$revision"
  UI_WAIT_STATUS_FILE="$UI_RUN_DIR/$name-status.json" "$here/wait.sh" "$expression" 30 >/dev/null
  "$here/shot.sh" "$UI_RUN_DIR/$name-warm.png" "$geometry" >/dev/null
  "$here/shot.sh" "$UI_RUN_DIR/$name.png" "$geometry" >/dev/null
}

"$here/start.sh" --reset >/dev/null
"$here/action.sh" dev-open-overview AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview"' 15 >/dev/null
"$here/action.sh" dev-set-ui-scale 100 >/dev/null
"$here/stop.sh" >/dev/null
python3 - "$UI_CONFIG/alpa/ui.toml" <<'PY'
from pathlib import Path
import re
import sys
path = Path(sys.argv[1])
text = path.read_text()
text, widths = re.subn(r"(?m)^window_width = [0-9]+$", "window_width = 1200", text, count=1)
text, heights = re.subn(r"(?m)^window_height = [0-9]+$", "window_height = 900", text, count=1)
assert widths == heights == 1, (widths, heights)
path.write_text(text)
PY
"$here/start.sh" >/dev/null
"$here/action.sh" dev-open-overview AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview" and s["overview"]["loaded"] and s["overview"]["revision"] >= 1' 30 >/dev/null

capture wide-overview overview 1 1200x900+0+0
capture wide-fundamentals fundamentals 1 1200x900+0+0
capture wide-technicals technicals 1 1200x900+0+0
capture wide-company company 2 1200x900+0+0
"$here/scroll.sh" 600 500 down 6 >/dev/null
"$here/shot.sh" "$UI_RUN_DIR/wide-company-scrolled.png" 1200x900+0+0 >/dev/null
capture wide-news news 3 1200x900+0+0
capture wide-earnings earnings 4 1200x900+0+0

# Check both a live theme switch on the cached Overview and a fresh page so
# the drawn bar and its markup legend cannot drift apart.
"$here/action.sh" dev-set-theme tradingview >/dev/null
capture rating-live-tradingview overview 1 1200x900+0+0
"$here/action.sh" dev-close-overview >/dev/null
"$here/action.sh" dev-open-overview AAPL >/dev/null
capture rating-tradingview overview 1 1200x900+0+0
"$here/action.sh" dev-set-theme dark >/dev/null

"$here/stop.sh" >/dev/null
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
"$here/action.sh" dev-open-overview AAPL >/dev/null
"$here/wait.sh" 's["active_title"] == "AAPL overview" and s["overview"]["loaded"]' 20 >/dev/null
capture narrow-overview overview 1 900x600+0+0
capture narrow-fundamentals fundamentals 1 900x600+0+0
capture narrow-technicals technicals 1 900x600+0+0
capture narrow-company company 2 900x600+0+0
capture narrow-news news 3 900x600+0+0
capture narrow-earnings earnings 4 900x600+0+0
"$here/stop.sh" >/dev/null

python3 - "$UI_RUN_DIR" "$UI_CONFIG/alpa/ui.toml" <<'PY'
import json
from pathlib import Path
import sys
import tomllib
from PIL import Image
run = Path(sys.argv[1])
expected = {
    "wide-overview": ("overview", 1),
    "wide-fundamentals": ("fundamentals", 1),
    "wide-technicals": ("technicals", 1),
    "wide-company": ("company", 2),
    "wide-news": ("news", 3),
    "wide-earnings": ("earnings", 4),
    "rating-live-tradingview": ("overview", 1),
    "rating-tradingview": ("overview", 1),
    "narrow-overview": ("overview", 1),
    "narrow-fundamentals": ("fundamentals", 1),
    "narrow-technicals": ("technicals", 1),
    "narrow-company": ("company", 2),
    "narrow-news": ("news", 3),
    "narrow-earnings": ("earnings", 4),
}
def layout(name):
    state = json.loads((run / f"{name}-status.json").read_text())["overview"]
    result = state["layout"]
    assert result, (name, state)
    viewport = result["viewport"]
    assert viewport and result["content"], (name, result)
    assert result["content_width"] <= viewport["width"] + 1, (name, result)
    assert result["content"]["width"] <= viewport["width"] + 1, (name, result)
    assert result["horizontal_upper"] <= result["horizontal_page_size"] + 1, (name, result)
    for group in ("dashboard", "card_grid"):
        for rect in result[group]:
            assert rect["x"] >= viewport["x"] - 1, (name, group, rect, viewport)
            assert rect["x"] + rect["width"] <= viewport["x"] + viewport["width"] + 1, (
                name, group, rect, viewport
            )
    return result


def stacked(rects):
    assert len(rects) >= 2, rects
    for previous, current in zip(rects, rects[1:]):
        assert abs(current["x"] - rects[0]["x"]) <= 1, rects
        assert current["y"] >= previous["y"] + previous["height"] - 1, rects


def side_by_side(rects):
    assert len(rects) >= 2, rects
    first, second = rects[:2]
    assert abs(first["y"] - second["y"]) <= 1, rects
    assert second["x"] >= first["x"] + first["width"] - 1, rects


def check_rating_pixels(name):
    state = json.loads((run / f"{name}-status.json").read_text())["overview"]
    layout = state["layout"]
    rect = layout["ratings_bar"]
    colors = layout["rating_colors"]
    assert rect and len(colors) == 5, (name, layout)
    counts = (12, 21, 13, 3, 2)
    total = sum(counts)
    offset = 0.0
    with Image.open(run / f"{name}.png") as source:
        image = source.convert("RGB")
        for index, (count, color) in enumerate(zip(counts, colors)):
            fraction = count / total
            x = round(rect["x"] + rect["width"] * (offset + fraction / 2))
            y = round(rect["y"] + rect["height"] / 2)
            expected = tuple(bytes.fromhex(color.lstrip("#")[:6]))
            actual = image.getpixel((x, y))
            assert actual == expected, (name, index, color, actual, expected, rect)
            offset += fraction


def check_rating_legend(name):
    layout = json.loads((run / f"{name}-status.json").read_text())["overview"]["layout"]
    colors = layout["rating_colors"]
    markup = layout["rating_legend_markup"]
    labels = ("Strong buy", "Buy", "Hold", "Sell", "Strong sell")
    counts = (12, 21, 13, 3, 2)
    assert len(markup) == len(colors) == len(labels), (name, layout)
    for index, (item, color, label, count) in enumerate(zip(markup, colors, labels, counts)):
        assert f'foreground="{color}"' in item, (name, index, color, item)
        assert f"{count} {label}" in item, (name, index, item)


layouts = {}
for name, (tab, revision) in expected.items():
    state = json.loads((run / f"{name}-status.json").read_text())["overview"]
    assert state["symbol"] == "AAPL", (name, state)
    assert state["tab"] == tab, (name, state)
    assert state["loaded"], (name, state)
    assert state["revision"] >= revision, (name, state)
    assert (run / f"{name}.png").stat().st_size > 10_000, name
    layouts[name] = layout(name)
side_by_side(layouts["wide-overview"]["dashboard"])
stacked(layouts["narrow-overview"]["dashboard"])
side_by_side(layouts["wide-earnings"]["dashboard"])
stacked(layouts["narrow-earnings"]["dashboard"])
side_by_side(layouts["wide-news"]["card_grid"])
stacked(layouts["narrow-news"]["card_grid"])
for name in ("wide-overview", "rating-live-tradingview", "rating-tradingview"):
    check_rating_pixels(name)
    check_rating_legend(name)
log = (run / "overview-fixture.log").read_text()
for route in [
    "stock/profile2",
    "stock/metric",
    "stock/recommendation",
    "stock/earnings",
    "calendar/earnings",
    "company-news",
    "stock/insider-transactions",
    "stock/peers",
]:
    assert route in log, route
with Path(sys.argv[2]).open("rb") as stream:
    layout = tomllib.load(stream)["layout"]
assert layout["window_width"] == 900, layout
assert layout["window_height"] == 600, layout
print("full-data routes, revisions, responsive geometry, rating colors, and 900x600 restart passed")
PY

echo "Overview UI smoke test passed."
