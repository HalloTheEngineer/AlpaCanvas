#!/usr/bin/env bash
# Click at screen coordinates. Usage: tools/ui/click.sh x y [button] [alt|ctrl|shift|super]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x="${1:?usage: click.sh x y [button]}"
y="${2:?usage: click.sh x y [button]}"
button="${3:-1}"
modifier_name="${4:-}"

python3 - "$DISPLAY" "$x" "$y" "$button" "$modifier_name" <<'PY'
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

screen, x, y, button, modifier_name = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), sys.argv[5]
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
    xtest.fake_input(d, X.ButtonPress, button)
    d.sync()
    time.sleep(0.03)
    xtest.fake_input(d, X.ButtonRelease, button)
    d.sync()
finally:
    if modifier:
        xtest.fake_input(d, X.KeyRelease, modifier)
        d.sync()
PY
