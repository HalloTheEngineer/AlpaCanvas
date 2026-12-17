#!/usr/bin/env bash
# Click at screen coordinates. Usage: tools/ui/click.sh x y [button]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x="${1:?usage: click.sh x y [button]}"
y="${2:?usage: click.sh x y [button]}"
button="${3:-1}"

python3 - "$DISPLAY" "$x" "$y" "$button" <<'PY'
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, x, y, button = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4])
d = display.Display(screen)
xtest.fake_input(d, X.MotionNotify, x=x, y=y)
d.sync()
time.sleep(0.15)
xtest.fake_input(d, X.ButtonPress, button)
d.sync()
time.sleep(0.03)
xtest.fake_input(d, X.ButtonRelease, button)
d.sync()
PY
