#!/usr/bin/env bash
# Scroll with the wheel. Usage: tools/ui/scroll.sh x y up|down [count] [alt|ctrl|shift|super]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x="${1:?usage: scroll.sh x y up|down [count]}"
y="${2:?usage: scroll.sh x y up|down [count]}"
direction="${3:?usage: scroll.sh x y up|down [count]}"
count="${4:-5}"
modifier="${5:-}"
case "$direction" in
  down) button=5 ;;
  up) button=4 ;;
  *) echo "direction must be up or down" >&2; exit 2 ;;
esac

python3 - "$DISPLAY" "$x" "$y" "$button" "$count" "$modifier" <<'PY'
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

screen, x, y, button, count, modifier_name = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]), sys.argv[6]
d = display.Display(screen)
modifier = None
if modifier_name:
    names = {"alt": "Alt_L", "ctrl": "Control_L", "shift": "Shift_L", "super": "Super_L"}
    keysym = XK.string_to_keysym(names.get(modifier_name, ""))
    if not keysym:
        raise SystemExit("modifier must be alt, ctrl, shift, or super")
    modifier = d.keysym_to_keycode(keysym)
xtest.fake_input(d, X.MotionNotify, x=x, y=y)
d.sync()
time.sleep(0.15)
if modifier:
    xtest.fake_input(d, X.KeyPress, modifier)
    d.sync()
    time.sleep(0.05)
try:
    for _ in range(count):
        xtest.fake_input(d, X.ButtonPress, button)
        d.sync()
        time.sleep(0.02)
        xtest.fake_input(d, X.ButtonRelease, button)
        d.sync()
        time.sleep(0.04)
finally:
    if modifier:
        xtest.fake_input(d, X.KeyRelease, modifier)
        d.sync()
PY
