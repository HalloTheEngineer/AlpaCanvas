# UI components

AlpaCanvas keeps **one shared component layer** for presentation structure and
composes screens from it. Colour remains owned by `crates/theme`; components own
layout, typography roles, and the shared CSS vocabulary.

```text
crates/theme/            colours, semantic rating palette, presets
apps/alpaca/src/gui/
  components/            shared primitives (this document)
    text.rs              labels, wrapping, section headings
    card.rs              cards, notices, badges, empty states
    forms.rs             fields and settings rows
    button.rs            semantic button tones and action rows
    search.rs            search and text filter fields
    state.rs             loading and empty placeholders
    filters.rs           reflowing filter bars
    list.rs              list containers, rows, headers, empty messages
    table.rs             cells, data grids, and table lists
    tabs.rs              segmented tab and toggle groups
    dialog.rs            dialog bodies, actions, and confirmations
    layout.rs            clearing, responsive flows, metrics, detail grids
  finance.rs             signed values, asset identity, rating badges
  widgets.rs             app-wide behaviour (scroll cycling, switches, rails)
  tables.rs               position/order tables built on components::table
  ai_selector.rs          reusable provider/model component
```

## When to use a component

Use `gui::components` whenever a screen needs a **card, metric tile, notice,
badge, section heading, form row, button, loading/empty state, search field, or
responsive flow**. If two screens shape the same idea with local helpers, that
helper belongs in `components` instead.

Keep screen-specific code where the behaviour is genuinely specific: charts,
watchlists, drawings, and provider selectors keep their own modules.

## Vocabulary

| Rust | CSS | Purpose |
|---|---|---|
| `components::card` / `card_class` | `.ui-card` | Surface container |
| `components::card_with_header` | `.ui-card-title`, `.ui-card-subtitle` | Titled card and body |
| `components::section` | `.ui-section` | Uppercase section heading |
| `components::label` / `wrapped` | screen class | Text, wrapped or not |
| `components::muted` | `.ui-muted` | Secondary text |
| `components::metric_tile(s)` / `metric_flow` | `.ui-metric-*` | Label/value metrics |
| `components::detail_grid` | `.ui-detail-*` | Two-column key/value grid |
| `components::flow` / `flow_append` | `.ui-flow` | Responsive layout |
| `components::notice` | `.ui-notice-*` | Inline message with tone |
| `components::badge` / `set_badge_tone` | `.ui-badge-*` | State pill |
| `components::field` | `.ui-field-label` | Label above a control |
| `components::settings_row` | `.ui-row*` | Title, description, control |
| `components::button` | `.ui-button*` | Text button with a semantic tone |
| `components::icon_button` | `.ui-button-ghost` | Icon control with a tooltip |
| `components::action_row` | `.ui-actions` | Right-aligned dialog actions |
| `components::search_entry` / `text_entry` | `.ui-search`, `.ui-entry` | Search and filter fields |
| `components::StateView` | `.ui-state*` | Loading spinner or static message |
| `components::filter_bar` | `.ui-filter-bar` | Reflowing filter row |
| `components::selectable_list` / `menu_list` | — | Single-select or menu list |
| `components::row` / `header_row` / `message_row` | `.ui-list-header` | List rows and empty messages |
| `components::Cell` / `table_grid` | `.table-heading`, `.monospace` | Formatted table cells and rows |
| `components::table_list` | `.data-table` | Selectable table list |
| `components::segmented` | `.linked`, tab classes | Grouped single-selection tabs |
| `components::clamp` | `.ui-clamp` | Centred content capped at a maximum width |
| `components::disclosure` | `.ui-disclosure*` | Collapsed section with an optional overlay action |
| `components::open_overlay` / `OverlaySpec` | — | Modal window for long read-only text |
| `components::ScoreGauge` | `.ui-gauge*` | −100…+100 score gauge |
| `components::PriceRangeBar` | `.ui-range*` | Low, current, target, and high price bar |
| `components::form_body` / `settings_body` | `.settings-body` | Dialog padding and spacing |
| `components::dialog_title` | `.ui-dialog-title` | Dialog heading |
| `components::dialog_error` | `.ui-row-detail` | Hidden validation label |
| `components::dialog_form_actions` | `.ui-actions` | Cancel/confirm button pair |
| `components::confirm` / `ConfirmSpec` | — | Destructive confirmation dialog |
| `components::empty_state` | `.ui-empty` | Empty pane |
| `components::clear` | — | Remove every child |

`ButtonTone` maps to the theme's own classes: `Primary` →
`suggested-action`, `Danger` → `destructive-action`, `Ghost` → `flat`, and
`Secondary` → the default button. Never recolour a button locally.

`StateView` exposes `loading(caption)` and `message(title, detail)`; attach
`widget()` to the pane or stack that owns it.

Tones (`Tone::Neutral`, `Accent`, `Warning`, `Danger`) map to both badge and
notice classes, so state styling changes in one place.

Spacing follows one scale: **4, 8, 12, 16**. Cards pad 16 and space their
rows 12, card headers gap 8, fields sit 6 below their label, and text buttons
share the `.ui-button-text` shape (30px minimum height, 5/14 padding). Icon
buttons keep the theme's square padding through `.ui-button`. Never add a
per-screen padding value when one of these fits.

Text fields release focus on Escape and on any click outside them; dialogs use
the same rule. Widgets that handle Escape themselves — the asset search overlay,
modal dialogs, popovers — run first, so their Escape still closes them.

`clamp(max)` returns a one-child container. It reports the cap as its natural
width and centres the child, so a page fills up to the cap and the window can
still shrink below it. GTK has no CSS `max-width`, and a `GtkBox` subclass
cannot cap itself because GTK asks the layout manager for sizes rather than the
class `measure` vfunc.

`disclosure(title, hint, body)` returns `root`, `toggle`, and `open`. It starts
collapsed. Set `open.set_visible(true)` and wire it to `open_overlay` when the
body is long enough to need a full window. Never hide primary content this way;
disclosures are for logs, telemetry, and one-time configuration.

Legacy `settings-*` classes are aliases of the `ui-*` rules in `theme.css`.
Screens can migrate incrementally without a visual change.

## Finance presentation

`gui/finance.rs` sits beside the generic layer and owns market meaning:

| Rust | Purpose |
|---|---|
| `ValueTone` / `signed_markup` / `set_signed` | Up/down/flat colouring for prices and returns |
| `AssetIdentity` / `asset_identity` | Logo plus ticker/name block for result rows |
| `rating_badge` / `refresh_rating` / `watch_rating` | Ratings on the theme's semantic palette |

Rules:

- Never build `<span foreground=...>` by hand in a screen; call `set_signed` or
  `signed_markup` so up/down/flat stay consistent.
- A zero change is neutral, not positive.
- Rating colours come from `theme::rating_colors()`; do not pick colours per
  screen.
- Keep domain crates out of `components`; `finance` is the only presentation
  module that knows about `Rating` and money semantics.

Settings search walks the settings tree looking for row markers, so it accepts
**both** vocabularies: `settings-row` and `ui-row` (plus their title and detail
classes), and `settings-section` and `ui-section`. A unit test pins that
contract; keep it when renaming classes.

Dialog windows already install a capture-phase Escape handler. Do **not** add a
second Escape controller to a dialog; use `DialogWindow::set_escape_closes(false)`
only when Escape has a different meaning, as the theme editor does.

`components::confirm` takes a callback returning `bool`: return `false` to keep
the dialog open when saving failed, `true` to close after the action. Use it for
every destructive action instead of hand-built delete dialogs.

## Design tokens

Measurements live in `apps/alpaca/src/style/design.toml`, not in the CSS. The
four groups are `space`, `radius`, `type` and `control`; the CSS files
reference them as `{{group.key}}` and the app resolves every placeholder before
GTK sees the stylesheet.

```css
.watch-panel-header {
    padding: {{space.lg}}px {{space.xl}}px;
    font-size: {{type.small}}px;
    border-radius: {{radius.sm}}px;
}
```

- Tokens are **unscaled logical pixels**. Text and UI scale are applied to the
  resolved CSS afterwards, so a token must never include a scale factor.
- Add a step to `design.toml` when the scale is missing one; do not write a
  literal px for `padding`, `margin`, `font-size`, `border-radius` or
  `min-height`. A literal is how the scale drifts apart again.
- Rust builders read the same table with `style::space(Space::Md)`,
  `style::radius(Radius::Sm)`, `style::control(Control::Row)` and
  `style::type_size(Type::Body)`.
- `alpa style --check` resolves both stylesheets and prints tokens nothing
  references; `alpa style` prints the resolved CSS.
- Save the CSS or `design.toml` while running with `ALPA_DEV_ACTIONS=1` and
  the style is reloaded within a second, without a rebuild. This needs
  `cargo run` (the binary reads the files through `CARGO_MANIFEST_DIR`);
  installed builds keep their embedded copy.
- Layout stays in Rust. The token file styles widgets; it does not describe a
  widget tree, and it is deliberately not user-editable at runtime.

## Rules

- **Do not** hard-code colours in components; use theme CSS classes.
- **Do not** add a second card or metric implementation in a screen module.
- Wrapping text must request a small width (`components::wrapped` does this) so
  panes can shrink instead of forcing horizontal scrolling.
- Keep components stateless. Screen state stays in the owning panel.
- New shared visual roles belong in `theme.css` under the shared component
  block, not in screen sections, and their measurements come from
  `design.toml` tokens.
- Build data rows from `Cell` and `table_grid`; do not hand-format a grid in a
  screen. Column definitions stay with the screen that owns the data.
- Money and ratings go through `gui::finance`; generic components stay
  domain-free.
- Use `segmented` for toggle groups. It groups every button after the first, so
  a second local grouping loop is a bug waiting to happen.

## Verification

```bash
scripts/check-fast.sh
tools/ui/research-smoke.sh     # cards, metrics, badges, filters, lists, timeline
tools/ui/overview-smoke.sh     # cards, metric flows, picker lists, detail grids
tools/ui/ai-settings-smoke.sh  # settings rows, fields, buttons, search
tools/ui/watchlist-sort-smoke.sh
tools/ui/asset-search-smoke.sh
tools/ui/chart-styles-smoke.sh  # timeframe, view, and range toggles
tools/ui/layout-smoke.sh       # workspace tabs and table pane layout
tools/ui/asset-search-smoke.sh # identity rows and result selection
```

The GTK suites capture wide and narrow layouts, so component changes are checked
against both themes' tokens and real window sizes.

To check Settings search after touching rows or classes:

```bash
tools/ui/start.sh --reset
tools/ui/action.sh dev-open-settings
tools/ui/action.sh dev-settings-page appearance
tools/ui/action.sh dev-settings-search "base URL"
tools/ui/action.sh dev-settings-search-activate
tools/ui/status.sh   # settings.search.indexed > 0, page switched to ai
```

## Migration status

- **Wave 1 (done).** Buttons, loading/empty states, search fields, Settings
  row/section delegation, shared-caption indexing, Research and AI Settings
  canaries.
- **Wave 2 (done).** Shared dialog bodies, validation labels, action pairs,
  destructive confirmations, list containers and rows, filter bars, Settings
  navigation, Research history/evidence filters, Overview picker, theme,
  indicator, alerts, keybind, watchlist, and heatmap dialogs.
- **Wave 3 (done).** Table cells/grids/lists for positions, orders, and
  Screener; segmented controls for Overview pages, table tabs, chart
  timeframes, ranges, and view mode; News list rows and empty states.
- **Wave 4 (done).** Finance presentation: signed value colouring, asset
  identity rows, and shared rating badges. `ResponsiveSplit` is deliberately
  **not** extracted yet: Research is still the only screen with breakpoint
  behaviour (wide horizontal panes, narrow vertical panes, history expansion,
  and pane positions), so a component would expose configuration without a
  second consumer. Revisit if the News split or workspace layout gains the same
  behaviour.
