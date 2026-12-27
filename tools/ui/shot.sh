#!/usr/bin/env bash
# Capture the current screen. Usage: tools/ui/shot.sh out.png [WxH+X+Y]
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
source "$here/env.sh"

out="${1:?usage: shot.sh out.png [crop]}"
crop="${2:-}"

# ImageMagick 7 ships `magick`; version 6, which Ubuntu still packages, uses
# `convert` for the same job.
if command -v magick >/dev/null 2>&1; then
  transform=magick
else
  transform=convert
fi

if [ -n "$crop" ]; then
  import -window root png:- | "$transform" - -crop "$crop" +repage "$out"
else
  import -window root "$out"
fi
