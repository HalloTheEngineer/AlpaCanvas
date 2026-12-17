#!/usr/bin/env bash
# Capture the current screen. Usage: tools/ui/shot.sh out.png [WxH+X+Y]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

out="${1:?usage: shot.sh out.png [crop]}"
crop="${2:-}"

if [ -n "$crop" ]; then
  import -window root png:- | magick - -crop "$crop" +repage "$out"
else
  import -window root "$out"
fi
