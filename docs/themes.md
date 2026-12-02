# Themes

AlpaCanvas ships with three built-in palettes, twelve community presets, and a
custom theme editor. A theme applies immediately to GTK widgets and to the
custom-drawn chart, equity, table, and watchlist surfaces.

![AlpaCanvas with the Catppuccin Mocha preset](themes.png)

## Choosing a theme

Open **Settings → Appearance → Theme** and pick an entry. The selection is
written to `ui.toml` as `theme = "<id>"` and restored on the next launch.

| ID | Palette |
|---|---|
| `dark` | Built-in dark |
| `light` | Built-in light |
| `high-contrast` | Built-in high contrast |
| `catppuccin-mocha` | Catppuccin Mocha |
| `catppuccin-macchiato` | Catppuccin Macchiato |
| `catppuccin-frappe` | Catppuccin Frappé |
| `catppuccin-latte` | Catppuccin Latte |
| `atom-one-dark` | Atom One Dark |
| `atom-one-light` | Atom One Light |
| `nord` | Nord |
| `dracula` | Dracula |
| `tokyo-night` | Tokyo Night |
| `solarized-dark` | Solarized Dark |
| `solarized-light` | Solarized Light |
| `gruvbox-dark` | Gruvbox Dark |

Light palettes also switch GTK's preferred appearance, so native menus,
scrollbars, file choosers, and dialogs follow the canvas instead of staying
dark.

## Custom themes

**New custom…** copies the active theme into the editor. **Edit** reopens the
active custom theme. Both open a dialog with every semantic token grouped by
purpose, a color button and hex value for each token, and per-token reset
buttons.

- Changes preview live on the chart and widgets.
- **Save theme** validates the name and writes the palette.
- **Cancel**, Escape, and closing the window restore the previous theme.
- **Reset all** restores the colors the editor started from.

Custom themes are stored as TOML under the config directory, usually:

```text
~/.config/alpa/themes/<slug>.toml
```

The file name is a lowercase slug of the theme name. A saved theme gets the ID
`custom:<slug>`, which is what `ui.toml` records.

![Theme editor](theme-editor.png)

### File format

```toml
name = "My Theme"
author = "optional"

[colors]
bg = "#101820"
panel = "#18222e"
text = "#e6edf3"
accent = "#22d3ee"
up = "#34d399"
down = "#f87171"
```

A file may define any subset of tokens. Missing tokens inherit the built-in
dark palette. Unknown token names are rejected instead of being ignored, so a
typo cannot silently produce a half-applied theme.

### Import and export

**Import…** reads a TOML file, validates every color and token name, and saves
it under the themes directory. Importing a theme with an existing slug
overwrites that file. **Export…** writes the active theme with all 41 tokens
filled in, which makes it a complete starting point for hand editing.

## Tokens

### Surfaces & borders

| Token | Meaning |
|---|---|
| `bg` | Background |
| `panel` | Panel |
| `panel2` | Panel alternate |
| `panel_pressed` | Pressed panel |
| `surface_hover` | Hover surface |
| `row_selected` | Selected row |
| `border` | Border |
| `border_strong` | Strong border |
| `border_hover` | Hover border |

### Text & accents

| Token | Meaning |
|---|---|
| `text` | Text |
| `muted` | Muted text |
| `accent` | Accent |
| `accent_bright` | Bright accent |
| `on_accent` | Text on accent |

### Market & UI

| Token | Meaning |
|---|---|
| `up` | Up / positive |
| `down` | Down / negative |
| `warning` | Warning |
| `danger` | Danger |
| `danger_bg` | Danger background |
| `danger_strong` | Danger strong |
| `danger_text` | Danger text |
| `order_filled` | Filled order |
| `order_canceled` | Canceled order |

### Chart

| Token | Meaning |
|---|---|
| `chart_grid` | Chart grid |
| `crosshair` | Crosshair |
| `benchmark` | Benchmark line |
| `session_pre` | Pre-market session |
| `session_post` | After-hours session |

### Drawings

| Token | Meaning |
|---|---|
| `drawing_horizontal` | Horizontal drawing |
| `drawing_trend` | Trend drawing |
| `drawing_rectangle` | Rectangle drawing |
| `drawing_fibonacci` | Fibonacci drawing |
| `drawing_selected` | Selected drawing |

### Series

| Token | Meaning |
|---|---|
| `series_1` | Series 1 |
| `series_2` | Series 2 |
| `series_3` | Series 3 |
| `series_4` | Series 4 |
| `series_5` | Series 5 |
| `series_6` | Series 6 |
| `series_7` | Series 7 |
| `series_8` | Series 8 |

Series colors are assigned by watchlist and rail order. Saved drawing colors
stay fixed; the default color for new drawings follows the active theme.

## Validation and fallback

- Colors must be `#rgb` or `#rrggbb`. Named colors, CSS functions, and other
  text are rejected.
- Only the 41 known token names are accepted.
- Theme files are parsed as TOML and rendered through generated
  `@define-color` declarations; file contents are never injected as raw CSS.
- An invalid custom file is skipped when listing themes. If the selected theme
  cannot be loaded, AlpaCanvas falls back to the built-in dark palette.
- Saving requires a non-empty name with at least one letter or number.
