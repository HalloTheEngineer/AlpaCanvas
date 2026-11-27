# Packaging

## Local install

```bash
cargo build --release
packaging/install-local.sh
```

Installs `alpa`, the desktop entry, the AppStream metadata, and the scalable
icon under `$PREFIX` (default `~/.local`). Make sure `~/.local/bin` is on
`PATH`.

Bare `alpa` opens the dashboard when a display is available; `alpa gui` is the
explicit form, and `alpa --help` lists the CLI commands.

## Release tarball

GitHub Releases are the supported distribution. The release workflow builds
`alpacanvas-<version>-x86_64-linux.tar.gz` plus a `.sha256` file. The tarball
contains `alpa`, the desktop files, the icon, README, LICENSE, CHANGELOG,
docs, and `install.sh`, which is `packaging/install-tarball.sh` copied to the
archive root.

## Flatpak

```bash
flatpak-builder --user --install --force-clean build-dir \
    packaging/markets.alphacanvas.AlpaCanvas.yml
```

The manifest is optional and intended for local experimentation. Flathub
publishing is not planned. It currently enables network access during the
build so Cargo can fetch crates; a self-contained build would need vendored
sources.

Inside Flatpak the app detects `FLATPAK_ID` and reads the host
`~/.config/alpa` instead of the sandbox config directory, so profiles are
shared with the alpa CLI. OAuth client credentials are not inherited from the
host shell; set them at build time or with `flatpak override --env=...` (see
`docs/oauth.md`). Together with `--talk-name=org.freedesktop.secrets`, profiles
created with `alpa login` are visible to the Flatpak.

Running `flatpak run markets.alphacanvas.AlpaCanvas` with no arguments opens the
dashboard, because bare `alpa` defaults to the GUI when a display is available.

The manifest has not been built in this workspace because `flatpak-builder` is
not installed here; validate it with `flatpak-builder --show-manifest` before
relying on it.
