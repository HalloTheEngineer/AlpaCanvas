#!/usr/bin/env bash
# Type text into the focused widget. Usage: tools/ui/type.sh "text"
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

text="${1:?usage: type.sh text}"

python3 - "$DISPLAY" "$text" <<'PY'
import sys
import time

from Xlib import X, XK, display
from Xlib.ext import xtest

screen, text = sys.argv[1], sys.argv[2]
d = display.Display(screen)
shift = d.keysym_to_keycode(XK.XK_Shift_L)

for character in text:
    keysym = XK.string_to_keysym(character if character != " " else "space")
    if keysym == 0:
        continue
    upper = character.isupper()
    code = d.keysym_to_keycode(keysym if not upper else XK.string_to_keysym(character.lower()))
    if upper:
        xtest.fake_input(d, X.KeyPress, shift)
    xtest.fake_input(d, X.KeyPress, code)
    d.sync()
    xtest.fake_input(d, X.KeyRelease, code)
    d.sync()
    if upper:
        xtest.fake_input(d, X.KeyRelease, shift)
    d.sync()
    time.sleep(0.03)
PY
