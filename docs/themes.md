# Themes

AlpaCanvas ships with three built-in palettes, thirteen extra presets, and a
custom theme editor. A theme applies immediately to GTK widgets and to the
custom-drawn chart, equity, table, and watchlist surfaces. Chart colors go
beyond the UI palette: candle bodies, borders, wicks, volume, and the plot
surface have their own tokens, and any color may carry transparency.

![AlpaCanvas with the Catppuccin Mocha preset](themes.png)

Themes and looks are independent. Settings **Appearance → Layout** selects the
window shell, and **Appearance → Theme** picks the palette. Choosing the
`tradingview` look switches to the `tradingview` preset once; afterwards you can
apply any theme without changing the layout. See [`looks.md`](looks.md).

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
| `tradingview` | TradingView dark |

Light palettes also switch GTK's preferred appearance, so native menus,
scrollbars, file choosers, and dialogs follow the canvas instead of staying
dark.

## Custom themes

**New custom…** copies the active theme into the editor. **Edit** reopens the
active custom theme. Both open a dialog with every semantic token grouped by
purpose, a color button with an alpha slider, a hex value for each token, and
per-token reset buttons.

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
# Optional: candles, volume, and the plot surface follow up/down/bg/panel
# until they are set explicitly.
candle_up_border = "#0f766e"
chart_grid = "#ffffff26"
volume_up = "#34d39980"
```

Colors accept `#rgb`, `#rrggbb`, and `#rrggbbaa`; the last two digits are
alpha. Transparency is useful for grids, volume, and indicator fills.

A file may define any subset of tokens. Unknown token names are rejected
instead of being ignored, so a typo cannot silently produce a half-applied
theme. Candle bodies, borders, and wicks follow `up` and `down`; `chart_bg`
follows `bg`, `chart_pane` follows `panel`, volume follows the candle colors at
55% alpha, and the drawing palette uses the built-in six colors. Every derived
token can still be overridden explicitly. Tokens the file leaves out inherit
the built-in dark palette.

### Import and export

**Import…** reads a TOML file, validates every color and token name, and saves
it under the themes directory. Importing a theme with an existing slug
overwrites that file. **Export…** writes the active theme with all 57 tokens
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

### Chart surfaces

| Token | Meaning |
|---|---|
| `chart_bg` | Area behind the chart pane |
| `chart_pane` | Plot and pane background |
| `chart_grid` | Chart grid |
| `crosshair` | Crosshair |
| `benchmark` | Benchmark line |
| `session_pre` | Pre-market session |
| `session_post` | After-hours session |

### Candles & volume

| Token | Meaning |
|---|---|
| `candle_up_body` | Up candle body |
| `candle_up_border` | Up candle border |
| `candle_up_wick` | Up candle wick |
| `candle_down_body` | Down candle body |
| `candle_down_border` | Down candle border |
| `candle_down_wick` | Down candle wick |
| `volume_up` | Up volume |
| `volume_down` | Down volume |

Borders are skipped when a candle body is narrower than three pixels, so a
zoomed-out chart shows clean fills. Pre- and post-market candles are dimmed to
45% of their token alpha.

### Drawings

| Token | Meaning |
|---|---|
| `drawing_horizontal` | Horizontal drawing |
| `drawing_trend` | Trend drawing |
| `drawing_rectangle` | Rectangle drawing |
| `drawing_fibonacci` | Fibonacci drawing |
| `drawing_selected` | Selected drawing |
| `drawing_palette_1` … `_6` | Palette for new drawings |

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

Series colors are assigned by watchlist and rail order. Drawing colors are
saved as palette indices, so a saved drawing follows the active theme instead
of keeping a fixed hex value.

## Validation and fallback

- Colors must be `#rgb`, `#rrggbb`, or `#rrggbbaa`. Named colors, CSS
  functions, and other text are rejected.
- Only the 57 known token names are accepted.
- Theme files are parsed as TOML and rendered through generated
  `@define-color` declarations; file contents are never injected as raw CSS.
- An invalid custom file is skipped when listing themes. If the selected theme
  cannot be loaded, AlpaCanvas falls back to the built-in dark palette.
- Saving requires a non-empty name with at least one letter or number.
