#!/usr/bin/env bash
# Verify shared wheel scrolling with real GTK input and offline data.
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
"$here/start.sh" --reset >/dev/null
"$here/wait.sh" 's["chart"]["raw_bars"] >= 240' 20 >/dev/null
python3 - "$here" "$UI_RUN_DIR" <<'PY'
import json
import math
import os
import re
import subprocess
import sys
import time
from pathlib import Path
from Xlib import X, XK, display as xdisplay
from Xlib.ext import xtest

here = Path(sys.argv[1])
run_dir = Path(sys.argv[2])
config = run_dir / "config" / "alpa" / "ui.toml"
status_file = run_dir / "scroll-motion-status.json"
display = xdisplay.Display(os.environ["DISPLAY"])


def script(name, *args):
    subprocess.run([str(here / name), *map(str, args)], check=True, stdout=subprocess.DEVNULL)


def action(name, value=None):
    args = [name] if value is None else [name, value]
    script("action.sh", *args)


def status():
    action("dev-status", status_file)
    return json.loads(status_file.read_text())


def wait_for(predicate, timeout=20):
    deadline = time.monotonic() + timeout
    last = None
    while time.monotonic() < deadline:
        last = status()
        if predicate(last):
            return last
        time.sleep(0.05)
    raise AssertionError(f"condition timed out; last status: {last}")


def probe(state, name, axis="vertical"):
    candidates = [p for p in state["scroll_motion"] if p["name"] == name and p["mapped"]]
    assert candidates, (name, state["scroll_motion"])
    return max(candidates, key=lambda p: p[axis]["maximum"])


def point(rect):
    return int(rect["x"] + rect["width"] / 2), int(rect["y"] + rect["height"] / 2)


def intersection_point(*rects):
    left = max(r["x"] for r in rects)
    top = max(r["y"] for r in rects)
    right = min(r["x"] + r["width"] for r in rects)
    bottom = min(r["y"] + r["height"] for r in rects)
    assert right > left and bottom > top, rects
    return int((left + right) / 2), int((top + bottom) / 2)


def motion(x, y):
    xtest.fake_input(display, X.MotionNotify, x=x, y=y)
    display.sync()
    time.sleep(0.12)


def wheel(x, y, button=5, count=1, delay=0.018, shift=False):
    motion(x, y)
    shift_code = display.keysym_to_keycode(XK.string_to_keysym("Shift_L"))
    if shift:
        xtest.fake_input(display, X.KeyPress, shift_code)
        display.sync()
    try:
        for _ in range(count):
            xtest.fake_input(display, X.ButtonPress, button)
            xtest.fake_input(display, X.ButtonRelease, button)
            display.sync()
            time.sleep(delay)
    finally:
        if shift:
            xtest.fake_input(display, X.KeyRelease, shift_code)
            display.sync()


def key(name):
    code = display.keysym_to_keycode(XK.string_to_keysym(name))
    xtest.fake_input(display, X.KeyPress, code)
    xtest.fake_input(display, X.KeyRelease, code)
    display.sync()


def close_enough(actual, expected, tolerance=0.25):
    assert abs(actual - expected) <= tolerance, (actual, expected)


def check_wheel(name, axis="vertical", button=5):
    before = probe(status(), name, axis)[axis]
    assert before["maximum"] > before["value"] + 1, before
    rect = probe(status(), name, axis)["rect"]
    x, y = point(rect)
    wheel(x, y, button)
    time.sleep(0.02)
    early = probe(status(), name, axis)[axis]
    step = before["page_size"] ** (2.0 / 3.0)
    direction = 1 if button in (5, 7) else -1
    base = before["target"] if before["active"] else before["value"]
    expected = min(before["maximum"], max(before["lower"], base + direction * step))
    close_enough(early["target"], expected)
    assert early["active"] and early["value"] < early["target"], early
    time.sleep(0.5)
    settled = probe(status(), name, axis)[axis]
    assert not settled["active"], settled
    close_enough(settled["value"], expected)
    close_enough(settled["target"], expected)
    return settled


def reset_search():
    action("dev-clear-search")
    action("dev-search", "a")
    wait_for(lambda s: s["asset_search"]["hits"] > 8, 10)
    time.sleep(0.12)


action("dev-set-market-data", "alpaca")
action("dev-search", "a")
wait_for(lambda s: s["asset_search"]["hits"] > 8, 10)
check_wheel("asset-search-results")
print("search wheel: intermediate frame and native final step passed")

before = probe(status(), "asset-search-results")["vertical"]["value"]
rect = probe(status(), "asset-search-results")["rect"]
x, y = point(rect)
wheel(x, y, 5, delay=0.01)
wheel(x, y, 4, delay=0.01)
time.sleep(0.5)
after = probe(status(), "asset-search-results")["vertical"]
close_enough(after["value"], before)
close_enough(after["target"], before)
print("reverse wheel accumulation passed")

reset_search()
rect = probe(status(), "asset-search-results")["rect"]
x, y = point(rect)
wheel(x, y, 5, delay=0.01)
key("Up")
time.sleep(0.15)
state = status()
assert state["asset_search"]["selected_index"] == state["asset_search"]["hits"] - 1, state["asset_search"]
interrupted = probe(state, "asset-search-results")["vertical"]
assert not interrupted["active"], interrupted
time.sleep(0.25)
close_enough(probe(status(), "asset-search-results")["vertical"]["value"], interrupted["value"], 0.01)
print("programmatic scroll-to-row interruption passed")

reset_search()
rect = probe(status(), "asset-search-results")["rect"]
x, y = point(rect)
wheel(x, y, 5, delay=0.01)
time.sleep(0.02)
action("dev-set-scroll-motion", "off")
off = probe(status(), "asset-search-results")["vertical"]
assert not off["active"], off
close_enough(off["target"], off["value"], 0.01)
time.sleep(0.25)
close_enough(probe(status(), "asset-search-results")["vertical"]["value"], off["value"], 0.01)
wheel(x, y, 5)
time.sleep(0.08)
native = probe(status(), "asset-search-results")["vertical"]
assert not native["active"] and native["value"] > off["value"], native
action("dev-set-scroll-motion", "on")
print("Motion preference cancellation and native fallback passed")

reset_search()
rect = probe(status(), "asset-search-results")["rect"]
x, y = point(rect)
wheel(x, y, 5, delay=0.01)
time.sleep(0.02)
action("dev-set-gtk-animations", "off")
reduced = probe(status(), "asset-search-results")["vertical"]
assert not reduced["active"], reduced
wheel(x, y, 5)
time.sleep(0.08)
reduced_native = probe(status(), "asset-search-results")["vertical"]
assert not reduced_native["active"] and reduced_native["value"] > reduced["value"], reduced_native
action("dev-set-gtk-animations", "on")
print("GTK reduced-motion cancellation and native fallback passed")

key("Escape")
wait_for(lambda s: not s["asset_search"]["visible"], 5)
action("dev-open-settings")
action("dev-settings-page", "appearance")
wait_for(lambda s: s["settings"]["open"], 5)
time.sleep(0.25)
check_wheel("settings-page")
action("dev-close-settings")
print("Settings dialog scrolling passed")

script("stop.sh")
text = config.read_text()
symbols = ["SPY", "QQQ", "AAPL", "MSFT", "NVDA", "TSLA", "AMD", "META", "AMZN", "GOOG", "GOOGL", "NFLX", "AVGO", "ORCL", "CRM", "ADBE", "COST", "WMT", "JPM", "V", "DIS", "BA", "XOM", "CVX"]
lines = text.splitlines()
for index, line in enumerate(lines):
    if line.startswith("symbols = "):
        lines[index] = "symbols = " + json.dumps(symbols)
        break
else:
    raise AssertionError("watchlist symbols fixture not found")
text = "\n".join(lines) + "\n"
for key_name, value in (("watch_open", "true"), ("table_open", "true"), ("watch_scroll", "0"), ("window_width", "900"), ("window_height", "500"), ("ui_scale", "100"), ("screener_provider", '"local"')):
    text, count = re.subn(rf'(?m)^{key_name} = .*$', f"{key_name} = {value}", text, count=1)
    assert count == 1, (key_name, count)
config.write_text(text)
script("start.sh")
display = xdisplay.Display(os.environ["DISPLAY"])
wait_for(lambda s: s["chart"]["raw_bars"] >= 240 and len(s["watch_sort"]["lists"]["0"]["rows"]) >= 20, 20)
time.sleep(0.3)
check_wheel("watchlist")
print("watchlist scrolling passed")

action("dev-open-screener")
wait_for(lambda s: s["active_title"] == "Screener", 10)
wait_for(lambda s: any(p["name"] == "table-vertical" and p["mapped"] and p["vertical"]["maximum"] > 0 for p in s["scroll_motion"]), 30)
time.sleep(0.2)
state = status()
parent = probe(state, "screener-page")
child = probe(state, "table-vertical")
outer = probe(state, "table-horizontal", "horizontal")
assert parent["vertical"]["maximum"] > 0, parent
assert child["vertical"]["maximum"] > 0, child
assert outer["horizontal"]["maximum"] > 0, outer
px, py = point(parent["rect"])
wheel(px, py, 5, count=2)
time.sleep(0.55)
state = status()
parent = probe(state, "screener-page")
child = probe(state, "table-vertical")
outer = probe(state, "table-horizontal", "horizontal")
x, y = intersection_point(parent["rect"], child["rect"], outer["rect"])
parent_before = parent["vertical"]["value"]
child_before = child["vertical"]["target"]
wheel(x, y, 5)
time.sleep(0.03)
state = status()
assert probe(state, "table-vertical")["vertical"]["target"] > child_before
close_enough(probe(state, "screener-page")["vertical"]["value"], parent_before, 0.01)
print("nested child priority passed")

for _ in range(40):
    state = status()
    child = probe(state, "table-vertical")
    current = child["vertical"]
    if not current["active"] and abs(current["value"] - current["maximum"]) < 0.01:
        break
    remaining = current["maximum"] - current["target"]
    step = current["page_size"] ** (2.0 / 3.0)
    count = max(1, min(30, math.ceil(remaining / step))) if remaining > 0.01 else 0
    if count:
        wheel(x, y, 5, count=count, delay=0.008)
    time.sleep(0.3)
else:
    raise AssertionError("nested child did not reach its limit")
state = status()
child = probe(state, "table-vertical")
parent = probe(state, "screener-page")
assert abs(child["vertical"]["value"] - child["vertical"]["maximum"]) < 0.01, child
parent_before = parent["vertical"]["target"]
wheel(x, y, 5)
time.sleep(0.04)
state = status()
assert probe(state, "screener-page")["vertical"]["target"] > parent_before, state["scroll_motion"]
close_enough(probe(state, "table-vertical")["vertical"]["value"], child["vertical"]["maximum"], 0.01)
time.sleep(0.4)
print("nested boundary propagation passed")

state = status()
parent = probe(state, "screener-page")
child = probe(state, "table-vertical")
outer = probe(state, "table-horizontal", "horizontal")
x, y = intersection_point(parent["rect"], child["rect"], outer["rect"])
horizontal_before = outer["horizontal"]["target"]
vertical_before = child["vertical"]["value"]
wheel(x, y, 7)
time.sleep(0.03)
state = status()
assert probe(state, "table-horizontal", "horizontal")["horizontal"]["target"] > horizontal_before
close_enough(probe(state, "table-vertical")["vertical"]["value"], vertical_before, 0.01)
time.sleep(0.4)
horizontal_before = probe(state, "table-horizontal", "horizontal")["horizontal"]["target"]
wheel(x, y, 5, shift=True)
time.sleep(0.03)
state = status()
assert probe(state, "table-horizontal", "horizontal")["horizontal"]["target"] > horizontal_before
close_enough(probe(state, "table-vertical")["vertical"]["value"], vertical_before, 0.01)
print("horizontal and Shift+wheel routing passed")
print("shared scroll-motion smoke test passed")
PY
