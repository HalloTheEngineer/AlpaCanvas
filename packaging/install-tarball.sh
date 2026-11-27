#!/usr/bin/env bash
set -euo pipefail

PREFIX="${PREFIX:-$HOME/.local}"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

for file in \
    alpa \
    markets.alphacanvas.AlpaCanvas.desktop \
    markets.alphacanvas.AlpaCanvas.metainfo.xml \
    markets.alphacanvas.AlpaCanvas.svg; do
    if [[ ! -f "$ROOT/$file" ]]; then
        echo "missing $file in $ROOT" >&2
        exit 1
    fi
done

install -Dm755 "$ROOT/alpa" "$PREFIX/bin/alpa"
install -Dm644 "$ROOT/markets.alphacanvas.AlpaCanvas.desktop" \
    "$PREFIX/share/applications/markets.alphacanvas.AlpaCanvas.desktop"
install -Dm644 "$ROOT/markets.alphacanvas.AlpaCanvas.metainfo.xml" \
    "$PREFIX/share/metainfo/markets.alphacanvas.AlpaCanvas.metainfo.xml"
install -Dm644 "$ROOT/markets.alphacanvas.AlpaCanvas.svg" \
    "$PREFIX/share/icons/hicolor/scalable/apps/markets.alphacanvas.AlpaCanvas.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database "$PREFIX/share/applications" >/dev/null 2>&1 || true
fi
if command -v gtk-update-icon-cache >/dev/null 2>&1; then
    gtk-update-icon-cache -f -t "$PREFIX/share/icons/hicolor" >/dev/null 2>&1 || true
fi

echo "Installed AlpaCanvas to $PREFIX"
echo "Launch it with: alpa gui"
