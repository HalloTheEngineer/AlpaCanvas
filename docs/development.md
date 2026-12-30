# Development

## Fast loop

```bash
scripts/check-fast.sh
scripts/test.sh -p alpa-domain news
cargo build -p alpa
```

`check-fast` runs formatting, `cargo check` for the workspace and the headless
feature set, the test suite, the 800-line file-size gate, and the glob-import
ratchet. The full release gate is `scripts/check.sh` (Clippy, rustdoc,
AppStream, desktop validation).

### Glob imports

Parent-module glob imports hide which names a file uses, so a rename in the
parent keeps dead imports compiling. New code imports the names it calls.
`scripts/glob-import-allowlist.txt` is empty: the ratchet fails when any GUI
module reintroduces a glob import outside tests, or when a listed file is
cleaned without updating the list.

### Build times

Measured with the dependency graph warm: a clean `cargo check -p alpa` takes
about 14 s, a clean build 27 s, an edit to a leaf module 3 s, and an edit to
`gui/app.rs` 17 s. Central files are the expensive ones, which is why
`AppState` is a composition of stores.

Development builds use `lld` and line-only debug info (see `.cargo/config.toml`
and the `[profile.dev]` table). If linking fails, install `lld`.

`scripts/prune-target.sh` reports the target size; pass `--apply` to run
`cargo clean` when old dependency artifacts have piled up.

## UI harness

The harness boots a private display, session bus, mock Alpaca server, and the
local RSS fixtures, then runs `alpa gui` with an isolated config:

```bash
cargo build -p alpa
tools/ui/start.sh --reset
tools/ui/action.sh dev-open-news
tools/ui/status.sh
tools/ui/stop.sh
```

`tools/ui/status.sh` returns a JSON snapshot with the active tab, tab titles,
font settings, visible news rows, the selected story, and the reader mode
(`empty`, `loading`, `native`, or `webview`). `tools/ui/wait.sh` polls that
snapshot, so checks do not depend on pixel coordinates:

```bash
tools/ui/wait.sh 's["news"]["reader"]["mode"] == "native"' 20
```

`tools/ui/smoke.sh` runs the offline end-to-end check: a local article renders
natively, a too-short page falls back to WebKit, and both font settings persist.
It is also a CI job on `main`. On machines where WebKit's bubblewrap sandbox
cannot create a user namespace, set
`WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1`; the smoke test sets it because it
only loads local fixtures.

Pointer and keyboard helpers (`click.sh`, `drag.sh`, `scroll.sh`, `key.sh`,
`type.sh`, `shot.sh`) are available for manual inspection and documentation
screenshots. Click and scroll helpers accept optional `alt`, `ctrl`, `shift`, or
`super` modifiers. State lives under `$UI_RUN_DIR` (default
`/tmp/opencode/alpacanvas-ui`).

CI runs `tools/ui/research-smoke.sh --quick` for pull requests. It exercises
workspace save recovery, chart-tab restore, cached alert prices, and one
Research run against local fixtures without rewriting screenshots.

## Developer actions

`ALPA_DEV_ACTIONS=1 alpa gui` registers the actions listed in
[`dev-actions.md`](dev-actions.md). News and font workflows can be driven
without synthetic input:

| Action | Parameter | Effect |
|---|---|---|
| `dev-status` | file path | Write the JSON snapshot |
| `dev-open-news` | none | Open or focus the News tab |
| `dev-select-news` | headline fragment or id | Select that story |
| `dev-news-filter` | text | Set the keyword filter |
| `dev-news-scope` | `selected` or `watchlist` | Change scope and refetch |
| `dev-news-provider` | `all`, `alpaca`, `tradingview`, `rss` | Set the provider filter |
| `dev-news-refresh` | none | Refetch headlines |
| `dev-set-font` | preset id | Apply and persist an interface font |
| `dev-set-numeric-font` | numeric id | Apply and persist a numeric font |

## Releases

Follow [`releasing.md`](releasing.md). `scripts/bump-version.sh X.Y.Z`
updates the version, lockfile, changelog scaffold, AppStream entry, release
notes template, and README version strings. `scripts/verify-release.sh X.Y.Z`
downloads the published assets, checks the checksum, tests a clean install, and
optionally installs to `~/.local` with `--install`.
