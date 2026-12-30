# AlpaCanvas agent notes

Rust workspace with a GTK4 desktop app and a headless CLI. The app is read-only
by construction: never add order-submission code.

## Commands

```bash
scripts/check-fast.sh              # fmt, cargo check, headless check, tests, file sizes
scripts/test.sh -p alpa-domain news # targeted tests (uses nextest when installed)
scripts/check.sh                   # full gate: clippy, tests, docs, AppStream, 800-line limit
cargo build -p alpa                # GUI binary at target/debug/alpa
```

The workspace builds with `lld` (see `.cargo/config.toml`). Install it if
linking fails: `sudo apt install lld`.

## UI verification

Use the harness instead of by-hand Xvfb setup:

```bash
tools/ui/start.sh --reset
tools/ui/action.sh dev-open-news
tools/ui/status.sh                 # JSON snapshot: tabs, fonts, news reader mode
tools/ui/shot.sh /tmp/shot.png 1200x760+0+0
tools/ui/stop.sh
tools/ui/smoke.sh                  # offline end-to-end news + font check
```

Developer actions are registered only with `ALPA_DEV_ACTIONS=1`, which the
harness sets. See `docs/dev-actions.md` and `tools/ui/README.md`.

## Layout

- `crates/domain` — shared models, news merge rules, article body blocks
- `crates/alpaca`, `crates/tradingview`, `crates/feeds`, `crates/finnhub` — providers
- `crates/chart`, `crates/indicators`, `crates/pine`, `crates/theme` — rendering
- `apps/alpaca` — CLI and GTK shell; GUI modules are feature-gated under `gui`
- `docs/` — user docs; keep them and screenshots current for UI changes

## Rules

- `cargo fmt`, Clippy with `-D warnings`, and the 800-line per-file limit must pass.
- Keep `cargo check -p alpa --no-default-features` green: WebKit and
  `dom_smoothie` are optional under `gui`.
- Use Conventional Commits. Releases follow the `alpacanvas-release` skill.
- Add or update tests with behavior changes; UI copy changes belong in `docs/`.
- New GUI modules import the names they use. Parent-module glob imports are
  forbidden outside tests; `scripts/check-glob-imports.sh` enforces it against
  the empty `scripts/glob-import-allowlist.txt`.
