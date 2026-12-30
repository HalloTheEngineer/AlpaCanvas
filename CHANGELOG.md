# Changelog

## 0.84.0 — 2026-12-30

### Added

- **Design tokens for the interface.** Spacing, radii, type sizes and control
  heights now live in `style/design.toml` and resolve into the GTK stylesheet.
  An unknown token fails the tests and `alpa style --check`. With
  `ALPA_DEV_ACTIONS=1`, saving the CSS or the token file reloads the style
  within a second.

### Changed

- **Feature stores behind `AppState`.** Calendar, news, watchlist, drawings,
  equity, replay, chart, account, settings, market and core state now sit in
  their own stores, and the GUI modules that used parent-module glob imports
  name every import. A ratchet keeps the allowlist empty.
- **Explicit data seams.** Summary SEC filings and fundamentals reads and
  market data reads go through `FilingsSource`, `FundamentalsSource` and
  `MarketData`; developer actions are registered by feature; desktop writes
  fail through one typed error and `ui.toml` saves a named snapshot.
- **Architecture and development docs** now cover the GUI state stores, data
  seams, developer harness, storage errors and build times.

### Fixed

- **Summary news keeps every dated item.** Several stories on one day no
  longer collapse into one model bullet: each line maps back to its own item,
  vague bullets are replaced by the provider headline, template items are
  dropped, and symbols with fewer items get their own request.
- **Live daily bars and trades merge again.** Session-open daily bars no longer
  lose incoming live bars or trades to a timestamp bucket mismatch.

## 0.83.0 — 2026-12-29

### Added

- **Copyable watchlist summary.** A **Copy summary** button in the watchlist
  header builds one text block for the list on screen — a market snapshot, the
  next two weeks of events, and one section per symbol — opens a preview that
  names every field that came back `N/A`, and copies it. `alpa summary
  [--watchlist NAME] [--no-llm] [--json]` prints the same block. Every value is
  read from a source and carries its date: the watchlist's own quote and
  session change, up to 260 daily bars for the range, levels and averages, the
  newest SEC balance sheet (10-Q included, 6-K exhibits for foreign filers)
  for cash and debt, reported quarters for the trailing multiples, analyst
  consensus and actions, the next earnings date with its `bmo`/`amc` slot, and
  the last two weeks of dated news. Enterprise value is computed from the same
  dated parts; company guidance and the forward multiples stay `N/A` because
  no free source publishes them, and news bullets are compressed only after
  every line passes a date check. Crypto pairs show price, range, levels,
  technicals and news without the equity-only lines.
- **Movers and Calendar without Webull.** The Movers ranking, the Calendar
  tab's watchlist earnings, splits and dividends, and the chart's event badges
  read the documented Alpaca and Finnhub feeds. Webull remains an opt-in
  source for the U.S.-wide calendar windows, the screener, and the guest
  snapshot popover.

### Changed

- **The summary follows the chart's provider.** When the chart is drawn from
  TradingView the technical line uses TradingView's bars, and Alpaca fills any
  symbol TradingView cannot answer within a time budget; `alpa summary --json`
  reports the source.
- **Calendar dates read in full.** A date outside the current year names its
  year, upcoming earnings are decided by the date rather than the provider's
  flag, and a report whose session slot is unknown prints no suffix.
- **Webull reads share one runtime**, and the CLI gates each guest read on the
  capability it needs instead of one global switch.

### Fixed

- **Alpaca crypto snapshots** nest their entries under an object, so a crypto
  pair had no price; the wrapper is read and crypto rows quote again.
- **Alpaca news ids are integers on the live feed**, which failed the whole
  page and left every symbol on the headline fallback; the field now accepts
  either form.
- **Alpaca `next_page_token`** is a string or `null`, and a null token no
  longer fails a paged read.
- **Provider responses are validated before they are cached**, FRED readings
  are bounded to a recent observation, the shared guest store is written
  atomically, and a fallback chart keeps the timestamp of the series it
  serves.
- **The screener's 52-week range** comes from the window the scan asked for,
  not the chart's longer history.
- **The summary's price** is the quote the watchlist shows, including a pre-
  or after-hours change, so a row and its section never disagree.
- **Analyst actions stated in news** are attributed to the firm named after
  the action, and a passive clause that names no firm is dropped rather than
  credited to the company.
- **Calendar rows align**, and the day pickers match the rest of the UI.
- Harness fixtures date daily bars by their Eastern session, so smoke blocks
  no longer carry yesterday's date.

## 0.82.0 — 2026-12-27

### Added

- **Opt-in Webull guest data.** Exact U.S. listings in the asset search, a
  display-only watchlist snapshot popover, 1D/1W chart fallback history,
  watchlist earnings dates, a U.S. screener provider, and a movers ranking.
  Each is a separate `ALPA_WEBULL` switch and all are off by default. The
  `alpa webull` commands expose the same reads. The guest routes are
  undocumented, and permission to display them rests on naming Webull as the source wherever they appear, so the capability ships opt-in
  with that caveat recorded in `docs/webull.md`.
- **Calendar tab.** Four views: the watchlist's own earnings, ex-dividend, and
  split dates, plus opt-in U.S.-wide earnings, splits, and dividends windows.
  Every view reports its page coverage and why it stopped reading.
- **Earnings and dividend reminders.** Default-off lead times of 1 day, 3 days,
  or 1 week, delivered once per event and recorded across restarts. Splits stay
  display-only.
- **Chart event badges.** Clickable **E**, **D**, and **S** discs on 1D and 1W
  charts, with merged badges for events that share a weekly candle or a narrow
  zoom, and a details popover per event.
- **Configurable watchlist columns.** Optional volume, 10-day average volume,
  relative volume, and market cap columns join the built-in set and can be
  hidden, reordered by dragging a heading, and resized. Choices persist, and the
  header claims the compact width of the columns on screen.
- **Shared ticker and company filter** for U.S. earnings and the Screener.

### Changed

- **Desktop alerts reach the notification service.** Notifications now call
  `org.freedesktop.Notifications` directly; the previous call target was never
  registered, so delivery silently failed. **Test alert** reports the delivered
  id.
- **Chart state follows the exact series.** Changing symbol, venue, or timeframe
  cancels pending history and marker reads, and a late answer for an earlier
  selection cannot replace the chart. Returning to a ticker on another venue
  clears its cached candles on every interval.
- **Empty primary responses keep the fallback.** A provider that answers with
  nothing no longer blanks a valid fallback series while its refresh runs.
- **Guest cache retention.** App and CLI writes use separate temporary files,
  cached bodies older than 14 days are never served, and pruning keeps the
  newest 512 completed entries.
- **Research evidence.** Reports carry a deterministic fair value with separate
  factor outlook and price scenarios, cross-source EPS and revenue comparison, a
  decision brief, and SPY-calibrated forecast comparisons. An actual EPS figure
  no longer implies an estimate basis the provider never reported.

### Fixed

- Dragging a watchlist heading left no longer sends the column to the far right,
  and dropping a column on itself changes nothing.
- Chart badges are painted above the volume columns without a connecting line,
  and their letters are centred on the glyph's ink extents.
- Badge details open in the right place after zooming, panning, or changing UI
  scale.
- The Alpaca REST merge drops a cached series instead of merging bars priced on
  another scale after a split.

## 0.81.1 — 2026-12-25

### Fixed

- **Red-team review reliability.** The review call now gets a 4,000-token
  budget and retries once with 6,000 tokens when the reply is empty or
  malformed and enough finalization time remains. An empty reply is reported
  with its finish reason instead of a JSON parse error, and every attempt
  records a `debate_completed` event with the attempt, duration, finish
  reason, and a bounded preview. A real AAOI run had silently skipped the
  review at the old 1,500-token cap.
- **Missing review explanation.** Saved runs now explain why a review was
  skipped, including an empty response and whether reasoning content was
  present.
- **Specific valuation reasons.** When a model is skipped, the report names it
  and the reason, for example “Discounted cash flow skipped: trailing
  operating margin leaves no positive terminal earnings”, instead of one
  generic sentence.
- **Loss-making growers.** When every primary model is unavailable and at
  least five peers report a price-to-sales multiple, a labelled sales-multiple
  fallback values trailing-twelve-month revenue. It caps confidence at 45%,
  widens the band, and warns that it ignores margins. AAOI now gets a fair
  value near its price instead of no absolute anchor.
- **Macro visibility.** The fair-value card shows the stored macro snapshot
  even when the value is unavailable.

## 0.81.0 — 2026-12-25

### Added

- **Deterministic fair value.** Research reports now carry an absolute value
  built from free SEC EDGAR annual facts, free FRED macro series, and peer
  multiples: a ten-year FCFF DCF with a reinvestment-aware terminal value, a
  residual-income cross-check, and a peer-multiple cross-check. The language
  model never supplies a valuation number.
- **Macro-aware discount rate.** WACC uses the 10-year Treasury, a beta-based
  cost of equity, and the Baa credit spread. The equity risk premium widens
  with credit spreads and the VIX, terminal growth combines breakeven inflation
  with real GDP growth, and a macro regime sets bear/base/bull probabilities.
- **Expected-return rating.** When fair value is available the rating uses the
  base fair value to current price expected total return (Strong Buy ≥ +25%,
  Buy ≥ +10%, Neutral ±10%, Sell ≤ −10%, Strong Sell ≤ −25%). The report states
  whether the rating came from fair value or the relative factor score.
- **Fair-value card.** The Overview tab shows the base value, range, expected
  return, margin of safety, confidence, WACC decomposition, each model with its
  weight, the macro line, and weighted scenarios, with explicit warnings when
  inputs are missing or models disagree.
- **Fair-value chart band.** The Forecast tab draws a dashed fair-value line
  and shaded band beside the price fan.
- **Red-team review.** One bounded adversarial language-model call reviews the
  parsed thesis against collected evidence and returns strict JSON: verdict,
  bull and bear points, unsupported claims, missing evidence, and confidence.
  Malformed reviews are skipped with a warning and never change the score,
  fair value, or rating.
- **Free-data crates.** New `alpa-sec` (EDGAR company facts) and `alpa-fred`
  (FRED CSV) crates with point-in-time annual facts, filing-date filtering,
  caching, and rate limiting. A single contact string configures both through
  `ALPA_DATA_USER_AGENT`.

### Changed

- **Research schema v4.** Reports store `fair_value`, `expected_return`,
  `rating_source`, `macro_snapshot`, and `debate`. Older reports stay
  readable and say fair value was not stored.
- **Rating caption.** The relative score is labelled as factors only, next to
  the rating basis, so the two policies are not confused.
- **CLI output.** `alpa research` prints the rating basis, fair-value
  triangulation, macro assumptions, warnings, and the red-team review.

### Fixed

- **Buyback-heavy valuations.** Residual income is skipped when book equity is
  under 20% of market value, since buybacks break the clean-surplus anchor.
- **Single-model confidence.** One surviving valuation model now caps
  confidence and widens the fair-value band instead of implying precision.
- **Reorganized issuers.** SEC facts with a string CIK and no annual 10-K are
  reported as unavailable instead of failing without an explanation.

## 0.80.0 — 2026-12-25

### Added

- **Forecast tab.** Research results now include a sixth tab with two years of
  daily closes ending at the run's quote time and a forward fan for the saved
  price model. The chart shows the current marker, median target, 80% interval,
  right-edge low/target/high labels, and a shaded cone.
- **Wide-interval handling.** The chart switches to a log price axis when the
  plotted range spans about 3× and shows **Very wide — low precision** when the
  interval is not actionable. The raw volatility and stored target are not
  changed.
- **Analyst consensus overlay.** When the configured Finnhub plan includes the
  premium `/stock/price-target` endpoint, the chart adds dashed low/mean/high
  analyst targets, the analyst count, and the update date. The overlay is
  best-effort: a premium/auth error leaves the model fan in place with a note.
  Analyst targets are not added to the LLM prompt.
- **Offline forecast fixture.** `dev-research-forecast-history` injects a
  deterministic two-year history for smoke tests and screenshots; UI smokes
  default to `ALPA_RESEARCH_HISTORY=off` and never depend on the live
  TradingView feed.

### Changed

- **Result navigation.** The Result view now has six tabs: Overview, Forecast,
  Thesis, Score, Evidence, and Details.
- **Price-card context.** The forecast card labels analyst consensus as dashed
  and keeps the model scenario visually separate.

## 0.79.1 — 2026-12-25

### Fixed

- **Peer cache isolation.** A custom `FINNHUB_BASE_URL` now writes to its own
  cache file instead of `finnhub.json`. Loopback mocks, fixtures, and
  self-hosted gateways can no longer leave synthetic metrics where official
  runs will trust them.
- **Cache migration.** The Finnhub cache format is now version 2, so caches
  written before endpoint isolation are ignored and replaced on the next
  fetch. The local mock-contaminated cache was cleared as part of this release.
- **Dual-class peers.** Peer snapshots whose profile resolves to the target
  issuer, or to another peer's issuer, are excluded. GOOG/GOOGL and similar
  share classes can no longer double-count the same company in the
  cross-section.

## 0.79.0 — 2026-12-25

### Added

- **Seven-pillar rating model.** `research-score-v2` fuses technical,
  valuation, quality, growth, structured-signal, LLM-event, and LLM-moat
  pillars. Deterministic metrics are standardized against up to eight Finnhub
  peers (or a documented prior when the peer set is thin), winsorized to −3…+3,
  and combined with horizon-dependent weights and a bounded
  `100 × tanh(0.65 × z_comp)` transform. v1 reports remain readable.
- **Horizon in trading days.** The Research tab and `--horizon-trading-days`
  select a 5–252 trading-day horizon, with weights interpolated between 5, 21,
  63, 126, and 252 days. A calendar equivalent is still recorded for the news
  window and older views.
- **Structured LLM signals.** The final response can return validated
  `llm_event` and `llm_moat` signals with a −3…+3 score, 0…1 confidence,
  horizon, event flags, evidence IDs, and an optional source hash. Invalid
  signals are dropped with a warning instead of failing the thesis.
- **Grinold–Kahn price model.** `price-model-v2` derives a log expected return
  from horizon volatility, effective IC, `N_eff`, and the composite z, then
  builds a median target and a fat-tailed 80% interval. Volatility comes from
  Finnhub; a 30% fallback is warned about.
- **Calibration ledger.** Completed v2 runs write `forecast.json`.
  `alpa research --calibrate` scores matured forecasts for direction accuracy,
  Brier score, interval coverage, mean interval score, mean absolute error, and
  cohort Rank IC, overall and by horizon bucket.

### Changed

- **Coverage label.** **Factor coverage** is now **Pillar coverage** in the v2
  Overview, with a tooltip naming configured pillar weight rather than evidence
  completeness.
- **Score tab.** The breakdown now shows pillar z-scores, horizon weights,
  confidence, contribution, metric detail, and the composite z instead of the
  v1 two-factor arithmetic.
- **CLI output.** Research prints the pillar table and trading-day horizon; the
  price model line reports the v2 scenario.

### Fixed

- **Peer fallback.** A thin or unavailable peer set no longer prevents a score;
  the policy prior is labelled and coverage still reflects missing metrics.

## 0.78.1 — 2026-12-25

### Fixed

- **Citation typos.** A citation one edit away from exactly one known evidence
  ID is corrected in both the ID list and the narrative, with a warning naming
  the correction. Ambiguous or distant IDs stay unknown, and a one-character
  hash typo no longer turns a valid report into Incomplete.
- **Repair status.** **Repair narrative** no longer marks a report Completed
  while citation validation still fails; stale validation warnings are replaced
  by the revalidated set.
- **Status reason.** Incomplete reports name the actionable cause first —
  unknown citation, exhausted search budget, or a missing thesis section —
  instead of the generic coverage note.
- **Price range.** The low/high scenario range now always contains the current
  price.
- **Quote time.** Finnhub quote timestamps are stored with the price, listed in
  the price-model inputs, and included in the research prompt so a closed-market
  quote is not presented as live.
- **Search volume.** Each web query keeps at most ten results, reducing evidence
  and prompt bloat.

### Changed

- **Coverage label.** “Evidence coverage” is now **Factor coverage**, with a
  tooltip clarifying that it measures configured scoring weight, not evidence
  completeness.

## 0.78.0 — 2026-12-25

### Added

- **Execution log action view.** The result Details tab now has an **Execution
  log** row with a **Show** button. It opens a grouped action view of the saved
  run events: model text and provider-returned reasoning, tool calls with
  pretty-printed arguments, structured search/read results, warnings, and
  failures, with large output in a second overlay and the raw JSON one click
  away.
- **Provider reasoning.** OpenAI-compatible responses that return
  `reasoning_content` or `reasoning` now carry it into the event log and show
  it under **Thinking**; providers that return none omit the block.

### Fixed

- **Timeline details.** The execution timeline read a legacy event shape, so
  token and latency details were missing for current runs. Both shapes are
  supported now.

## 0.77.2 — 2026-12-25

### Changed

- **Research engine.** **Edit engine** opens **Settings → AI** instead of
  expanding an inline provider, model, and credentials disclosure. The engine
  line follows the saved configuration and the compact selector is gone from
  the run card.

### Fixed

- **Research scrolling.** The Run step, result pages, saved runs, evidence,
  execution log, and technical overlays now use the shared smooth wheel
  scrolling instead of native GTK stepping.

### Removed

- **Cloud hints.** The start-form “Cloud + Finnhub” notice and the result
  Details notice are gone; the Cloud + Finnhub badge remains.

## 0.77.1 — 2026-12-24

### Fixed

- **Early-close watchlist.** Rows no longer switch to **Closed** between a 13:00
  ET early close and 16:00, and `Chg%`/`Ext` follow the 13:00–17:00
  after-hours window instead of running until 20:00. Regressing to the previous
  session's move is gone too.
- **Early-close regular close.** Session closes now use the exchange calendar's
  cutoff and fetch the 12:45–13:10 ET auction window first on a short day, so the
  saved regular close is the 13:00 print rather than an after-hours print before
  16:00.
- **Early-close countdown.** Equity `1D` candles count down to 13:00 ET on a
  scheduled short day, and holidays are skipped so the countdown targets the next
  trading session instead of a closed 16:00.
- **Holiday session closes.** The watchlist close lookup skips recurring
  holidays instead of requesting bars for them.

## 0.77.0 — 2026-12-24

### Fixed

- **Squeezed cards.** The max-width container now reports height-for-width, so
  wrapped content gets the height it needs; recent runs no longer overlap or
  clip. Recent-run metadata ellipsizes instead of forcing the row wider.
- **Badge width.** The Cloud + Finnhub pill and the report status hug their text
  instead of reserving fixed character widths.
- **History card padding.** The saved-run card uses the shared 16px card padding
  again, and its dead symbol-filter row — which appended the Refresh button a
  second time — is gone.
- **Field focus.** Text fields release focus on Escape or when another part of
  the window is clicked, in the main window and in dialogs. Widgets that handle
  Escape themselves, such as the asset search, keep it.
- **Provider settings.** The Research engine disclosure uses stacked fields, and
  settings rows top-align their controls, so no entry stretches to the height of
  its description.

### Changed

- **One spacing scale.** Cards pad 16 and space rows 12, fields gap 6, and text
  buttons share one shape through the component system. The nested bordered
  panels inside Research cards are gone.
- **Research layout.** Page content is centred in a capped column instead of
  stretching across ultrawide monitors. The stepper is a connected progress bar
  with clickable finished steps and the active symbol in the pill.
- **Step 1 shortcuts.** Quick picks are compact ticker chips that count saved
  runs, with a cross-symbol **Recent runs** list for opening a report in one
  click.
- **Step 2 settings.** Provider, model, and credentials sit behind an
  **Edit engine** summary line, 90/180/365-day horizon presets sit above the
  numeric field, **Start research** is the primary action at the bottom of the
  card, and an empty history explains what to do next.
- **Step 3 header.** A phase pill, elapsed timer, indeterminate progress bar,
  and **Cancel research** in the card header replace the flat event count.
- **Step 4 tabs.** The result is split into **Overview**, **Thesis**, **Score**,
  **Evidence**, and **Details** tabs instead of one long scrolling page.
- **Collapsed technical output.** Raw execution logs, run details, and raw model
  output are collapsed by default and open in a resizable overlay window. Thesis,
  score, evidence, and warnings stay visible. This replaces the always-visible
  containers from 0.76.1 for secondary material only.

### Removed

- **Offline fixture research mode.** Every run uses the configured provider and
  Finnhub. The CLI `--mode` flag and the GUI mode selector are gone, and a run
  without credentials fails with a configuration error instead of producing a
  placeholder report. The deterministic providers now live only in the research
  integration-test support module; the research UI smoke runs against loopback
  provider and Finnhub stubs (`tools/mock_llm.py`, `tools/mock_finnhub.py`).

### Added

- **Clickable citations.** Narrative citations render as numbered superscript
  links instead of raw evidence IDs; clicking one opens a source popover with an
  **Open in Evidence** action. Unknown citations keep the warning tone.
- **Result visuals.** A -100 to +100 score gauge and a low/current/target/high
  price-range bar, both drawn from the active theme.

## 0.76.1 — 2026-12-24

### Fixed

- **Indicator warmup.** Chart paging now keeps the largest visible-indicator
  lookback before the viewport, so a 200-period average has values from the
  first visible candle even when the chart opens away from the newest bar.
- **Incomplete research runs.** Malformed thesis JSON with unbracketed list
  fields is repaired deterministically; a bounded formatting retry handles
  other schema failures. Search-budget exhaustion now returns a soft “finalize”
  warning instead of a tool error, and the 12-query budget gives complex runs
  more room.
- **Research badge height.** The system-status badge hugs its text instead of
  stretching to the header height.

### Changed

- **No Research content dropdowns.** Start-new-run settings, saved runs, run
  details, evidence, raw output, event data, and AI provider settings are always
  visible in bounded containers. This removes the scroll/window jumps caused by
  collapsing content.

### Added

- **Narrative repair.** `alpa research --repair-latest SYMBOL` and a Result-page
  **Repair narrative** action rebuild an incomplete run from its saved model
  output without another cloud call. Incomplete reports now show why they are
  incomplete while keeping the local rating.

## 0.76.0 — 2026-12-24

### Added

- **Evidence-backed Research.** A singleton Research tab and `alpa research`
  command run a bounded read-only agent with deterministic scoring, cited
  evidence, live activity, cancellable 1–30 minute runs, and local per-run
  history. Offline fixtures work without credentials; cloud + Finnhub mode is
  opt-in. Curated source reading includes SSRF and prompt-injection controls,
  and Brave Search is available as an optional per-run web search backend.
- **AI provider settings and Research controls.** Settings → AI adds
  OpenAI/OpenRouter/Ollama/custom endpoint presets, asynchronous model
  discovery, custom model IDs, and named-secret credential storage. Research
  shares that selection, adds a per-run duration control, and exposes run
  metadata, token/latency metrics, and collapsed raw model output.
- **Result-first Research terminal.** The redesigned screen adds collapsible
  next-run configuration, a separate filterable history pane, responsive
  wide/narrow layouts, explicit fixture warnings, explainable factor
  contributions, an evidence explorer, and a human-readable execution timeline
  with collapsed raw logs.
- **Shared UI component layer.** `gui/components` provides one implementation
  of cards, metric tiles, notices, badges, section headings, settings rows,
  buttons with semantic tones, loading and empty states, search fields, filter
  bars, list rows, table cells and grids, segmented tab groups, dialog bodies,
  action pairs, and destructive confirmations. Research, Overview, Settings,
  News, Screener, positions/orders tables, the chart toolbar, the watchlist,
  theme, indicator, alert, keybind, and heatmap dialogs compose those
  primitives, and legacy `settings-*` classes alias the shared `ui-*` CSS
  instead of duplicating it. Settings search indexes both class vocabularies so
  migrated rows stay searchable, and dialog Escape handling now comes from the
  shared window instead of per-dialog controllers.
- **Brave web search for Research.** Cloud runs can opt into Brave Search
  per run (off by default). The key lives in the named secret backend, results
  are bounded and treated as untrusted Web search evidence, queries are capped
  per run, and `read_source` keeps its curated-domain allowlist. Fixture runs
  remain fully offline.
- **Manual research retention.** Settings → System shows saved-run count and
  disk usage and can prune; `alpa research --prune` supports `--keep`,
  `--days`, and `--dry-run`. Defaults keep the newest 100 runs per symbol and
  365 days, never follow symlinks, and protect the displayed run in the GUI.
- **Frozen research policies.** `research-score-v1` and `price-model-v1`
  constants are pinned by tests and documented as versioned policies rather
  than provisional settings.
- **Guided Research flow.** The Research tab now walks through symbol
  selection, saved-run choice or new-run settings, live execution, and one
  result overview. Evidence and raw output are collapsed on demand, quick picks
  come from recent research and the watchlist, and reopening resumes an active
  run or the displayed result without ever resuming cloud spending.
- **Deterministic price model.** Each run now stores a mechanical
  `price-model-v1` scenario with target, expected move, range, horizon, method,
  inputs, assumptions, and warnings. It is derived from the local score,
  confidence, a 365-day horizon cap, and a Finnhub quote in cloud mode; fixture
  runs use an invented price with explicit warnings. Missing inputs produce an
  unavailable state instead of a guessed target, and older runs stay readable.
- **Finance presentation layer.** `gui/finance.rs` owns signed-value colouring
  (up/down/flat), asset identity rows for search results, and the semantic
  rating badge used by Research, so screens no longer hand-build coloured
  markup.

### Fixed

- **Flat moves stay neutral.** A 0.00% change uses the muted colour instead of
  the positive colour.
- **Analyst rating colors.** Strong buy and Buy now use distinct positive
  green/teal shades, Hold uses neutral gray, Sell uses amber, and Strong sell
  uses red. The bar and legend share the active theme's readable semantic
  palette instead of assigning Buy an arbitrary series color.

## 0.75.0 — 2026-12-23

### Added

- **Tab wheel navigation.** Scrolling over the workspace strip or overview
  section bar cycles with wrapping after a short burst. Click or keyboard input
  cancels a pending commit, and overview lazy loads only the final section.
- **Watchlist picker reordering.** TradingView picker entries can be dragged
  before or after another list, with saved order controlling picker scrolling
  and the Classic rail while preserving selection.
- **Recent tab switching.** An optional Ctrl+Tab mode walks full session-only
  MRU history while Ctrl is held, supports Shift reversal, and commits only the
  final target when Ctrl is released.
- **Middle-click navigation.** Middle-click a tab to close it, or a symbol row,
  search result, screener/Account row, heatmap tile, launcher recent, and
  Overview picker/peer chip to open or focus the appropriate tab. Primary-click
  behavior is unchanged, and the 24-tab limit cannot rebind a Chart
  accidentally.
- **Custom dropdown styling.** Shared CSS replaces native popup margins, frames,
  row fills, selection, and check treatment for static and model-backed
  dropdowns in Dark and Light themes, including narrow windows.
- **Smooth scrolling.** Mouse-wheel and trackpad movement in every scroll
  container now eases toward an accumulated target with native-compatible
  delta scaling. Nested scrollers and custom wheel handlers keep priority,
  boundary input propagates, and scrollbar, keyboard, programmatic, chart, and
  heatmap interactions remain native. Disabling the default-on **Smooth
  scrolling** preference or GTK animations restores immediate movement.
- **Centered asset search.** The top-bar button and configurable shortcuts open
  a responsive modal with supported category filters, rich provider metadata,
  cache-only logos or monograms, chart-destination deduplication, and up to 50
  ranked results. Enter/click, middle-click, keyboard scrolling, Clear, and
  focus restoration preserve the existing Chart and tab behavior.
- **Expanded real-GTK verification.** Eighteen offline suites now cover
  asset-search geometry and shortcuts, discrete-wheel scroll animation and
  reduced motion, tab and symbol middle-clicks, recent-tab navigation, dropdown
  style, Overview fixtures and layouts, and watchlist ordering alongside the
  existing coverage.

### Changed

- **Compact asset-search trigger.** The top-bar control is now a fixed-width
  icon, **Search**, and `/` button instead of a wide text entry. Its tooltip,
  configurable shortcuts, centered modal, and result behavior are unchanged.
- **Tab strip placement.** The **+** button now sits immediately after the last
  tab inside the scrolling strip, including overflowing and restored workspaces.
- **Automatic watchlist motion.** Live-quote and metric-arrival updates that
  change sorted positions now reuse row easing when animations are enabled.
  Hidden lists, active drags, Manual mode, and disabled motion stay immediate.
- **Stock overview redesign.** All six overview sections now use responsive,
  theme-aware cards with a full-width company header, wrapping metric grids,
  analyst and 52-week-range visuals, wider tables, stacked narrow dashboards,
  and wrapping card grids. Existing providers, lazy loading, navigation, and
  data fields remain available.

### Fixed

- **Watchlist width persistence.** Startup and hidden-workspace allocations no
  longer overwrite the saved divider position, and the final visible width is
  captured when the window closes.
- **Picker callback lifetime.** The tab host retains the shared watch context,
  so weak picker references cannot expire while the workspace is in use.
- **Tab-limit and post-drag clicks.** A failed new-Chart request at the 24-tab
  limit cannot fall through to row-selection rebinding, and the next genuine
  press anywhere in the watchlist picker clears drag-click suppression.

## 0.74.0 — 2026-12-23

### Added

- **Global watchlist sorting.** A persisted gear popover applies Manual,
  Symbol, Last price, Daily change, Extended change, Volume, Average volume
  (10D), Relative volume, Market cap, RSI (14), SMA 50, SMA 200, MACD line,
  MACD histogram, or 1M/3M/6M/1Y return ordering to every list with compact
  ASC/DESC controls. Manual orders remain independent; missing, NaN, and
  infinite values stay last, and ties use ascending symbol order. Ending a
  drag while sorted restores Manual, including canceled and same-row drags.
- **Asynchronous watchlist metrics.** Advanced fields load one snapshot for
  the union of watchlist symbols using local Alpaca calculations or exact-symbol
  TradingView scanner requests. Loading, value counts, and provider warnings are
  visible; generation checks reject stale workers, fresh snapshots are reused
  for five minutes, and quote fields retain the coalesced live-quote flush.
- **Custom dropdown scroll previews.** Closed dropdowns cycle and wrap with an
  immediate visible preview, then commit only the accumulated final choice
  after 150 ms. This covers screener providers, news scopes, overview symbols,
  and the TradingView watchlist picker. Clicks stay immediate, open menus keep
  their normal behavior, and mouse or keyboard input cancels a pending preview.
- **Watchlist animations.** The default-on **Settings → Appearance → Motion →
  Watchlist animations** preference adds 160 ms committed-page slides and up to
  180 ms of row easing after explicit sort changes. GTK's system animation
  setting is honored, while live-quote and metric-arrival re-sorts stay
  immediate. The older flash switch is now named **Quote change flashes**.
- **Configurable latest-candle offset.** **Settings → Chart → Chart layout**
  accepts non-negative blank slots to the right of the latest candle, defaulting
  to zero. The shared viewport covers every price presentation, indicators,
  volume, drawings, and measuring; Fit, live updates, Replay, and tab-relative
  workspace restoration preserve the intended view.
- **Compact screener direction control.** The former direction dropdown is now
  a DESC/ASC toggle.
- **Expanded real-GTK verification.** New candle-offset, dropdown-coalescing,
  watchlist-sorting, and watchlist-motion suites join the existing offline UI
  coverage, with additional unit tests for sorting, persistence, generations,
  scrolling, and offset arithmetic.

### Improved

- **Fewer intermediate requests.** Debounced screener-provider, news-scope, and
  overview-symbol gestures commit only the final choice, preventing the
  intermediate scans, feed refreshes, and overview loads covered by the burst
  tests. Already-running requests are not canceled.
- **Quieter watchlist switching.** Changing pages preserves chart and row
  selection and does not force a quote refresh when the subscribed-symbol union
  is unchanged. Market-data, feed, and fundamentals changes explicitly refresh
  advanced metrics.
- **Settings focus cleanup.** Clicking a non-focusable Settings surface clears
  lingering editor focus, including the candle-offset spin button.

### Fixed

- **Stale asynchronous results.** Generations prevent older news refreshes,
  screener scans, and overview workers from overwriting newer state or a closed
  and reopened tab. Pending UI work is invalidated when News closes.
- **Chart-tab viewport preservation.** Opening another chart tab captures the
  current chart first so the previous tab retains its latest viewport.

## 0.73.0 — 2026-12-22

### Added

- **Read-only Bar Replay.** Choose a loaded bar, step or play at four speeds,
  and restore the exact pre-replay live viewport on exit. Replay snapshots
  isolate candles, indicators, scripts, drawings, measuring, crosshair values,
  and scaling from subsequent live updates and refreshes.
- **Volume Profile.** Visible and two-anchor fixed ranges provide configurable
  volume-at-price histograms, up/down splits, POC/value-area levels, and
  crosshair row readouts. Fixed anchors are session-only and respect Replay.
- **Heikin Ashi, Line, and Area charts.** Six persisted price presentations now
  include smoothed HA candles and raw-close line/area series alongside filled,
  hollow, and OHLC styles.
- **Expanded offline UI verification.** Permanent Replay, Volume Profile, and
  chart-style suites cover real GTK controls, prefix isolation, persistence,
  navigation, scaling, drawings, extended hours, and narrow layouts.

### Improved

- **Raw analysis across every presentation.** Indicators, volume direction,
  Volume Profile, drawings, and last-price lines keep using raw bars. HA
  crosshairs show both HA and raw OHLC values; Line and Area retain raw closes
  and high–low auto-scale bounds, with Area filling to the viewport baseline.
- **Context-safe chart state.** Symbol, timeframe, extended-hours, data-source,
  and tab changes exit Replay and clear fixed VP anchors without discarding
  saved preferences. Fixed VP results remain stable across chart styles.
- **Documented calculation limits.** Replay uses the existing loaded-history
  limit, and Volume Profile documents its OHLCV allocation estimate rather than
  implying unavailable tick-level precision.

## 0.70.0 — 2026-12-21

### Added

- **Account-focused Positions/Orders.** Classic and TradingView-style looks now
  show the selectors and table only on **Account**. **Ctrl+Shift+P** is ignored
  elsewhere, and returning to Account restores the saved tab, open state, and
  dimensions without interference from other tabs.
- **More capable UI verification.** The `tools/ui` harness adds drag and
  keyboard helpers plus **Alt**, **Ctrl**, **Shift**, and **Super** modifiers
  for click and scroll automation.

### Improved

- **Anchored price-axis zoom.** **Alt+wheel** and price-axis gestures keep the
  price under the pointer anchored, accumulate repeated notches from the
  animation target, and ease Y-only ranges on linear and logarithmic axes
  without moving the visible time window.
- **Interactive volume overlay.** Crosshair, measuring, dragging, and wheel
  gestures work throughout the volume strip instead of encountering a dead
  zone.
- **Uninterrupted Settings search.** Compact suggestions keep keyboard focus in
  the search field, clicking outside dismisses them, and the existing **Enter**
  and **Esc** behavior is preserved.
- **Lower heatmap CPU.** Bounded per-slot text layouts, reusable tile paint
  data, prepared logo surfaces, and no-op redraw suppression reduce gesture cost
  while retaining full-detail frames and synchronous disk-cache logo painting.
- **Compact visual polish.** The TradingView-style top bar and Settings search
  controls use more consistent padding and alignment.

### Fixed

- **Account pane state across tabs.** Leaving Account hides the table
  immediately, cancels in-flight pane tweens, and prevents other pages from
  overwriting saved visibility or dimensions. Top account statistics and the
  watchlist pane remain independent.

## 0.69.0 — 2026-12-20

### Added

- **Categorized, searchable Settings.** Six sidebar categories replace the long
  settings page, with independent scrolling and session restoration. Search
  ranks setting titles, descriptions, categories, and sections; **Enter** opens
  the first result and **Esc** clears search before closing the dialog.
- **Flexible appearance controls.** An optional **Apply font to all text**
  override covers app-owned widgets while numeric text keeps its own font.
  Text size remains independent, and **UI scale** adds 100%, 125%, 150%, 175%,
  and 200% scaling for controls, spacing, dialogs, watch columns, and chart and
  heatmap rendering.
- **TradingView-style watchlist columns.** Symbol reserves its full content
  width, Last absorbs spare space, and Chg% and Ext stay fixed and right-aligned.
  Only **Last | Chg%** and **Chg% | Ext** are draggable, with hover and active
  indicators. Legacy `watch_columns.symbol` values remain readable but are
  ignored and no longer saved.
- **Full TradingView heatmap metrics.** Index and custom maps add intraday,
  multi-period performance, extended-hours, relative-volume, volatility, and gap
  metrics. Scroll to zoom and drag to pan while zoomed.
- **Repeatable UI verification.** The D-Bus developer actions, offline fixtures,
  and `tools/ui` harness cover news, fonts, Settings, chart navigation, and
  watchlist interactions; fast and full check scripts are now available.

### Improved

- **Chart navigation.** Plain wheel zooms time, **Shift** pans, **Ctrl/Cmd**
  zooms both axes around the pointer, and **Alt** or the price axis zooms Y only.
  Panning and zooming remain reversible in blank space, **F** restores the
  loaded series, viewports persist per tab, and older-bar loading has visible
  feedback without future-blank prefetch loops.
- **Full-height volume.** Volume is overlaid at the bottom of the price canvas
  without a separate pane background or separator, leaving candles, indicators,
  and drawings visible.
- **Responsive custom interface.** News headline cards, Settings controls, the
  launcher, Screener, and heatmap layouts adapt to the available width and UI
  scale. Chart pointer coordinates remain anchored after scaling.
- **Manual price scaling.** Turning **Auto** off captures an exact range that
  later horizontal gestures preserve; vertical gestures can move the series out
  of the pane and expose **Reset view (F)** for recovery.

### Fixed

- **Chart rendering and gesture regressions.** Zoom sampling and pointer
  anchoring are steadier, indicators stay within their pane, eased windows draw
  continuously, and the live price line remains attached to the newest bar.
- **UI polish.** Peer logos remain circular in tall rows, the watchlist picker
  paints as one rounded frame, and the local mock server and UI smoke harness
  clean up reliably.

## 0.68.0 — 2026-12-17

### Added

- **Native article reader.** Selecting a story now renders the article inside
  AlpaCanvas with GTK widgets instead of an embedded browser frame.
  TradingView story pages are read from their typed document, so paragraphs,
  emphasis, links, symbol chips, tables, disclaimers, and the lead image
  appear natively. Alpaca, RSS, and other publisher links are fetched and
  extracted with a Rust port of Mozilla Readability.
- **Reader fallback.** When extraction fails, the text is too short, or the
  publisher blocks the request, the pane falls back to the embedded WebKit
  page automatically. **Open original** and **Copy link** stay available.
- **Six interface and seven numeric fonts.** Settings → Font adds IBM Plex
  Sans, Source Sans 3, and Geist as interface presets. Numeric options add IBM
  Plex Mono, Fira Code, Source Code Pro, and Geist Mono. Both dropdowns show a
  live sample in the selected family.

### Improved

- **Duplicate stories.** Headlines that match in text and publisher within
  15 minutes are merged, and the original publisher link wins over a
  TradingView story page.
- **TradingView stories without a link.** Stories that only carry a TradingView
  story page are now readable in-app instead of requiring a browser.

## 0.67.0 — 2026-12-17

### Added

- **Logarithmic price scale.** Settings → Chart now has a **Logarithmic price
  scale** switch. Prices are spaced by percentage change, ticks follow 1-2-5
  decades, and axis drags, vertical pans, and free zoom are geometric. The
  choice is saved in `ui.toml`; ranges that touch zero fall back to linear.
- **Per-motion settings.** Settings → Motion has individual switches for
  smooth zoom, animated fit, pan momentum, auto-scale easing, page transitions,
  hover transitions, and the series fade. Turning one off makes that action
  immediate without disabling the others.

### Improved

- **Smooth chart zoom.** Wheel zoom now eases toward the pointer instead of
  jumping one window at a time, and zooming out can reveal blank space after
  the newest bar. The anchor no longer snaps back to the right edge.
- **More animation.** `F`/fit eases into place, a quick horizontal drag coasts
  briefly, automatic price range changes blend over 180 ms, tab pages
  crossfade, and a fresh symbol or timeframe fades its candles in.
- **Hover motion.** Tabs, peer chips, news rows, and table rows animate their
  hover and selection colours, with a root-level switch to turn that off.

### Fixed

- **Zoom past the latest bar.** The newest-bar clamp in the anchored zoom path
  forced the right edge to stay pinned and slid the cursor anchor left. The
  clamp is gone, so zooming out from either edge behaves like panning past the
  data.
- **Drawings over volume.** Trendlines, horizontal lines, rectangles,
  Fibonacci levels, and their handles can now extend into the volume strip and
  stay visible and selectable there instead of disappearing at the price-pane
  boundary.

## 0.66.0 — 2026-12-17

### Added

- **Overview watchlist picker.** The ticker in the stock overview header is
  now a flat picker. It lists every watchlist symbol grouped by watchlist,
  filters as you type, shows each symbol's logo, and checks the current row.
  Choosing a symbol rebinds the current tab instead of opening another one:
  the page reloads from scratch, the tab title follows, and the workspace
  saves the new symbol. The peer buttons in **Company** use the same path and
  are now compact logo-and-ticker chips.
- **Primary share classes only.** Index heatmaps ask TradingView for
  `is_primary` and keep one row per company: GOOGL replaces GOOG, FOX replaces
  FOXA, and NWS replaces NWSA. A non-primary listing without a sibling, such
  as BRK.B, stays. Custom maps keep every ticker you enter, so both classes
  remain available deliberately.
- **Deep heatmap zoom.** Ctrl+scroll now reaches 256× instead of 3.5×. Tile
  labels, logos, and sector headers are painted in screen space, so tiles that
  were too small at 1× reveal their ticker and logo as they grow. Sizes scale
  with the tile up to a readable ceiling, the inter-tile gap stays one screen
  pixel, and off-screen labels are culled.

### Changed

- **Centered overview and news.** Both views now sit in a centered
  content-sized column rather than stretching from the left edge, and the
  overview footer follows the same width.
- **Roomier news.** Headlines are 14 px with 10 px vertical and 12 px
  horizontal padding, 4 px internal spacing, and a subtle accent bar on the
  selected story. The list keeps a 400 px pane and the reader keeps a 480 px
  pane, so its 17 px headline wraps instead of clipping. Overview news cards
  get the same padding and type hierarchy.

## 0.65.0 — 2026-12-17

### Added

- **TradingView colour buckets.** The heatmap paints seven flat colours
  instead of a blended ramp. **Auto**, the new default, derives the bucket
  cuts from the map's own moves: the 95th percentile is snapped to TradingView's
  step list, giving a lighter neutral band for flat tiles and three ranges per
  side. The legend shows the computed labels, such as ±1.5%, ±3.5%, and ±5.5%.
- **Manual colour scale.** The Scale dropdown keeps ±1%, ±2%, ±3%, ±5%, and
  ±10% as a fixed outer label, using the same symmetric buckets, for maps whose
  spread does not suit Auto.

### Changed

- **Watchlist picker in the header.** The TradingView-style watchlist header is
  now a `● <name> ▾` picker with a colour dot, a per-list tinted active row
  with a check, and a separated New watchlist action. Classic keeps its
  `Watchlists - <name>` label and rail.
- **Palette matches TradingView.** Both themes use TradingView's seven stock
  heatmap colours, including its lighter neutral grey, so a move lands on the
  same colour as on tradingview.com/heatmap/stock.
- **Scale persistence.** `heatmaps.toml` stores `scale = "auto"` or the chosen
  percentage. The old `color_limit` key is ignored, so existing configurations
  start in Auto.

## 0.64.0 — 2026-12-17

### Added

- **Window and pane layout survives a restart.** Window size, maximized state,
  the watchlist pane's visibility, width, and scroll offset, the selected
  watchlist, and the positions/orders pane's visibility, size, and tab are
  stored in a new `[layout]` table in `ui.toml`. The layout is written when
  the window closes and three quarters of a second after the last drag,
  resize, or toggle. The window position is left to the desktop.
- **Per-field fallback.** A configuration without `[layout]` keeps the old
  start state: Classic opens no panes and TradingView opens the watchlist and
  the bottom table. A partial or malformed table is read field by field with
  clamped values, so it cannot reject the rest of `ui.toml`.

## 0.63.2 — 2026-12-16

### Fixed

- **Watchlist price stays readable.** The Last column's 42 px minimum was
  exactly the width of a six-character price, so the narrowest watchlist pane
  could ellipsize the decimals. Last now has a 56 px minimum, which fits a
  four-digit price with two decimals; drags clamp at the same limit. Chg% and
  Ext keep their 42 px minimum.

## 0.63.1 — 2026-12-16

### Fixed

- **Watchlist columns stay beside the symbol.** Last, Chg%, and Ext are packed
  after the symbol column, and the pane's spare width sits to the right of
  Ext. Widening the watchlist no longer strands the numbers at the far edge
  with a growing gap after the ticker. Dragging the Symbol header (or the
  Symbol|Last edge) moves the whole numeric block.
- **Persisted symbol width.** `[watch_columns]` gains `symbol` (default
  64 px, range 56–240). Configs written by older releases load the default.

## 0.63.0 — 2026-12-16

### Added

- **Fourteen more heatmap indices.** Russell 1000 and Russell 3000, Dow Jones
  Transportation and Utility, six NASDAQ sector indices (Bank, Biotech,
  Computer, Industrial, Transportation, Telecommunications), Germany TecDAX,
  Japan TOPIX, China CSI 300, and India NIFTY Bank join the curated table,
  bringing it to 61 TradingView symbol sets.
- **High-resolution TradingView logos.** The heatmap now requests the 56px
  TradingView logo variant and rasterizes SVGs at 224px for Cairo, so logos
  stay sharp on large tiles and scaled text.

### Changed

- **TradingView heatmap palette.** Tiles now use TradingView's fixed ramp:
  neutral near zero, dark green/red for moderate moves, and saturated endpoints
  for the largest movers, with a light-theme variant.
- **Logos fill their circle.** Removed the white backing ring and inset; opaque
  logos fill the clipped circle, and only transparent assets get a backing.
- **Smoother scrollbars.** App-wide scrollbars now use a transparent trough and
  a rounded capsule thumb with hover and drag states.

## 0.62.0 — 2026-12-16

### Added

- **Heatmap company logos and larger labels.** Large tiles show the company
  logo above a centered ticker and percentage, matching TradingView's layout.
  Labels scale with the tile and shrink to fit before they are ellipsized.
- **Sector focus.** Click a sector header to show only that sector. The header
  becomes an **← Sector** button and **Esc** returns to the full map.
- **Heatmap zoom and pan.** Hold **Ctrl** and scroll to zoom between 1× and
  3.5× around the pointer, **Ctrl**-drag to pan while zoomed, and **Esc** or
  **All sectors** to reset.
- **TradingView-style tile colours.** The ramp now derives richer saturated
  green and red tints from the active theme's up and down colours, with a small
  neutral band around zero.

### Changed

- **Heatmap sidebar follows the app theme.** The source list, headers, filter,
  and selected row now use AlpaCanvas surfaces, borders, accent selection, and
  hover states instead of the native list styling.

### Fixed

- **Tab close buttons work.** The **×** on each tab is now a sibling of the tab
  button instead of a nested button. GTK4 delivered the click to the outer tab
  before, so the close button did nothing.

## 0.61.2 — 2026-12-16

### Fixed

- **The launcher opens into itself.** Clicking a view card or a search result
  on the new-tab launcher now turns that blank tab into the chosen Chart,
  Account, Heatmap, Screener, News, or Overview view. Previously it opened the
  view in a new tab and left the empty launcher behind.
- **Existing views are focused.** If the requested view is already open, the
  launcher is closed and that tab is activated instead of creating a duplicate.

## 0.61.1 — 2026-12-16

### Fixed

- **Account returns to the chart you left.** With several Chart tabs open,
  `Ctrl+E` now switches back to the chart that opened Account instead of the
  rightmost Chart tab. The same last-chart target is used when a watchlist,
  search result, heatmap tile, or screener row activates a symbol from another
  tab.

## 0.61.0 — 2026-12-16

### Added

- **Tab workspace.** The fixed chart shell and the separate Heatmap, Screener,
  News, and Overview windows are replaced by tabs in the main window. Chart
  tabs keep their symbol, timeframe, zoom, and price range; Account holds the
  canonical equity workspace; Heatmap, Screener, and News are singletons; each
  symbol overview gets its own tab. A new-tab launcher offers the views and a
  symbol search, plus recent and watchlist symbols. **Ctrl+T** opens it,
  **Ctrl+W** closes a tab, **Ctrl+Tab** / **Ctrl+Shift+Tab** cycle,
  **Ctrl+Shift+T** reopens a closed tab, and **Ctrl+E** switches between the
  active chart and Account. Closing the last tab leaves the launcher open. See
  [`docs/tabs.md`](docs/tabs.md).
- **Restored workspaces.** Tab order, active tab, chart sessions, heatmap
  source, and recent symbols persist in `workspace.toml`. A missing or
  malformed file falls back to one Chart tab.

### Changed

- Selecting a symbol from the watchlist, search, a heatmap tile, or a screener
  row now targets a Chart tab and switches to it while leaving the source tab
  open. The top bar no longer carries separate Heatmap, Screener, and News
  buttons; the new-tab launcher replaces them.

## 0.60.0 — 2026-12-16

### Added

- **Market heatmap.** A grid button in the top bar opens a dedicated,
  non-modal treemap window. It offers 47 curated TradingView index maps, named
  custom symbol lists, and a live portfolio map. Tiles use market-cap or equal
  area, colour by day, week, month, year-to-date, or open P&L, have an
  adjustable saturation scale, and can group by sector. Hovering shows ticker,
  name, price, and values; clicking loads the symbol on the main chart without
  closing the map. Custom lists can be typed, pasted, appended from a
  watchlist, or snapshotted from an index or the portfolio, and persist in
  `heatmaps.toml` beside `alerts.toml`. See
  [`docs/heatmap.md`](docs/heatmap.md).
- **Exchange-qualified chart symbols.** Non-US heatmap tiles carry their
  TradingView exchange (`XETR:SAP`, `TSE:7203`, `HKEX:700`) so chart
  drill-down loads the intended listing. US major listings keep bare tickers.
  Qualified symbols chart only while the TradingView market-data source is
  selected; Alpaca quote and bar paths skip them and explain why.

## 0.59.1 — 2026-12-16

### Fixed

- **Previous symbol's candle after switching.** With the TradingView source,
  the history client reused one socket and collected bars from any chart
  session. A forming-bar update still in flight for the symbol that was just
  left could become the new symbol's newest candle at its old price. History,
  paging, and symbol resolution now ignore frames that name another chart
  session; global protocol errors still abort the request. See
  [`docs/tradingview.md`](docs/tradingview.md).

## 0.59.0 — 2026-12-16

### Added

- **Numeric font setting.** Settings → **Appearance → Numeric font** picks
  the family used for prices, percentages, tables, and chart labels: **Match
  interface**, **JetBrains Mono** (default), or **System mono**. Changing the
  interface font preset no longer has to leave numbers behind when **Match
  interface** is selected, and numeric text always uses tabular figures so
  columns stay aligned. The choice persists as `numeric_font` in
  `ui.toml`. See [`docs/fonts.md`](docs/fonts.md).
- **Hover and drawings in blank chart space.** The crosshair snaps to the
  empty slots before the oldest bar and after the newest one and labels their
  extrapolated time, without an OHLC readout until a bar exists there.
  Trendlines, rectangles, Fibonacci drawings, their handles, and measurements
  can start or end in those slots. Their times are extrapolated from the
  nearest bar, so they stay anchored as new bars arrive. See
  [`docs/chart.md`](docs/chart.md).

### Fixed

- **Watchlist percentage semantics.** `Chg%` now reports the last completed
  regular-session move during pre-market, after-hours, and closed periods,
  while `Ext` reports the current pre/post move since the last regular close.
  Rows no longer mix the two moves, and tooltips name both baselines. See
  [`docs/watchlists.md`](docs/watchlists.md).
- **Closed-market price lines.** When the extended session ends, the chart
  keeps the final extended price line and draws the last chart close as a
  separate muted **CLOSE** line, so both references stay visible. A live
  extended price outside the visible range no longer hides the close line.

## 0.58.0 — 2026-12-15

### Added

- **Embedded news reader.** Selecting a headline opens the publisher page in a
  WebKitGTK pane beside the list, with back, forward, reload, stop, **Open in
  browser**, and **Copy link**. TradingView story pages and publisher links
  load in place. The reader uses an ephemeral session, allows only http(s)
  navigation, and blocks downloads, popups, file access, media capture, and
  permission prompts. The GUI now requires WebKitGTK 6.0 development files;
  the headless build is unchanged. See [`docs/news.md`](docs/news.md).
- **Watchlist animation toggle.** Settings → **Appearance → Watchlist
  animations** turns the price-change flash on or off immediately and persists
  the choice as `watch_flash` in `ui.toml`.

### Fixed

- **Column resizing follows the pointer.** The header now exposes three
  draggable column boundaries. Dragging **Symbol | Last** right gives the
  symbol more room, and dragging **Last | Chg%** or **Chg% | Ext** right widens
  the left column while narrowing the right one. Neighbours clamp to 42–160 px
  and persist in `[watch_columns]`.
- **News list selection.** Selecting a story highlights the row, marks it
  read, and keeps the selection across refreshes. Opening a story no longer
  depends on a browser launch and failures are reported in the reader status.

## 0.57.1 — 2026-12-15

### Added

- Watchlist rows flash green or red when a price or percentage changes, then
  fade back. The direction follows the numeric change, the first quote after
  startup does not flash, and the effect respects GTK's animation setting.

### Fixed

- Column resizing no longer fights the pointer. The drag gesture now uses the
  fixed header strip instead of the label that moves while its width changes,
  so dragging right reliably widens a column and dragging left narrows it.
- Watchlist row contents are vertically centered in the 30 px row. Inherited
  sidebar padding and margins are cleared so the logo, symbol, and values share
  the same baseline.
- Watchlist selector rows use transparent idle backgrounds, a readable hover
  tint, and an accent-tinted selected state that contrasts with the popover.
  The selector trigger follows the same hover and checked colors.

## 0.57.0 — 2026-12-15

### Added

- **Bundled trading-panel fonts.** Inter and JetBrains Mono (both SIL OFL) are
  embedded in the binary and registered with fontconfig at startup, so they
  work without a system install or a network request. Settings →
  **Appearance → Font** offers **System**, **Inter** (default), and
  **JetBrains Mono**. Inter pairs with JetBrains Mono for prices, percentages,
  tables, and chart labels, while the rest of the interface stays
  proportional. See [`docs/fonts.md`](docs/fonts.md).
- **Compact four-column watchlist.** Both looks now use TradingView-style
  single-line rows: a round logo, symbol, **Last**, **Chg%**, and **Ext** under
  a single header strip above the list. Rows are about 30 px tall. Daily and
  extended-hours percentages are separate columns instead of one combined
  label.
- **Draggable column widths.** Drag the **Last**, **Chg%**, or **Ext** header
  label to resize that numeric column. Widths clamp to 42–160 px, resize the
  header and visible rows together, and are saved to `[watch_columns]` in
  `ui.toml` when the drag ends.
- **TradingView ticker-logo provider.** Settings → **Appearance → Ticker
  logos** can switch from Elbstream to TradingView. TradingView resolutions
  query the public symbol search for a logo id, fetch its SVG, and cache both
  per symbol; Elbstream stays the default. See
  [`docs/logos.md`](docs/logos.md).

### Changed

- Ticker logos are drawn in a circular clip, 16 px in the watchlist and 18 px
  in the positions and orders tables. Downloaded logos are cached per provider,
  so switching back and forth does not refetch them. The legacy flat Elbstream
  cache path is still read after upgrading.
- The right-pane default width is 300 px in both looks, so the compact
  watchlist columns fit without manual resizing.
- The About panel credits Inter and JetBrains Mono as bundled fonts and
  TradingView as an optional logo source.

### Notes

- Bundled fonts are extracted to `$XDG_CACHE_HOME/alpacanvas/fonts/`, keyed
  by app version; deleting that directory is safe. `ui.toml` gains
  `font`, `logo_provider`, and `[watch_columns]` keys.
- Existing configurations without those keys keep Elbstream logos, the Inter
  preset, and the default column widths.


## 0.56.1 — 2026-12-15

### Changed

- Settings rows in the TradingView-style look use comfortable vertical
  padding, so labels, descriptions, and controls no longer crowd each other.
  Classic settings are unchanged.
- `Shift`+scroll on the chart zooms the time axis around the bar under the
  pointer: candle width changes while the bar stays in place. The price axis
  stays fixed in Auto mode, `Ctrl`+scroll keeps the two-axis free zoom,
  `Ctrl+Shift` keeps the previous pointer-anchored two-axis behavior, and
  `Shift`+scroll outside the chart falls back to edge zoom.

### Notes

- Plain scroll and drag are unchanged. Horizontal trackpad swipes without
  `Shift` do not zoom.

## 0.56.0 — 2026-12-15

### Added

- **Two selectable looks.** Settings **Appearance → Layout** now offers
  **Classic** and **TradingView-style**. Classic stays the default and keeps the
  side rails, left positions/orders pane, and stats strip. TradingView-style
  rearranges the same widgets into a compact top bar, a left drawing rail, a
  right watchlist, and a bottom positions/orders panel, with flat, dense chrome
  and the TradingView dark palette. It is an unofficial interpretation and uses
  no TradingView assets. See [`docs/looks.md`](docs/looks.md).
- Equity, day P&L, buying power, and the market clock move into an account
  popover behind the grid icon in the TradingView-style top bar.
- The watchlist pane gains a flat list selector with each list's color dot and
  name, so lists can be switched without the full-height rail.
- The bottom positions/orders panel opens by default, collapses to its visible
  header, and reopens from either tab or `Ctrl+Shift+P`. The detached **Full**
  table window is unchanged.
- `look` is persisted in `ui.toml` alongside `theme`. Missing or unknown
  values fall back to Classic, so existing configurations keep their layout.

### Changed

- Selecting TradingView-style also applies the built-in `tradingview` theme.
  The theme dropdown refreshes immediately, and any other theme can be chosen
  afterwards without changing the layout.
- Theme colors and compact styling apply live. Widget placement is chosen at
  startup, and Settings notes that a restart is needed after a look switch.
- The shared divider styling now constrains both width and height, so the
  horizontal split above the bottom table behaves like the vertical side
  dividers.

### Fixed

- Switching looks no longer leaves the theme dropdown showing the previous
  palette after the automatic theme change.
- Collapsing the bottom table no longer hides the whole pane: the tab icons and
  active label remain visible, and clicking a tab brings the table back.

## 0.55.1 — 2026-12-15

### Fixed

- Horizontal scrollbars are 6 px thick instead of 24 px. Vertical and
  horizontal sliders now have separate minimum sizes, so every scrollable
  box, table, and dialog gets a slim x-axis bar while the y-axis stays usable.
- Indicator **PLOTS** rows now map to the real plot lines. The chart used to
  count marker lines as plots, which shifted every row after them: Ultimate's
  Tenkan row edited a marker, Span A edited Tenkan, and Bias edited Span B.
  Drawing, visibility, legends, and pane auto-scaling share the corrected map.
- Plot swatches show each line's actual default color instead of the instance
  color. Named Ichimoku and Ultimate lines, MACD's warning-colored signal,
  and sign-colored histograms now match the chart before you change anything,
  and ↺ restores that same default.
- Changing an indicator's **Type** rebuilds the PLOTS rows. Adding a MACD from
  the default SMA dialog now shows MACD, Signal, and Histogram instead of a
  single Line row.

### Changed

- **Style** is described as the legend color and fallback for theme-colored
  plots. Its color and width controls are disabled when a family gives every
  plot its own color and width, with a note pointing to **PLOTS**.
- Changing an indicator's color updates the swatches of theme-colored plots
  that have no explicit override.

## 0.55.0 — 2026-12-15

### Added

- A **stock overview window**, opened from a watchlist row's right-click menu.
  It is non-modal, keeps one window per symbol, and can sit next to the chart
  while you work through a list.
- Six tabs: **Overview** (60-session sparkline, snapshot, analyst consensus,
  next earnings), **Fundamentals** (grouped Finnhub metrics), **Technicals**
  (RSI, SMAs, MACD, range, returns from Alpaca bars), **Company** (profile,
  website, peers, insiders), **News** (two weeks of headlines), and
  **Earnings** (upcoming dates and reported surprises).
- Lazy tab loading: Overview, Fundamentals, and Technicals load on open;
  Company, News, and Earnings fetch on first selection.
- Typed Finnhub endpoints for analyst recommendations, reported earnings, the
  earnings calendar, company news, insider transactions, and peers, with unit
  tests for their paths and parsers.
- Peer symbols are clickable and open their own overview windows.
- Developer actions `dev-open-overview`, `dev-overview-tab`, and
  `dev-close-overview` for scripted screenshots and checks.

### Changed

- Finnhub market-data requests share the existing 1 req/s limiter, so opening
  several windows stays inside the free plan's 60 calls per minute.
- The overview reuses the screener's profile and metric cache; news, calendar,
  earnings, insiders, and peers are fetched per window.

## 0.54.0 — 2026-12-15

### Added

- **Finnhub** as a second opt-in fundamentals source for local screens. It
  uses your own free API key, fills name, market cap, trailing P/E, dividend
  yield, and sector, and fails the batch on a rejected key instead of retrying
  every symbol.
- A masked key row in **Settings → Screener fundamentals** with Save and
  Clear. `FINNHUB_API_KEY` takes precedence, and the key is stored in the
  configured secret backend.
- Page-first fundamentals: a scan without a fundamental filter or sort runs
  the Alpaca bar scan first and fetches fundamentals only for the displayed
  rows. Fundamental filters and sorts still fetch the whole universe first.
- An on-disk fundamentals cache shared by the CLI and GUI: profiles for 30
  days, metrics for 24 hours, pruned after 90 days, written atomically with
  owner-only permissions.
- Finnhub industries map onto the screener's sector vocabulary so saved sector
  filters keep working across sources.
- **Finnhub HTTP** entries in the developer network panel.

### Changed

- `FundamentalsSource` and the screener sector list moved to `alpa-domain`,
  shared by the GUI, CLI, and providers. Existing `ui.toml` values still load.
- `alpa screen --fundamentals` accepts `none`, `tradingview`, or `finnhub`.
- The Settings dialog is wider so long descriptions and the key row fit.

## 0.53.0 — 2026-12-15

### Added

- A **CHART** section in Settings for how the price chart is drawn: filled,
  hollow, or OHLC bar candles; wick width; solid, dashed, or dotted grid; the
  volume strip on or off; volume opacity; and extended-hours dimming.
- The same preferences persist in `ui.toml` under `[chart_style]`, so they
  travel with the rest of the chart configuration. Unknown values fall back to
  the defaults instead of rejecting the file.

### Changed

- Hiding volume reclaims the strip's height for the price pane, and the volume
  divider is skipped.
- Extended-hours candles are dimmed by the chosen percentage; the default 45%
  keeps the previous look, and extended-hours volume behaves as before.

## 0.52.0 — 2026-12-15

### Added

- Built-in indicators expose named plots in the editor, each with its own
  color, width, and visibility. MACD splits into MACD, Signal, and Histogram;
  Bollinger into Upper, Middle, and Lower; Ichimoku into its five lines; the
  Ultimate suite into both Supertrend bands, the five Ichimoku lines, and the
  bias line.
- Overrides persist as `[[indicators.plots]]` tables in `ui.toml`, in output
  order, and each row has a reset button that returns a plot to the
  indicator's defaults. Hidden plots drop out of the legend and pane scaling.

### Fixed

- The indicator editor's color picker did nothing on multi-line families,
  because a line's built-in color took precedence over the instance color.
  A plot override now wins, while untouched lines keep their designed colors:
  the MACD histogram still colors itself by sign and the signal line keeps its
  warning color until it is recolored.

## 0.51.0 — 2026-12-15

### Added

- Theme colors accept an alpha channel as `#rrggbbaa`, so grids, volume,
  session shading, and chart surfaces can be translucent. The theme editor's
  color button gained an alpha slider, and exported themes keep the value.
- The chart has its own surface tokens: `chart_bg` behind the plot and
  `chart_pane` for the plot and indicator panes, instead of reusing the panel
  colors.
- Candle anatomy is themeable. `candle_up_body`, `candle_up_border`, and
  `candle_up_wick` (plus the three `down` counterparts) draw bodies with an
  outline and wicks in their own color. Outlines are skipped below three
  pixels of body width, and pre- and post-market candles stay dimmed.
- `volume_up` and `volume_down` color the volume strip independently of the
  candles. Both default to the candle colors at 55% alpha.
- New drawings cycle through the theme's `drawing_palette_1` … `drawing_palette_6`
  tokens, so a theme change recolors existing drawings instead of leaving them
  on a fixed palette.
- A **TradingView** preset adds the platform's dark plot, teal and red candles,
  and its eight-series palette.

### Changed

- Candle, volume, chart-surface, and drawing-palette tokens derive from
  `up`, `down`, `bg`, and `panel` when a theme does not set them. Every
  existing preset and custom theme therefore gains the new anatomy without
  being rewritten.
- `color.orange` in scripts follows the theme's third series color instead of
  a hardcoded RGB value.

## 0.50.0 — 2026-12-15

### Added

- The price chart loads older bars as you pan towards the left edge. A page is
  requested before the oldest loaded bar becomes visible, stays anchored so the
  candles on screen do not move, and the status line reads "history extended"
  when a page arrives. TradingView pages its own chart history; Alpaca gets an
  explicit window ending just before the oldest loaded bar.
- At most 5,000 bars are kept per symbol and timeframe, which is TradingView's
  own per-request clamp. Once the provider runs out of older bars, one empty
  page marks the series as exhausted and panning does not ask again.

### Fixed

- A periodic or full bar refresh now merges into the loaded series instead of
  replacing it. Previously every five minutes the chart would have discarded
  the older bars it had just loaded and snapped back to the initial window.

## 0.49.0 — 2026-12-15

### Added

- Script indicators can draw lines, labels, and boxes with `line.new()`,
  `label.new()`, and `box.new()`. Positions use bar indexes and prices, so the
  objects pan and zoom with the chart, and they render on price overlays and
  in separate panes. Colors accept the named palette, hex literals, and
  `color.new()`; lines and box borders take widths from 0.5 to 4.0 and solid,
  dashed, or dotted styles.
- Constructors return typed `line`, `label`, and `box` handles. Setters move
  endpoints, points, and edges, restyle colors and widths, and replace label
  text; `line.delete()`, `label.delete()`, and `box.delete()` remove objects.
  Handles are checked at compile and run time, and stale, `na`, or
  wrong-type handles are rejected.
- `barstate.islast`, `barstate.isfirst`, and `barstate.isnew` let scripts
  create or update a drawing once instead of on every bar.
- A script may hold up to 100 live lines, labels, and boxes. Object-only
  scripts are valid, the 48-drawing plot cap is unchanged, and deleting
  objects frees room for new ones.

## 0.48.4 — 2026-12-14

### Fixed

- The dashed pre/post price line and the watchlist now use TradingView's live
  extended-hours price. TradingView's plain quote only carries the
  regular-session last price (`lp`), which stays at the close after 16:00 ET,
  so the line sat on the close while the stock kept trading. Quotes are now
  subscribed with TradingView's `24h` session spec, which adds `rtc` (last
  trade including pre- and post-market), the regular close, and the previous
  close, and the client merges the partial quote frames per symbol.
- Watchlist percentages follow the same price. After hours the daily move is
  measured from the previous close and the `(AH x%)` bracket from the regular
  close, instead of pairing an extended price with the regular-session change.
  The regular session still uses TradingView's own change value.
- Alerts follow the price shown on the row, so an alert can trigger on a
  pre- or post-market trade when the chart is not showing extended bars.
- `alpa tv quote` prints the extended price in its own column.

## 0.48.3 — 2026-12-14

### Fixed

- Clock labels on the chart's x axis no longer merge. At zoom levels where
  the grid steps three hours, the last bar of a session (`15:30`) and the
  next open (`09:30`) sit one slot apart, and both labels used to be drawn on
  top of each other. Session and day-break labels are now placed first and a
  neighbouring label is only drawn when it clears them, so the break stays
  readable. The grid lines and the date labels are unchanged.
- The dashed after-hours price line now appears when quotes come from
  TradingView. TradingView does not report a last-close date, so the market
  phase fell back to "closed" for the whole evening, and the line, its
  session colour, and its price tag were never drawn. The phase now falls back
  to the exchange session calendar the chart already shades with, including
  holidays and early closes.
- The header's `MARKET` stat reports the session instead of only Open or
  Closed, so it reads `Pre-market` and `After hours` during extended trading.

## 0.48.2 — 2026-12-14

### Fixed

- Hourly and four-hour charts now phase their clock grid from the session
  open (09:30 ET, or 04:00 with extended hours) instead of the first bar in
  view. A chart scrolled to the middle of a session used to put its only
  clock line at, for example, 11:30 and leave every 09:30 session open
  unlabelled; the grid now restarts at each open and lines up with every
  daily break.
- If one day in view is missing its opening bar, the phase still comes from
  the earliest open in view, so a single gap cannot shift the rest of the
  grid.

## 0.48.1 — 2026-12-14

### Fixed

- Chart clock lines now sit on bar boundaries, the same position as session
  and day-break markers, so the time grid lines up with daily breaks instead
  of sitting half a slot to their right.
- A clock tick that lands on a session break keeps its time label; the
  stronger break line replaces only the grid line. This keeps the time axis
  labelled at wide zoom levels where day ticks repeat the break dates.

## 0.48.0 — 2026-12-14

### Added

- Scripts now evaluate bar by bar with typed values. `var` keeps state across
  bars, `:=` reassigns a declared variable, and indented `if` / `else if` /
  `else` blocks run only the chosen branch.
- `switch` expressions choose one arm from a list of `case => value` arms,
  with an optional default and either a subject value or boolean cases.
- Type annotations such as `bool`, `int`, `float`, `string`, `color`,
  `line`, `label`, `table`, and `box` are checked against the assigned
  value.
- Single-quoted strings, hex colour literals, multiline expressions that
  continue after an operator, and extra `indicator()` visual arguments are
  accepted.
- Source, input, expression-node, and drawing limits rise to 128 KiB, 128
  inputs, 20,000 nodes, and 48 drawings.

### Improved

- The script editor waits for a short pause before recompiling the source,
  so typing in a long script does not rebuild on every keystroke.

### Notes

- Stateful builtins keep one incremental state per call site, so `sma()`,
  `rsi()`, `atr()`, and the other series functions compose with branches and
  `var`.
- `if` and `switch` evaluate only the chosen branch; `and` and `or`
  short-circuit.
- The full Ultimate reference still needs typed `input.string`,
  `input.color`, and `input.timeframe` controls, `request.security`, tables,
  labels, lines, alerts, and bar colouring. This release is the sequential
  runtime foundation for those features.

## 0.47.0 — 2026-12-14

### Added

- Four native Rust indicators port the reference Ultimate suite:
  **Supertrend** (ATR bands and flip markers), **Ichimoku** (five lines, the
  Kumo cloud, and Tenkan/Kumo signals), **Williams Vix Fix** (signed
  exhaustion histogram), and **Ultimate** (the merged overlay).
- **Ultimate** combines Supertrend, Ichimoku, the 200-bar trend-bias EMA, and
  the confluence markers: gold squares for ALL, cyan crosses for ENTRY, and
  circles for filtered or aggressive WVF reversals. **Strict entries** adds
  the bias EMA, the entry quality legs, and a 4-hour higher-timeframe gate.
- The indicator editor exposes the Supertrend multiplier, the Supertrend
  period, and the Ultimate strict-entry switch.

### Notes

- The native port keeps the reference defaults and math, including the
  Ichimoku 26-bar displacement and the WVF percentile thresholds.
- Pine-only alert conditions, bar colouring, the status table, and the future
  cloud projection are not rendered. The reference script remains in the
  tree as a fixture.
- The Ultimate overlay draws from the loaded bars only, so the Ichimoku cloud
  ends at the newest bar instead of extending into blank future space.

## 0.46.0 — 2026-12-14

### Improved

- The chart can be dragged past both ends of the loaded data. Dragging left
  from the newest candle opens up to one screen of blank future space;
  dragging right past the oldest bar does the same on the left. Hover,
  crosshair, measuring, and drawing hit-testing ignore the blank slots.
- Horizontal zoom keeps the bar under the cursor fixed even when the view is
  panned into the blank space, and zooming at the newest edge still pins the
  latest bar instead of inventing padding.
- Vertical dragging pans the price range even while **Auto** is on. The first
  vertical movement freezes the current range, turns Auto off, and updates the
  toolbar toggle.
- The chart hint and Auto tooltip now describe drag-to-pan in both Auto and
  manual modes.

### Notes

- Padding is a view offset, not extra data: the auto price range, indicators,
  and session shading still use only real bars. **F** returns to the latest
  bars.
- Only one screen of blank space is allowed on each side, so the view cannot
  be lost off the data.

## 0.45.0 — 2026-12-14

### Added

- A **DAY%** column in the Positions dialog: each position's price change
  since the previous close, direction-adjusted so a short reads positive when
  the price falls. Blank when the quote has no previous close.

### Improved

- Spin buttons now render as one compact bordered control with flat **−** and
  **+** halves, instead of inheriting standalone button borders and padding.
  This covers the indicator editor, script inputs, and notification settings.
- The chart grid no longer draws a clock line half a slot away from a session
  or day break. The break marker already draws the stronger line, so the two
  no longer appear as a visible double line.
- **Escape closes every dialog**, installed once in the shared dialog helper
  rather than per window. Sign-in, the keybind capture, and the theme editor
  keep their special Escape behavior.

### Changed

- Refreshed the dependency lockfile to the latest compatible patch versions.

## 0.44.1 — 2026-12-12

### Fixed

- Dialog default sizes are clamped to the monitor that holds the parent
  window. The screener opened at 1380px in 0.43.0, which is wider than a
  1366px laptop screen; it now shrinks to fit and keeps scrolling horizontally
  for any column that does not fit. Other dialogs benefit from the same clamp.
- Added a **Fits a narrow screen** screenshot to the docs.

### Removed

- The dev-only `dev-screener-fundamentals` action, which was only used to
  capture screenshots.

## 0.44.0 — 2026-12-12

### Improved

- Local screener scans reuse recent daily bars from the on-disk bars cache.
  A series is reused when it was fetched within the last 10 minutes and holds
  at least as many bars as the scan needs; only cold or stale symbols make
  network requests, and fetched series are written back. Tweaking a filter
  after a scan therefore costs no bars requests at all.
- The cache is shared by the app and the CLI, so `alpa screen` run repeatedly
  benefits the same way. In a local test a warm scan dropped from about 29
  seconds to about 2.
- A cached series with fewer bars than a scan needs (for example, a shorter
  chart request) is refetched instead of reused, so **1Y%** cannot go blank
  because of a cached short window.

### Notes

- The screener still refreshes snapshots and the most-actives list on every
  scan; only bars are cached.
- Clear the cache from Settings → **CACHE** or with `alpa cache clear`.

## 0.43.0 — 2026-12-12

### Added

- Local screener **6M%** and **1Y%** trailing returns, over 126 and 252
  trading sessions, with `return_6m` and `return_1y` filters and sorts.
- Benchmark-relative returns versus **SPY** for 1M, 3M, 6M, and 1Y
  (`excess_1m`, `excess_3m`, `excess_6m`, `excess_1y`), shown as a
  **1Y/SPY** column and available as filters and sorts. SPY is fetched
  alongside the universe, so it does not need to be a tracked symbol.
- Sort menu entries for 6M, 1Y, and each benchmark-relative window.

### Improved

- The screener dialog opens wider so the full local table is visible without
  scrolling on a typical desktop.
- `ScreenField` moved to its own module so the field list, labels, and
  parsing have room to grow without hitting the file-size limit.

### Notes

- An excess window stays blank unless both the symbol and SPY have enough
  history for it, rather than reporting a partial difference.
- The new fields are local-only; TradingView rejects them, and the dialog
  falls back to a supported sort when the provider changes.

## 0.42.1 — 2026-12-12

### Fixed

- The local screener returned only a handful of rows because a multi-symbol
  Alpaca bars request answers one symbol per page. The client now follows
  `next_page_token` and merges pages, deduplicating by timestamp, so a scan
  covers the whole universe again (150 of 150 symbols in testing).
- A rate-limited (`429`) request is retried longer, with `Retry-After`
  clamped to a 0.5–10 second window, and a failed bars chunk is retried once
  after the rest of the scan instead of silently dropping its symbols.

### Added

- Local scans with the opt-in fundamentals source now show **MKT CAP**,
  **P/E**, and **SECTOR** columns, so the values they can filter and sort by
  are visible.

### Notes

- With fundamentals off, local columns and behaviour are unchanged.

## 0.42.0 — 2026-12-12

### Added

- Opt-in fundamentals source for local screener scans, **Settings → Screener
  fundamentals**. When set to **TradingView (unofficial)**, a local scan fills
  name, market cap, P/E, dividend yield, and sector from TradingView's public
  scanner for the symbols it is about to scan.
- Local scans can filter and sort by market cap, P/E, dividend yield, and
  sector once fundamentals are enabled.
- `alpa screen --provider local --fundamentals tradingview` mirrors the
  setting on the command line; the default is `none`.

### Improved

- Fundamentals are merged after local metrics, so bar-derived price, volume,
  change, RSI, SMA, MACD, 52-week, and return values always win.
- A failed or empty fundamentals lookup becomes a status warning and blank
  fundamentals; the scan still returns every bar-derived row.
- Provider validation is capability-aware (`validate_for_with`); the plain
  `validate_for` stays conservative, so the off state matches 0.41.0.

### Notes

- The setting is persisted in `ui.toml` and defaults to off; existing files
  and unknown values stay off.
- TradingView data is unofficial and may be delayed. Each join is bounded to
  150 symbols in chunks of 100.

## 0.41.0 — 2026-12-11

### Added

- Local screener trailing returns: 1-month (21 sessions) and 3-month
  (63 sessions) percent change, with **1M%** and **3M%** columns plus
  `return_1m` and `return_3m` filters and sorts.
- `off_low` (percent above the 52-week low) with an **OFF LO** column.
- `sma50_vs_sma200` and `macd_cross_up` as local filters and sorts.
- Two local **Trend** options: SMA50 above SMA200 and MACD crossed up.

### Improved

- The local sort menu now includes 1M and 3M return, distance from the
  52-week high and low, MACD histogram, price vs SMA50, SMA50 vs SMA200, and
  MACD cross.
- Switching to TradingView moves a local-only sort to volume instead of
  leaving an invalid query.
- Screener docs cover the new fields, columns, CLI aliases, and the local
  fundamentals limitation.

## 0.40.0 — 2026-12-11

### Added

- `bgcolor()` background shading on price overlays: a condition shades the
  full chart height, any other series shades from that price to the top of the
  chart, and `color` and `offset` work like the other drawings.
- `tr()` true range, using the same gap-aware definition as `atr()`.

### Improved

- Background bands draw behind candles, lines, levels, and markers, count as
  one drawing, and add nothing to the chart legend.
- `plotchar()` now points to `plotshape()` instead of reporting only that it
  is unsupported.
- Compile and evaluation messages for drawings include `bgcolor()`.

## 0.39.1 — 2026-12-11

### Changed

- Internal code cleanup only. No behavior or settings change.

### Improved

- Split the watchlist row builder into `watchlist_row.rs` and the
  `watchlist.delete_symbol` key handling into a helper, taking
  `watchlist.rs` from 800 to 680 lines.
- Moved the portfolio, equity-history, and benchmark update handlers into
  `updates_equity.rs`, taking `updates.rs` from 793 to 683 lines.
- Moved the watchlist quote flush and the one-second account tick out of
  `build()` into `timers.rs`, taking `mod.rs` from 800 to 778 lines.

## 0.39.0 — 2026-12-11

### Added

- Up to three keys per action, edited as binding chips: click a chip to
  replace it, use `+` to add another, and `×` to remove a binding.
- Explicit positions/orders and watchlist pane toggles, with defaults
  `Ctrl+Shift+P` and `Ctrl+Shift+W`. Each opens a closed pane, closes it only
  when it is open and focused, and otherwise focuses it without closing.
- Remappable watchlist-row deletion as `watchlist.delete_symbol`, defaulting
  to `Delete`, while a selected drawing still takes precedence.

### Improved

- Resetting one action restores all of its defaults; reset-all restores every
  action.
- New bindings are checked for conflicts across all keys already assigned to
  an action, and each action is capped at three keys.
- Watchlist deletion is ignored while an editable field has focus, so typing
  `Delete` does not remove rows.

### Notes

- `Delete` is shared by drawing deletion and watchlist deletion; focus decides