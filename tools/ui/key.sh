#!/usr/bin/env bash
# Press a key with optional modifiers. Usage: tools/ui/key.sh key [alt|ctrl|shift|super ...]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

key="${1:?usage: key.sh key [alt|ctrl|shift|super ...]}"
shift

python3 - "$DISPLAY" "$key" "$@" <<'PY'
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

screen, key_name = sys.argv[1], sys.argv[2]
modifier_names = sys.argv[3:]
d = display.Display(screen)
names = {"alt": "Alt_L", "ctrl": "Control_L", "shift": "Shift_L", "super": "Super_L"}

def keycode(name):
    keysym = XK.string_to_keysym(names.get(name.lower(), name))
    if not keysym:
        raise SystemExit(f"unknown key or modifier: {name}")
    return d.keysym_to_keycode(keysym)

modifiers = [keycode(name) for name in modifier_names]
key = keycode(key_name)
try:
    for modifier in modifiers:
        xtest.fake_input(d, X.KeyPress, modifier)
        d.sync()
    time.sleep(0.03)
    xtest.fake_input(d, X.KeyPress, key)
    d.sync()
    time.sleep(0.03)
    xtest.fake_input(d, X.KeyRelease, key)
    d.sync()
finally:
    for modifier in reversed(modifiers):
        xtest.fake_input(d, X.KeyRelease, modifier)
        d.sync()
PY
