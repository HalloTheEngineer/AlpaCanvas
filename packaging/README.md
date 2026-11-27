# Packaging

## Local install

```bash
cargo build --release
packaging/install-local.sh
```

Installs `alpa`, the `alpa-canvas` launcher, the desktop entry, the AppStream
metadata, and the scalable icon under `$PREFIX` (default `~/.local`).
Make sure `~/.local/bin` is on `PATH`.

## Flatpak

```bash
flatpak-builder --user --install --force-clean build-dir \
    packaging/markets.alphacanvas.AlpaCanvas.yml
```

The manifest currently enables network access during the build so Cargo can
fetch crates. Flathub does not allow that. To submit to Flathub, vendor the
dependencies first:

```bash
python3 flatpak-cargo-generator.py Cargo.lock -o packaging/cargo-sources.json
```

The metainfo homepage is a placeholder; update it before publishing.

Then add `packaging/cargo-sources.json` to the module's `sources` and remove
the `build-args: [--share=network]` block.

The `alpa-canvas` launcher sets `ALPA_CONFIG_DIR` inside Flatpak so the
sandboxed app reads the host `~/.config/alpa`. OAuth client credentials are not
inherited from the host shell; set them at build time or with
`flatpak override --env=...` (see `docs/oauth.md`). Together with
`--talk-name=org.freedesktop.secrets`, profiles created with `alpa login` are
visible to the Flatpak.

The manifest has not been built in this workspace because `flatpak-builder` is
not installed here; validate it with `flatpak-builder --show-manifest` before
publishing.
