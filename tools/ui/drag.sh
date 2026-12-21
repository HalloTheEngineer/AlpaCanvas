#!/usr/bin/env bash
# Drag between screen coordinates. Usage: tools/ui/drag.sh x1 y1 x2 y2 [button]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

x1="${1:?usage: drag.sh x1 y1 x2 y2 [button]}"
y1="${2:?usage: drag.sh x1 y1 x2 y2 [button]}"
x2="${3:?usage: drag.sh x1 y1 x2 y2 [button]}"
y2="${4:?usage: drag.sh x1 y1 x2 y2 [button]}"
button="${5:-1}"

python3 - "$DISPLAY" "$x1" "$y1" "$x2" "$y2" "$button" <<'PY'
import sys
import time

from Xlib import X, display
from Xlib.ext import xtest

screen, x1, y1, x2, y2, button = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6])
d = display.Display(screen)
xtest.fake_input(d, X.MotionNotify, x=x1, y=y1)
d.sync()
time.sleep(0.15)
xtest.fake_input(d, X.ButtonPress, button)
d.sync()
time.sleep(0.05)
for step in range(1, 13):
    x = round(x1 + (x2 - x1) * step / 12)
    y = round(y1 + (y2 - y1) * step / 12)
    xtest.fake_input(d, X.MotionNotify, x=x, y=y)
    d.sync()
    time.sleep(0.025)
xtest.fake_input(d, X.ButtonRelease, button)
d.sync()
PY
