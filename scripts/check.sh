#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

echo "==> Format"
cargo fmt --all -- --check

echo "==> Clippy"
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy -p alpa --no-default-features --locked -- -D warnings

echo "==> Tests"
cargo test --workspace --all-targets --locked

echo "==> Headless build"
cargo check -p alpa --no-default-features --locked

echo "==> Style tokens"
# Default features, so this leaves the GUI binary the UI smokes expect.
cargo run -q -p alpa --locked -- style --check

echo "==> Documentation"
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

echo "==> Metadata"
desktop-file-validate packaging/markets.alphacanvas.AlpaCanvas.desktop
appstreamcli validate --no-net packaging/markets.alphacanvas.AlpaCanvas.metainfo.xml

echo "==> File sizes"
scripts/check-file-size.sh 800

echo "==> Imports"
scripts/check-glob-imports.sh

echo "All checks passed."
