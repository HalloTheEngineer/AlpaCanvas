# Evidence-backed research

The singleton **Research** tab runs a bounded, read-only agent over public market
data, records its actions, and saves a cited thesis with a deterministic local
rating. It never submits or modifies an order. Research is experimental and is
not investment advice.

![Symbol selection with recent and watchlist quick picks](research-symbol.png)

![Saved runs and the next-run settings](research-run.png)

![Wide result with rating, price model, and reasoning](research.png)

![Narrow Research result](research-narrow.png)

## Guided flow

The Research tab is a four-step flow instead of one panel that shows everything
at once. Content is centred inside a 1200-pixel column so wide monitors do not
stretch a label away from its control. The stepper is a connected progress bar:
finished steps stay clickable, the active step shows the symbol
(`1 Symbol · NBIS`), and steps that cannot be visited yet are disabled.

1. **Symbol** — enter a plain symbol or choose a compact ticker chip from
   recent research and the current watchlist. A chip with saved runs counts
   them (`NBIS · 2 runs`). Below the chips, **Recent runs** lists the newest
   runs across every symbol so a returning reader can open a report in one
   click. Continue only validates the symbol; it starts nothing.
2. **Run** — choose a saved run for that symbol or start a new one. Saved runs
   show status, rating, score, date, and model. The engine line summarises
   provider, model, and credential state; **Edit engine** opens **Settings →
   AI**, where the provider, model, credentials, and model refresh live.
   Horizon offers `90 days`, `180 days`, and `365 days` presets above the
   numeric field, and **Start research** is the primary action at the bottom of
   the card. An empty history explains that the symbol has no saved runs yet
   instead of showing a blank list.
3. **Execution** — a phase pill (`Preparing`, `Searching`,
   `Reading sources`, `Analyzing`, `Synthesizing`, `Scoring`), an elapsed
   timer, an indeterminate progress bar, and **Cancel research** in the card
   header. Each timeline row shows a status glyph, a human title, the time, and
   the recorded detail. Starting a run advances here automatically; completion
   or cancellation advances to Result.
4. **Result** — five tabs: **Overview** (rating, **−100…+100** gauge, price
   scenario bar, confidence and coverage), **Thesis** (summary, bull/bear
   cases, catalysts, risks, warnings), **Score** (factor contributions and
   policy), **Evidence** (filterable explorer), and **Details** (execution log,
   telemetry, run details, raw model output). Tabs replace one long page, so
   each concern fits without scanning every other section. **Repair
   narrative**, **Previous runs**, and **New research** sit on the tab row.

Reopening the tab shows an active run in Execution, otherwise the last displayed
result, otherwise symbol selection. A fresh panel always starts at symbol
selection. Runs are never resumed automatically, so no cloud spending starts
without an explicit action.

The run step splits into two columns once the content area is at least 1100
pixels wide and stacks below that. Provider connection text
distinguishes **not tested**, **checking**, **reachable after /models refresh**,
and **failed**. Estimated cost, context window, and token limits show **Not
supplied** until reliable metadata exists; the app does not guess them from a
model ID.

Every run uses the configured provider and Finnhub; there is no offline or
sample data path. Without credentials a run fails with a configuration error
that points at **Settings → AI** and **Settings → Market data** instead of
producing a placeholder report.

## Quick start

Configure the provider and Finnhub once, then run:

```bash
alpa research AAPL
alpa research AAPL --json
alpa research AAPL --list
alpa research AAPL --list --json
alpa research --prune --dry-run
alpa research AAPL --web-search --max-minutes 5
```

In the desktop app, open **Settings → AI**, choose **OpenAI**, **OpenRouter**,
**Ollama (local)**, or **Custom OpenAI-compatible**, then set the base URL and
model. **Refresh models** asynchronously reads the provider's `/models`
endpoint and caches the returned IDs; **Custom model ID** also accepts a model
that is not in that catalog. Add the Finnhub key under **Settings → Market
data**. Then open **New tab → Research**, pick or type a symbol, choose **Start
new run**, set a **Max runtime** from 1–30 minutes, and choose **Start
research**. **Edit engine** opens the same **Settings → AI** page; the run
card itself has no provider controls and always uses the saved configuration
(environment overrides still take precedence).

Remote providers require HTTPS and an API key. Endpoint URLs must not contain
userinfo, query parameters, or fragments. Loopback HTTP is allowed for local
OpenAI-compatible providers, which may omit authentication. Enter a key
in **Settings → AI → API key** to store it with the existing named-secret
backend; the key is never written to `config.toml`, prompts, tool payloads,
logs, or run history. Environment credentials take precedence over saved
keys. Finnhub continues to use **Settings → Market data** or `FINNHUB_API_KEY`.

For headless use, configure the same provider in the environment and then run:

```bash
export ALPA_LLM_BASE_URL=https://provider.example/v1
export ALPA_LLM_MODEL=your-model
export ALPA_LLM_API_KEY=your-provider-key
export FINNHUB_API_KEY=your-finnhub-key
alpa research AAPL --max-minutes 15
```

`OPENAI_BASE_URL`, `OPENAI_MODEL`, and `OPENAI_API_KEY` are fallback names;
`ALPA_LLM_*` takes precedence. `ALPA_LLM_PROVIDER` can select `openai`,
`openrouter`, `ollama`, or `custom`. `--model` overrides the configured
model. Explicit Research endpoint/model selections win over environment and
saved values for that panel; an untouched Research panel lets the worker
resolve the latest saved/environment configuration when the run starts.
Environment API keys always override saved keys. Non-secret provider, endpoint,
model, and cached model IDs live in `config.toml` under `[ai]`, not in `ui.toml`.

**Public prompts, market data, and retrieved research content are sent to the
configured provider. API keys and other secrets are not placed in prompts,
tool payloads, event history, or reports.** Provider errors redact the
configured bearer token. Finnhub continues to use its existing scrubbed client
and secret storage. Cloud activation can incur provider charges; starting a run
always requires an explicit action.

### Curated source reading and search status

Set a comma-separated allowlist to enable curated HTTPS source reading:

```bash
export ALPA_RESEARCH_SOURCES='sec.gov=SEC, investor.example.com=Issuer relations'
```

Each entry is `domain=Label`; the label is optional. Exact domains and their
subdomains are allowed. URLs must be credential-free HTTPS on port 443.
Redirects are revalidated, DNS results must be public and are pinned for the
connection, proxies are disabled, and rate, byte, character, and redirect limits
apply. Source text is untrusted data; obvious instruction-override content is
withheld.

### Web search (Brave)

Cloud runs can optionally use **Brave Search**. Save the key in **Settings → AI
→ Web search**, or provide `ALPA_WEB_SEARCH_API_KEY` / `BRAVE_SEARCH_API_KEY`;
`ALPA_WEB_SEARCH_PROVIDER=brave` overrides the saved provider. The key uses the
named secret backend and never enters prompts, evidence, logs, or history.

The per-run **Web search** toggle in step 2 is **off by default**. Search
returns public HTTPS results only, with at most twelve queries per run and one
request per second. Titles and snippets are untrusted; instruction-like content is
withheld. Search results are recorded as **Web search** evidence, while
`read_source` remains restricted to the `ALPA_RESEARCH_SOURCES` allowlist.

## Rating, coverage, and scoring explanation

The model supplies narrative and evidence IDs, never score arithmetic. The
local `research-score-v1` policy currently uses two equally weighted factors:

- **Analyst sentiment:** strong buy = +1, buy = +0.5, hold = 0, sell = −0.5,
  strong sell = −1, normalized to −100..100. Confidence rises with the number
  of ratings, capped at ten.
- **Earnings surprises:** the mean of up to four recent EPS surprise percentages
  is multiplied by five and clamped to −100..100. Confidence is the number of
  usable quarters divided by four.

Factor contributions use `weight × confidence`. Coverage is the available
fraction of configured weight; the default minimum is 75%. Lower coverage
produces **Insufficient Data**, not a guessed rating. Final scores are rounded
and clamped to −100..100:

```text
score = Σ(value × weight × confidence) ÷ Σ(weight × confidence)
confidence = coverage × average factor confidence
```

Missing factors reduce coverage; there is no separate hidden point deduction.
The report's **Research score breakdown** shows each recorded factor's value,
weight, confidence, effective weight, arithmetic point contribution, summary,
and evidence IDs. It also shows the policy version and minimum coverage. The UI
does not invent Fundamentals, Valuation, Growth, or Risk scores when those
structured factors were not supplied.

| Score | Rating |
|---|---|
| 60..100 | Strong Buy |
| 20..59 | Buy |
| −19..19 | Neutral |
| −59..−20 | Sell |
| −100..−60 | Strong Sell |

Changing normalization, thresholds, or weights requires a new scoring version
so older reports remain interpretable. The price model has its own version
(`price-model-v1`) so target arithmetic can change without invalidating the
rating. Full financial statements, detailed
estimate revisions, transcripts, and dedicated sentiment are not currently
supplied; reports warn about these and other coverage gaps.

## Deterministic price model

Each run stores a mechanical price scenario (`price-model-v1`) derived from the
local score, confidence, the requested horizon capped at 365 days, and the
latest quote when the provider supplies one. The language model never produces
the number.

```text
years          = min(horizon_days, 365) / 365
horizon_factor = √years
expected       = (score / 100) × 0.30 × horizon_factor × confidence
target         = price × (1 + expected)
dispersion     = clamp(0.05 + 0.20 × (1 − confidence) + 0.10 × factor_spread/100, 0.05, 0.35)
range          = min(target × (1 − dispersion), price) … max(target × (1 + dispersion), price)
```

- The balanced calibration caps the implied annual move at 30% and widens the
  range with lower confidence and disagreement between factors.
- The current price comes from Finnhub's `/quote` together with its provider
  timestamp. The price model lists **Quote time** when supplied, and the model
  prompt includes the price and as-of time so a closed-market quote is not
  described as live.
- Missing price, score, or confident factors, or coverage below the scoring
  minimum, gives **Price model unavailable** with the missing inputs, never a
  guessed target.
- The card shows current price, target, expected move, range, horizon, method,
  inputs, assumptions, and warnings. It is explicitly a scenario, not a
  forecast or investment advice.
- Runs saved before this feature stay readable and state that no price model
  was stored.

## Report, evidence, and raw output

The result is organized as tabs. **Overview** leads with the rating, the signed
score on the real **−100…+100** scale, and a gauge that marks where the score
falls. The **price model** draws a range bar with low, current, target, and high
markers next to the mechanical scenario, so the target and its range are read
in one glance instead of from three lines of text. The data-source banner is a
compact pill beside the title; its full text is in the tooltip and at the top of
**Details**. **Thesis** holds the narrative and limitations. **Score** explains
the deterministic factor contributions. **Evidence** holds the filterable
explorer, where each item exposes its ID, kind, source, title, timestamps,
summary, original URL when supplied, and raw metadata.

### Citations

Research narratives cite evidence inline. Instead of printing the raw ID
(`[finnhub:profile]`, `[web:380eaacb3d7c590a]`), each citation is numbered in
first-appearance order and rendered as a small raised link, so a paragraph with
ten sources stays readable. Back-to-back citations are comma-separated.

Clicking a number opens a popover with the evidence title, source, kind,
publication date, summary, and original URL. **Open in Evidence** switches to
the Evidence tab, filters to that one item, highlights it, and shows a
clearable **Showing citation …** marker; changing the evidence filters clears
that focus. A citation the model invented is numbered in the warning tone and
is not clickable, which keeps hallucinated references visible without pretending
they resolve.

A citation that differs from exactly one known evidence ID by a single character
is treated as a typo and corrected in both the ID list and the narrative, with a
warning naming the correction. Ambiguous or distant IDs stay unknown. This
keeps a one-character hash typo from turning an otherwise valid report into an
Incomplete one.

**Inline citation matched** means the evidence ID occurs in the report narrative
and matches a local evidence item. It does **not** mean the underlying source or
claim has been proven true. Items not cited inline are labeled as available
evidence rather than verified.

**Run details** retains the run ID, creation/completion timestamps, horizon,
deadline, scoring policy, token usage, last-response latency, and TTFT/TPS when
supplied. Whole-run duration is calculated from creation to completion; it is
not confused with the last model response's latency. Run details and **Raw
model output** are collapsed disclosures in **Details**; each one can be opened
in a resizable overlay window, so long JSON and telemetry stay readable without
stretching the page. Raw output and raw evidence metadata are explicitly
untrusted.

**Execution log** in **Details** opens an action view of the saved run events,
grouped by agent step. Model cards show the emitted text, token usage, and any
reasoning the provider returned under a collapsed **Thinking** block. Tool
cards show the call ID, pretty-printed arguments, and structured results:
search rows, read-source metadata and text, or generic JSON. Large arguments and
results open in a second overlay, and failed calls and warnings keep their
status tone. Hidden chain-of-thought is not requested; providers that do not
return reasoning simply omit the **Thinking** block. The developer-log JSON in
the Execution step remains available for raw inspection.

![Execution log action view with model text and tool calls](research-actions.png)

## Deadlines, cancellation, and local history

A run has a configurable **1–30 minute** hard deadline (30 minutes by default),
set with **Max runtime** in the Research tab or `--max-minutes` in the CLI. Up
to 60 seconds (or 10% for shorter configured runs) is reserved for finalization.
Cancellation, deadlines, step/tool limits, provider failures, and invalid
citations save an appropriate `Cancelled`, `Timed out`, `Incomplete`, or
`Failed` report whenever the run was created. An Incomplete report names the
first actionable cause — an unknown citation, exhausted search budget, or
missing thesis section — before the generic coverage notes. **Repair narrative**
revalidates the saved output locally and only marks the report Completed when
that validation passes. The GUI permits one active run
across Research tab recreation to bound cloud spending; saved runs for the same
asset coexist and can be loaded while another run is finishing.

Runs are stored under `$ALPA_RESEARCH_DIR`, or
`$XDG_DATA_HOME/alpa/research` / `~/.local/share/alpa/research` by default:

```text
RESEARCH_ROOT/SYMBOL/RUN_ID/
  context.json     immutable run configuration
  events.jsonl     append-only live actions
  history.json     initial and partial/full LLM messages
  market.json      public market snapshot
  report.json      latest report
  snapshot.json    atomically replaced combined snapshot
```

Linux directories are mode 0700 and files are mode 0600. Events are append-only;
other files use atomic replacement. Runs are never automatically resumed after
a restart.

### Retention

Deletion is manual. **Settings → System → Research storage** shows the run
count, symbol count, and disk usage, and prunes after a two-step confirmation.
```bash
alpa research --prune --dry-run          # report only
alpa research --prune                    # keep newest 100 per symbol and 365 days
alpa research --prune --keep 50 --days 180
```
Pruning removes runs older than the day limit or beyond the newest N per
symbol, whichever applies, and never follows symlinks. The GUI protects the run
currently displayed in the Research panel; CLI pruning has no active panel.

## Verification

- **2026-12-24 — cloud + Finnhub baseline.** AAPL, 90-day horizon,
  `deepseek-v4-1-flash-1017`, 1 model step, 0 tool calls, 8,756 tokens, 5.2 s.
  Completed, Buy, score 24. A real quote of 342.43 produced a 90-day target of
  354.67 (range 332.11–377.23), 26 evidence items cited, and no credential
  markers appeared in the saved report, events, history, or market snapshot.
- **2026-12-24 — APLD repair and budget check.** The earlier Partial APLD
  report was repaired from its saved output (Completed, 10 risks, 7 catalysts)
  without another model call. A fresh Brave-assisted run then completed with 14
  tool calls, 121,386 tokens, 87 Web search items, a real 11.66 quote, and a
  11.26 target. It hit the 12-query budget, which now returns a soft finalize
  warning instead of a tool failure.
- **2026-12-24 — Brave-assisted cloud run.** AAPL, 90-day horizon,
  `deepseek-v4-1-flash-1017`, 4 steps, 6 tool calls, 45,412 tokens. Completed,
  Buy, score 24. Real quote 343.46 produced a 90-day target of 355.74 (range
  333.11–378.37). The run recorded 48 Web search evidence items, 27 cited inline,
  and no credential markers appeared in the report, events, history, or market
  snapshot. Query use stayed within the per-run search budget.

## Execution timeline and activity scrolling

**Research execution** converts structured events into a readable timeline:
initialization, model requests/responses, evidence tools, warnings, failures,
and finalization. Each row shows a status glyph, a human title, the time, and
the tool/call ID or token/latency detail when recorded. Model responses and the
agent's final message appear as short summaries; their raw text stays in the
developer log. The complete raw JSON log sits in a collapsed **Developer logs**
disclosure that can be opened full-size in an overlay window, so per-event data
is not repeated in every row.

Active history follows new events while you remain at the bottom. Scrolling
into older events pauses following and shows a **New events** counter without
moving your reading position. **New events** or scrolling back to the bottom
resumes following. Selecting another saved run does not pull you back to an
active run unless you explicitly select it.

## Verification

```bash
cargo test -p alpa-llm -p alpa-agent -p alpa-research
cargo check -p alpa --no-default-features
tools/ui/ai-settings-smoke.sh
tools/ui/research-smoke.sh
```

The real-GTK suites cover completed runs against loopback provider and
Finnhub stubs, two coexisting saved runs,
reload after closing the tab, report/rating rendering, per-run deadlines,
scroll pause/counter/resume behavior, history search/rating filters, evidence
filtering, collapsed raw logs, result tabs, the score gauge, the price-scenario
bar, disclosure state, the telemetry overlay, quick-pick run counts, recent
runs, and a real 900×760 narrow restart. AI Settings
covers persistence, catalog/custom model switching, loopback model discovery,
and stale refresh invalidation. UI tests use only loopback stubs and never make
a paid request or contact a real provider.
