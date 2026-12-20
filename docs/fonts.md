# Fonts

AlpaCanvas bundles open-source typefaces and uses them for the trading panels.
Nothing is downloaded: the fonts are embedded in the binary, written to the
cache on first launch, and registered with fontconfig before the window is
created, so they are available even on a machine with no desktop fonts
installed.

| Family | Source | License | Used for |
|---|---|---|---|
| Inter | [rsms/inter](https://github.com/rsms/inter) | SIL OFL 1.1 | Interface text, symbol names, headers |
| JetBrains Mono | [JetBrains/JetBrainsMono](https://github.com/JetBrains/JetBrainsMono) | SIL OFL 1.1 | Interface text and numbers |
| IBM Plex Sans | [IBM/plex](https://github.com/IBM/plex) | SIL OFL 1.1 | Interface text |
| Source Sans 3 | [adobe-fonts/source-sans](https://github.com/adobe-fonts/source-sans) | SIL OFL 1.1 | Interface text |
| Geist | [vercel/geist-font](https://github.com/vercel/geist-font) | SIL OFL 1.1 | Interface text |
| IBM Plex Mono | [IBM/plex](https://github.com/IBM/plex) | SIL OFL 1.1 | Numbers and tables |
| Fira Code | [tonsky/FiraCode](https://github.com/tonsky/FiraCode) | SIL OFL 1.1 | Numbers and tables |
| Source Code Pro | [adobe-fonts/source-code-pro](https://github.com/adobe-fonts/source-code-pro) | SIL OFL 1.1 | Numbers and tables |
| Geist Mono | [vercel/geist-font](https://github.com/vercel/geist-font) | SIL OFL 1.1 | Numbers and tables |

Most families ship as variable fonts. IBM Plex Mono is installed as Regular and
SemiBold weights so bold numeric labels stay crisp. The license texts ship in
`apps/alpaca/assets/fonts/` and are included in the source distribution.

## Presets

Open **Settings → Appearance → Font** and pick one. The change applies
immediately; no restart is needed.

| Preset | Interface |
|---|---|
| `system` | The desktop's font stack |
| `inter` (default) | Inter |
| `jetbrainsmono` | JetBrains Mono |
| `ibmplexsans` | IBM Plex Sans |
| `sourcesans3` | Source Sans 3 |
| `geist` | Geist |

The default pairs proportional Inter with monospaced JetBrains Mono. Tabular
figures stay aligned in the watchlist, positions, orders, and chart labels while
the rest of the interface keeps Inter's tighter spacing.

![Font and numeric font settings with live previews](fonts.png)

`system` keeps whatever the theme and desktop resolve, which is useful if you
prefer your distribution's fonts or run with a custom fontconfig setup.

By default, the preset applies to the app window and symbol labels. Enable the
indented **Apply font to all text** toggle beneath **Font** to use the family
across app-owned widgets, dialogs, menus, and native reader text. Numeric text
keeps its independent **Numeric font** setting even while this override is on.

## Numeric font

Prices, percentages, tables, and chart labels have their own setting under
**Settings → Appearance → Numeric font**:

| Value | Family |
|---|---|
| `match` | Follows the interface preset. Inter numbers use tabular figures. |
| `jetbrainsmono` (default) | JetBrains Mono, keeping fixed-width columns. |
| `systemmono` | The system monospace family (DejaVu Sans Mono). |
| `ibmplexmono` | IBM Plex Mono |
| `firacode` | Fira Code |
| `sourcecodepro` | Source Code Pro |
| `geistmono` | Geist Mono |

Choose **Match interface** if you want changing the Font preset to change
numbers too. The default keeps the alignment-first JetBrains Mono look. Both
menus show a live sample in the selected family.

## How the fonts are loaded

GTK4 CSS has no `@font-face` rule, so bundled fonts cannot be referenced from
the stylesheet directly. At startup AlpaCanvas:

1. writes each embedded TTF to
   `$XDG_CACHE_HOME/alpacanvas/fonts/` as
   `{version}-<family-file>.ttf`,
2. registers the file with
   `FcConfigAppFontAddFile` on the process's fontconfig configuration,
3. appends a small font stylesheet after the theme and look stylesheets.

Because registration happens before the `GtkApplication` is created, every
Pango font map in the process sees the families. The stylesheet sets
`font-family` on the window and on the numeric classes; the active preset is
re-applied whenever the theme is reinstalled or the look changes. The optional
app-wide override adds broader interface selectors before the numeric rules, so
numeric families retain precedence.

The cache files are keyed by AlpaCanvas version, so an upgrade writes fresh
copies instead of reusing an older font. They are safe to delete; the next
launch recreates them.

## Storage

The selected preset lives in `ui.toml`:

```toml
font = "inter"
font_apply_all = false
numeric_font = "jetbrainsmono"
```

Accepted interface values are `system`, `inter`, `jetbrainsmono`,
`ibmplexsans`, `sourcesans3`, and `geist`. Accepted numeric values are
`match`, `jetbrainsmono`, `systemmono`, `ibmplexmono`, `firacode`,
`sourcecodepro`, and `geistmono`. Missing or unknown values fall back to
`inter` and `jetbrainsmono`, so existing configurations keep the bundled
fonts and alignment after upgrading.

## Attribution

The **About** panel credits the bundled families and links to the SIL Open
Font License. If you redistribute a modified build, keep the OFL texts with the
bundled font files.
