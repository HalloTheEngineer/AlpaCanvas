# Evidence-backed research

The singleton **Research** tab runs a bounded, read-only agent over public market
data, records its actions, and saves a cited thesis with local valuation and
factor models. It never submits or modifies an order. Research is experimental and is
not investment advice.

![Symbol selection with recent and watchlist quick picks](research-symbol.png)

![Saved runs and the next-run settings](research-run.png)

![Wide result with a decision brief and factor outlook](research.png)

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
   show status, factor outlook, score, date, and model. The engine line summarises
   provider, model, and credential state; **Edit engine** opens **Settings →
   AI**, where the provider, model, credentials, and model refresh live.
   Horizon offers `5`, `21`, `63`, `126`, and `252` trading-day presets
   above the numeric field, and **Start research** is the primary action at the
   bottom of the card. The trading-day horizon controls both the pillar weights
   and the price model; a calendar-day equivalent is recorded for the news
   window and older views. An empty history explains that the symbol has no saved runs yet
   instead of showing a blank list.
3. **Execution** — a phase pill (`Preparing`, `Searching`,
   `Reading sources`, `Analyzing`, `Synthesizing`, `Scoring`), an elapsed
   timer, an indeterminate progress bar, and **Cancel research** in the card
   header. Each timeline row shows a status glyph, a human title, the time, and
   the recorded detail. Starting a run advances here automatically; completion
   or cancellation advances to Result.
4. **Result** — six tabs: **Overview** (decision brief, factor score, scenario range, and coverage), **Forecast** (two-year price history
   and the forward fan), **Thesis** (summary, bull/bear cases, catalysts, risks,
   warnings), **Score** (pillar z-scores, horizon weights, contributions, and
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
alpa research AAPL --horizon-trading-days 63
alpa research --calibrate
```

In the desktop app, open **Settings → AI**, choose **OpenAI**, **OpenRouter**,
**Ollama (local)**, or **Custom OpenAI-compatible**, then set the base URL and
model. **Refresh models** asynchronously reads the provider's `/models`
endpoint and caches the returned IDs; **Custom model ID** also accepts a model
that is not in that catalog. Add the Finnhub key under **Settings → Market
data**. Then open **New tab → Research**, pick or type a symbol, choose **Start
new run**, choose a **Horizon** in trading days (5–252), set a **Max runtime**
from 1–30 minutes, and choose **Start research**. **Edit engine** opens the same **Settings → AI** page; the run
card itself has no provider controls and always uses the saved configuration
(environment overrides still take precedence).

Remote providers require HTTPS and an API key. Endpoint URLs must not contain
userinfo, query parameters, or fragments. Loopback HTTP is allowed for local
OpenAI-compatible providers, which may omit authentication. Enter a key
in **Settings → AI → API key** to store it with the existing named-secret
backend; the key is never written to `config.toml`, prompts, tool payloads,
logs, or run history. Environment credentials take precedence over saved
keys. Finnhub continues to use **Settings → Market data** or `FINNHUB_API_KEY`.

The Finnhub cache is best-effort and local. Changing `FINNHUB_BASE_URL`
switches to a separate cache file rather than reusing official-endpoint data;
the first run against a different endpoint refetches profiles and metrics.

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

## Rating, coverage, and scoring

The model supplies narrative, evidence IDs, and two structured signals; it
never supplies the score arithmetic. The local `research-score-v2` policy
builds seven deterministic pillars from the Finnhub snapshot:

- **Technical:** 13/26/52-week returns, month-to-date return, relative return
  versus the S&P 500, and distance from the 52-week high. Higher is better.
- **Valuation:** P/E, P/B, P/S, EV/EBITDA, and P/FCF. Lower is better; negative
  or absurd values are treated as missing.
- **Quality:** gross, operating, and net margins, ROE, ROA, current ratio, and
  debt/equity. Higher is better except debt/equity.
- **Growth:** revenue and EPS growth over TTM, the latest quarter, three years,
  and five years. Higher is better.
- **Structured signals:** analyst recommendation balance, average earnings
  surprise, and open-market insider buy/sell balance.
- **Event (LLM)** and **Moat (LLM):** validated `llm_event` and `llm_moat`
  signals from the final model response.

Each metric is standardized cross-sectionally against the symbol plus up to
eight Finnhub peers. A peer whose profile resolves to the same issuer (for
example GOOG and GOOGL) or duplicates another peer's issuer is excluded, so
dual-class listings cannot double-count the target. Values are winsorized to
−3…+3 after applying the orientation. With fewer than five peer values the
policy falls back to a documented neutral level and scale for that metric, so a
thin peer set changes precision but never invents a direction.

A custom `FINNHUB_BASE_URL` gets its own cache file under the Finnhub cache
directory. Loopback mocks, fixtures, and self-hosted gateways therefore cannot
mix snapshots with the official API cache. A pillar z-score is the mean of its
available metric z-scores; its confidence is the share of configured metrics
that were present.

Pillar weights depend on the forecast horizon (trading days) and interpolate
linearly between 5, 21, 63, 126, and 252 days:

| Horizon | Technical | Structured | Fundamental | Event | Moat |
|---|---|---|---|---|---|
| 5 | 35% | 25% | 10% | 25% | 5% |
| 21 | 15% | 30% | 25% | 20% | 10% |
| 63 | 15% | 30% | 25% | 20% | 10% |
| 126 | 8% | 25% | 38% | 12% | 17% |
| 252 | 5% | 15% | 50% | 5% | 25% |

The fundamental weight is split 40% valuation, 35% quality, and 25% growth. The
composite is confidence-weighted, then passed through a bounded transform:

```text
z_comp     = Σ(weight × confidence × z) ÷ Σ(weight × confidence)
coverage   = Σ(weight of pillars with usable data)
confidence = Σ(weight × confidence)
score      = round(100 × tanh(0.65 × z_comp)), clamped to −100…+100
```

Coverage below **60%** produces **Insufficient Data**, not a guessed rating.
The lower threshold than v1 reflects the seven-pillar design: deterministic
pillars alone cover 70% of the configured weight, while missing LLM signals
still reduce confidence and are called out in the warnings. Missing pillars
reduce coverage; there is no separate hidden point deduction.

The **Research score breakdown** shows each pillar's z-score, horizon weight,
confidence, contribution to `z_comp`, metric detail, summary, and evidence
IDs, plus the policy version, horizon, and minimum coverage. A pillar with no
usable data says so instead of displaying a neutral zero.

| Score | Rating |
|---|---|
| 60..100 | Strong Buy |
| 20..59 | Buy |
| −19..19 | Neutral |
| −59..−20 | Sell |
| −100..−60 | Strong Sell |

Changing normalization, thresholds, or weights requires a new scoring version
so older reports remain interpretable. Reports saved with v1 stay readable and
keep their recorded score and factor cards. Full financial statements, detailed
estimate revisions, transcripts, options surfaces, and dedicated sentiment data
are still not supplied; reports warn about these coverage gaps.

### Structured LLM signals

The final response may include up to eight signals:

```json
{
  "pillar": "llm_event",
  "score_raw": 1.2,
  "confidence": 0.7,
  "horizon_trading_days": 63,
  "event_flags": ["guidance_cut"],
  "evidence": ["web:…"],
  "source_doc_hash": "64 hex characters or null"
}
```

`pillar` must be `llm_event` or `llm_moat`; `score_raw` is bounded to
−3…+3, `confidence` to 0…1, and the horizon to 1…252 trading days. Every
signal needs at least one locally known evidence ID, and a one-character typo
is repaired with a warning. Signals whose stated horizon is far from the run's
horizon are down-weighted rather than ignored. A malformed or unsupported
signal is dropped with a warning instead of failing the narrative. Signals absent from an older or
simpler response simply leave the event and moat pillars empty.

## Deterministic price model

Each run stores a mechanical scenario (`price-model-v2`) derived from the
local composite z-score, annualized volatility, effective IC, and the requested
trading-day horizon. The language model never produces the number.

```text
H        = clamp(horizon_trading_days, 5, 252)
σ_H      = σ_annual × √(H / 252)
IC_eff   = Σ(weight × IC) ÷ Σ(weight) over available pillars
E[r]     = σ_H × IC_eff × √N_eff × z_comp
target   = price × exp(E[r])
low/high = price × exp(E[r] ∓ 1.35 × σ_H)
```

- `N_eff` is 2.2: a conservative diversification factor for imperfectly
  correlated pillars.
- `σ_annual` comes from Finnhub's `3MonthADReturnStd` when it is plausible
  (5%…200%). Otherwise the model assumes 30% and says so in the warnings.
- IC priors are technical 0.025, valuation 0.055, quality 0.045, growth 0.040,
  structured 0.045, event 0.040, and moat 0.030 until the calibration ledger
  has enough matured forecasts to replace them.
- The scenario range uses a 1.35σ multiplier. The band gets wider with volatility
  or a longer horizon. It has no established probability coverage.
- The current price comes from Finnhub's `/quote` together with its provider
  timestamp. The price model lists **Quote time** when supplied, and the model
  prompt includes the price and as-of time so a closed-market quote is not
  described as live.
- A stale or undated quote, missing price, composite z or IC, or coverage below the scoring minimum,
  gives **Price model unavailable** with the missing inputs, never a guessed
  target.
- The card shows current price, scenario midpoint, implied move, range, horizon, method,
  inputs, assumptions, and warnings. It is explicitly a scenario, not a
  forecast or investment advice.
- Runs saved before this feature stay readable and state that no price model
  was stored or that the older v1 arithmetic was used.

## Calibration ledger

Every v2 run that produces a price model writes `forecast.json` beside its
report with the run ID, quote time, current price, horizon, score, composite z, target, interval,
volatility, effective IC, `N_eff`, and both policy versions. Nothing is tuned
on the outcome.

```bash
alpa research --calibrate
alpa research --calibrate --json
```

Calibration targets the regular close of the forecast's Nth trading session,
counting after the date the forecast was issued in New York. It uses the shared
NYSE calendar, including recurring holidays and early closes. After a 20-minute
settling period, the command uses Alpaca's last raw IEX minute bar within the
15 minutes before that close. The first resolved outcome is stored in
`outcome.json` beside the forecast, with its source and timestamps. Alpaca
credentials are needed to fetch missing outcomes; stored outcomes can be scored
offline. Returns are raw price returns and are not adjusted for corporate
actions. A missing close stays unscored and can be retried.

Calibration reports the model's return error next to the no-change baseline,
plus direction accuracy, Brier score and realized scenario coverage. It groups
runs by exact horizon and model versions and uses the earliest scored run per
symbol, New York issue date, horizon and policy. Rank correlation requires at
least five distinct symbols issued on the same date under the same policy and
horizon. New outcomes also record a matched SPY return when both benchmark
prices are available: the last completed raw IEX minute before the reference
quote and the target session's close window. Existing outcomes stay immutable;
missing benchmark data does not prevent absolute scoring. These statistics are
indicative when samples are small or overlapping; they do not establish that the
model adds predictive value.

## Decision brief

The Overview separates three questions:

- **Valuation:** How far is the reference price from the estimated base fair
  value? The gap is a price comparison, with no deadline for convergence.
  Weak inputs or a single model make the estimate indicative. If the models
  materially disagree, the brief says so.
- **Outlook:** What do the relative factors show over the selected number of
  trading days? The factor outlook and the scenario range have different
  meanings from fair value. The legacy rating field in JSON is a factor-score
  category for new reports.
- **Evidence:** Can you review the result with current, traceable inputs? The
  brief shows quote time, fiscal period and filing date, and why evidence is
  insufficient or requires review. It includes a linked next check and, if the
  red-team review produced one, a condition that would weaken the thesis.

A quote needs a timestamp from the latest settled US session. After 10:30 ET
while the regular session is open, it must be no more than one hour old.
Stale quotes suppress the valuation comparison and the price scenario. A prior
completed run with the same horizon is compared automatically when available:
the brief separates a change in reference price from a change in estimated
value and marks policy changes.

### Earnings evidence

Webull's guest earnings calendar supplies the next scheduled report and the
last reported quarters: fiscal period, release date and time, actual and
estimated EPS and revenue, estimate date, and the raw EPS ratio. The brief shows
the next report with its estimates and the latest reported EPS, and an earnings
table lists the upcoming event and the recent quarters with their release date,
actual and estimated EPS and revenue, estimate date, and surprise. When a
scheduled event exists, the next check points at that date.

The data is evidence, not a score input. It never changes the factor score,
fair value, or rating by itself. Estimates do not carry a stated GAAP or
adjusted basis, so the basis is recorded as `unconfirmed` and the EPS surprise
is withheld everywhere: the brief says "surprise withheld", saved reports keep
`last_surprise_note`, the CLI JSON and the saved `report.json` omit the
percentage, and the red-team prompt states the reason instead of the figure.
The same rule is applied when an older report is read, so a report written
before the check cannot present a number the GUI would hide. Only a quarter
whose estimate and reported EPS share a confirmed basis keeps its percentage.
A quarter whose estimate
and reported EPS sit on opposite sides of zero is flagged as a sign change,
where a percentage of a near-zero estimate would be meaningless. Estimates
older than 120 days and scheduled events without estimates are called out.
Reported quarters and the upcoming event are saved with the report and added to
the evidence list. When a Finnhub key is configured, the same run fetches the
announced quarters and compares each reported actual with Webull's. A quarter
is matched only on the same listing (share-class separators are normalized, so
`BRK.B` and `BRK B` are one listing), the same fiscal year and quarter, and an
announcement date within 45 days of the release. The match must also be unique:
two different figures for one quarter produce **not verified** with both
figures shown, and an announcement without a listing or with no date is never
paired. Figures are compared at the coarser precision the two sources publish,
so a full cent of difference is a disagreement rather than rounding noise, and
a reported zero and a reported cent stay different.
Each check records both figures, the basis each source states — GAAP basic, GAAP
diluted, adjusted, or **basis unstated** — and a verdict of **sources agree**,
**sources disagree**, or **not verified**. A basis is never inferred: neither
Webull nor Finnhub labels its figure, so both stay unstated. Reported revenue is
compared next to EPS when both sources supply it, with a 0.5% relative margin so
a provider summary that rounds 269.875M to 269.9M still agrees; a larger gap is
a disagreement and both totals stay visible. Revenue is a dollar total, so it
does not carry an EPS basis. The
comparison appears under the quarters table, in the CLI as
`Earnings check: …`, and in the evidence list. It is display-only: agreement
covers the reported figure and never confirms the estimate basis, and nothing
here changes the score, rating, or fair value.

When the run also has SEC company facts, each 10-Q's reported EPS is added as a
filing reference: diluted is preferred and basic is used when diluted was not
filed, and the check states which measure it is. Filings after the run date are
ignored, so a quarter whose 10-Q has not been filed stays **not verified**. A
filing reference also carries the fiscal period end, the filing date, and a link
to the filing index on sec.gov; the GUI shows them under the comparison and the
CLI prints `Earnings citation: …`. The filing's stated basis makes it the
strongest reference available, but a match still only covers the reported
figure: the estimate basis stays unconfirmed.

One worked check, recorded so a later comparison starts from a dated
reference: AAOI's quarter ended 2026-09-30 reported $0.07 GAAP basic EPS and
$269,875,000 revenue in 10-Q accession `0001437749-26-035282`, filed
2026-11-05. Webull's actuals for that quarter match both figures, so the
EPS and revenue comparisons agree; Webull's $0.01 estimate still states no
basis, so no surprise percentage is shown for it.

With `ALPA_WEBULL=earnings`, the 1D and 1W charts also mark
the same quarters on their session dates, next to dividend ex-dates and split
ratios; see [`chart.md`](chart.md#earnings-and-corporate-action-markers). The
corporate-action rows are filtered to the requested ticker id, so a response
that names another listing is dropped instead of decorating this one.
A brief saved before the basis check is shown without its
surprise percentage and says the brief predates the check; the saved file is
left as it was.

![Decision brief with the next earnings estimates](research-earnings.png)

Webull guest data is off unless it is opted into. Set `ALPA_WEBULL=on` to
enable it, or name capabilities (`ALPA_WEBULL=earnings`, `ALPA_WEBULL=search`,
`ALPA_WEBULL=quotes`, `ALPA_WEBULL=history`, `ALPA_WEBULL=screener`,
`ALPA_WEBULL=movers`); without
the variable research
makes no Webull request. The `earnings` capability also covers the dividend
and split markers, which come from the same guest calendar. `alpa webull lookup`
prints every exact-symbol listing with its exchange, currency, and security
type, and reports when the symbol is ambiguous instead of guessing;
`alpa webull search` lists the guest matches. Offline checks point the guest
client at a local server with `ALPA_WEBULL_BASE`; the override is test-only and
carries no credentials, because these routes take none. A cached response keeps its
original fetch time, saved as `fetched_at` on the earnings evidence, so an old
cached schedule is not presented as a fresh one. `alpa webull quote SYMBOL...`
prints one snapshot per resolved listing with the source, the provider trade
time, and its age; `--json` adds `fetched_at`, `quote_at`, and any `missing`
ticker ids. The endpoint states a trade time but not a delay or session, so a
snapshot is display-only: it is not used for alerts or fair-value comparisons
yet. Ambiguous listings are skipped with a message rather than picking one.
`alpa webull bars SYMBOL --interval day|week` prints verified guest history:
400 daily bars (about 1.6 years) or 400 weekly bars (about 7.7 years), ascending,
with the exchange timezone and the fetch time. Intraday types are not offered
because the guest route answers them with a single bar. Bars are calculated
close prices and appear split-adjusted: the week before NVDA's 10:1 split and
TSLA's 3:1 split stays within a few percent of the week after, where unadjusted
bars would be 10x or 3x apart (`cargo test -p alpa-webull -- --ignored history`
rechecks both anchors). `alpa webull screen` filters the anonymous U.S. screener
by **price**, **market capitalization**, and **volume** — the only rule ids
verified against a live response, since the guest route silently ignores an id
it does not know. It prints one row per listing (symbol, exchange, last close,
change, market cap, session volume), then `N rows of M matching listings` so
loaded rows are never presented as the whole result. Rows are the highest market
caps matching the filters. `--distribution price|market-cap|volume` adds the
provider's own histogram: its buckets describe the listings that pass the other
filters, the distributed filter is excluded, and `--json` reports the bucket
total so the scope is explicit. The guest query always answers from the top of
the sorted result, so there is no page cursor: `--limit` is capped at 500 rows
and the printed total says what is left unshown. Filters, counts, and distributions use the same
rule map, and a cached page keeps its original `fetched_at`. With
`ALPA_WEBULL=history`, **1D** and **1W** charts
fall back to these bars when the primary provider has no usable series; the
fallback is labelled, never mixes providers, and never feeds indicators or
returns. Early closes, daylight-saving boundaries, and missing bars still need
their own check. The
endpoints are anonymous and undocumented, so the release notes ask whether
automated retrieval, caching, and display are permitted before this becomes a
default. A Webull failure adds
a warning and leaves the rest of the report intact. The same calendar fills the
watchlist **Next** column and drives
[earnings reminders](alerts.md#earnings-reminders).

## Fair value

Fair value is calculated from SEC annual filings, macro data and peer metrics.
The current quote is used for the comparison, not as a growth assumption. The
writer and reviewer receive the same saved evidence, including the valuation
inputs and assumptions.

### Free data sources

Only free data is used; there is no vendor key:

- **SEC EDGAR XBRL** (`data.sec.gov` company facts): annual 10-K revenue,
  margins, tax, capex, depreciation, cash flow, equity, cash, debt, shares,
  dividends. Facts filed after the run date are ignored, so a historical run
  stays point-in-time. Quarterly 10-Q EPS (basic and diluted) is read from the
  same payload only as an earnings-check reference; it is never a valuation or
  scoring input.

Set one contact string before the first research run:

```bash
export ALPA_DATA_USER_AGENT="Your Name you@example.com"
```

EDGAR rejects clients without a contact and FRED's edge rejects unidentified
clients, so both free-data clients send this User-Agent. The SEC-specific
`ALPA_SEC_USER_AGENT` still works as a fallback. Without a contact the report
states that fair value is unavailable and shows the factor outlook separately.
- **FRED CSV** (`fred.stlouisfed.org`): 10-year Treasury, 10-year breakeven,
  Baa credit spread, CPI, real GDP, unemployment, and VIX. The same
  `ALPA_DATA_USER_AGENT` contact string applies.

Both clients cache responses under `~/.cache/alpacanvas/sec` and
`~/.cache/alpacanvas/fred`. Cached reads keep runs reproducible and offline
reports honest; stale responses are refreshed by age.

### Triangulation

Three models are computed and blended:

| Model | Weight | Inputs |
|---|---|---|
| Discounted cash flow | 45% | Five-year FCFF forecast, Gordon terminal value |
| Residual income | 30% | Trailing ROE fading to cost of equity, clean-surplus book |
| Peer multiples | 25% | Median P/E, EV/EBITDA, and P/FCF of the peer set |

If a model cannot be computed — no positive revenue, no positive earnings,
fewer than three usable peers, or an equity book under 20% of market value
(buyback-heavy companies where clean surplus stops holding) — its weight is
dropped and the remaining weights are renormalized. The report names the skipped
model and its reason, for example “Discounted cash flow skipped: trailing
operating margin leaves no positive terminal earnings”.

When every primary model is missing and at least five peers report a
price-to-sales multiple, a **sales multiple fallback** values trailing revenue.
It prefers the snapshot's trailing-twelve-month revenue per share over the
latest 10-K, is labelled as a fallback, caps confidence at 45%, gets a wider
band, and warns that it ignores margins. Loss-making growers therefore get a rough
absolute anchor instead of only a relative score.

Growth fades from the trailing five-year revenue CAGR (clamped to −5%…+20%) to
terminal growth over a ten-year explicit forecast. Operating margin, tax rate, capex, and depreciation use the
three most recent annual periods, or documented fallbacks. Working capital is
assumed at 2% of revenue growth, and the card says so.

### Discount rate and macro

The cost of equity is the risk-free rate plus beta times the equity risk
premium plus a small-cap premium. The equity risk premium starts at 5% and
widens with credit spreads and the VIX, clamped to 3.5%…7.5%. WACC blends that
with an after-tax cost of debt built from the risk-free rate plus the Baa spread.

FRED also sets the macro regime — **Neutral**, **High rates**, **Risk-off**, or
**Disinflation**.
Terminal growth is breakeven inflation plus real GDP growth, clamped to
1.5%…4.5% and always at least 2 points below WACC. When the 10-year Treasury is unavailable, WACC uses a 4%
fallback and says so.

Each FRED series carries the date of its newest observation, and the card shows
the oldest of those dates as "inputs through". A daily series more than ten days
behind, a monthly one more than sixty, or a quarterly one more than a hundred and
fifty adds a staleness warning to the report. A cached series is still used while
FRED is unreachable, but only for a week; past that the run reports the provider
error rather than valuing on month-old rates. Missing inputs read as **n/a** on
the card instead of 0.00%.

### Confidence and scenarios

The card shows the base value, the range across models and policy uncertainty,
the gap to base fair value, WACC, model weights, and available DCF stress tests.
Bear and bull tests change revenue growth by 2 percentage points, operating
margin by 20% relative to base, and WACC by 1 percentage point. They are
conditional scenarios without assigned probabilities. The decision brief
identifies the largest adverse change when each input is varied separately.

Missing cash or debt rules out DCF and EV/EBITDA; DCF also requires positive
reported operating income and a positive historical margin. The app lists model
omissions and notable defaults. A single-model or sales-only estimate is
indicative, and high dispersion is called out. Model confidence describes input
quality, not the chance of a profitable decision.

### Red-team review

After the thesis is parsed, one bounded adversarial call reviews it against the
collected evidence and the final local models. It flags unsupported claims,
missing evidence, the weakest valuation assumption, and what would weaken the
thesis. The call gets a
4,000-token budget and is retried once with 6,000 tokens when the reply is empty
or malformed and enough finalization time remains. Malformed or empty reviews are
skipped with a warning that names the reason, including an empty response and
its finish reason. Every attempt records a `debate_completed` event so a saved
run explains a missing review. The review is stored with the report and shown in
the Thesis tab. Material objections qualify the decision brief; they do not
change the locally computed valuation.

![Red-team review in the thesis tab](research-debate.png)

### CLI and schema

`alpa research --json` includes the shared `decision` brief plus the detailed
models, evidence, and review. Schema **5** adds the brief, Webull earnings
evidence, and the saved market, SEC, and FRED inputs for the run; `fair-value-v2` versions the new valuation
policy. Earlier reports remain readable and get a conservative brief from the
fields they saved. Existing JSON fields remain available for older consumers.

Fair value here is a policy output, not advice. It covers US large caps with
annual filings; it has no guidance, segment detail, transcript, or estimate
revision data, and it does not track restatements. A recently reorganized
issuer can map to a new registrant that has filed only 10-Qs, in which case the
report says annual fundamentals are unavailable and still shows the factor outlook.

## Forecast chart

The **Forecast** tab shows two years of daily closes ending at the run's quote
time and a forward fan for the saved price model. The history comes from the
same TradingView guest history the chart tab uses; if it is unavailable, the
fan is drawn on its own.

![Research forecast fan with history and analyst overlay](research-forecast.png)

- The **solid median** and shaded **scenario range** are read directly from the
  stored price model. The chart does not recalculate a target.
- The y-axis switches to a log scale when the interval spans about 3× or more.
  When the scenario range is very wide — a log half-width above 0.60 or a high/low
  ratio above 4× — the card shows **Very wide — low precision** instead of
  implying a precise target.
- The current price marker and forecast start are anchored to the run's quote
  time, not to today. Reopening an old report therefore shows the forecast from
  that report's date.
- **Dashed lines** are analyst consensus when the configured Finnhub plan
  includes `/stock/price-target` (a premium endpoint): low, mean, and high
  targets plus the analyst count. If the endpoint is not available, the chart
  keeps the model fan and states that analyst consensus needs a premium plan.
- A **dashed fair-value line** and shaded band appear when the report stored a
  deterministic fair value, so the price fan can be read against intrinsic
  value instead of only against yesterday's price.
- The chart is read-only and visualization-only. It does not change the score,
  rating, price model, or fair value.

## Report, evidence, and raw output

The result is organized as tabs. **Overview** leads with the decision brief, the signed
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

Each substantive thesis paragraph, risk and catalyst must include an exact
inline citation. A citation proves that the item exists; the red-team review
checks whether it actually supports the statement. Incomplete or ungrounded
narratives do not feed model-generated signals into the factor score. The
numerical evidence remains available if narrative generation fails.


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
first actionable cause — an uncited claim, exhausted search budget, or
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
