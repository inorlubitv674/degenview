# EGM Consolidated Review — PYPSX venue (`arena/0866504a-degenview`)

**Reviewed**: PYPSX (pythsx.com) stock venue — grammar, candles, quotes, symbol search,
keychain credentials, Settings page, logos, i18n, changelog, tests. Branch diff: 57 files,
~790 insertions across `crates/market-core`, `crates/market`, `src/`, `assets/`, `changes/`.

**Protocol**: EGM Goldfish Review Protocol (Stages 5–9, Consolidated, Uninterrupted flow).

## Declaration — this is NOT a Goldfish review

This harness has no subagent/ephemeral-reviewer tool, so the consolidation model was not run in a
fresh context. The review below was produced **in the same context that authored the code**.
Consequences: (1) authored-by-reviewer bias is likely — patterns that felt correct while writing
them are the same patterns that look correct now; (2) "surprise" is unreliable; I cannot forget
undocumented intent. Mitigations applied: re-verification against upstream sources (live API
captures, trait definitions, fixture tables) rather than against memory, adversarial re-reading of
every edited module's tests for assertion/behavior mismatches, and independent double-checking of
the i18n catalog diff against the source msgids. Treat confidence levels accordingly.

## Review execution mapping

| Stage | How it ran |
|---|---|
| 5 — Scope capture | Full branch diff read module-by-module; scope = one venue addition plus its test, UI, and i18n surface. |
| 6 — Adversarial reading | Every `pypsx` module re-read against its asserted tests; all 16-site `match source` sweep re-grepped; pinned fixture rows shape-checked. |
| 7 — Behavior verification | Worked examples traced end-to-end (see below) against recorded upstream API responses and repo fixtures. No compile possible (see F0). |
| 8 — Root-cause reasoning | Each defect traced to the exact decision that caused it, not the symptom. |
| 9 — Findings + verdict | Table below. |

## Behavior walkthroughs (Stage 7)

1. **Symbol parse** — `" ogdc "` → trim → `pypsx_ticker` (1–6 ASCII uppercase letters) →
   `Listing::spot(Pypsx)` + `"OGDC"`; pinned `PYPSX:OGDC` key. Fixture rows in
   `grammar/pinned.rs` (EXPECTED 635–637, FACETS 838–840, PAIRS 926–929, UNTRIMMED 1029,
   STORED_KEYS, CAN_READ 115) all carry the Pypsx row with the asserted outputs.
2. **Credentials** — Settings saves key id + secret into `PypsxCredentialsStore` (OS keychain item,
   Alpaca-shaped pair store); `KeychainCredentials::pypsx()` → `pypsx_credentials_with(store, env)`;
   env fallback `DEGENVIEW_PYPSX_KEY_ID`/`DEGENVIEW_PYPSX_SECRET_KEY`. The paper key id the owner
   supplied appears only in the user's message and the OS keychain — never in the repo, tests, or
   logs (fixtures use `"key-id"`/`"secret"`).
3. **Quote round** — `fetch_quotes` asks the store once, then one `GET /market/snapshot/{symbol}`
   per symbol (≤10 per call), `Retry::Never`, headers `PYPSX-API-KEY-ID`/`PYPSX-API-SECRET-KEY`/
   `x-trading-mode: paper`; `current|price`, `change`, `change_pct` → `change_basis =
   PreviousClose`; 5 s refresh / 45 s max age (PSX quotes are trades at market hours).
4. **Candles** — daily `GET /historical/{symbol}?interval=1d&start&end&limit`, intraday
   `GET /api/v1/market/historical-intraday?symbol&from&to&interval`; both parse shapes the live
   API was observed to return; bars keyed to UTC days via `FoldPlan::shape_since`, closed `[..., )`;
   natives `[1m, 1h, 1D]`; `Retry::Transient` (the upstream 502s).
5. **Search** — `GET /symbols` (bounded, `Retry::Transient` since the endpoint 502s) cached as
   `Caching::Never` per session; `Found::ranked` with `Cut::First(WIDE_HITS)` on the wide path.

## Findings

| # | Severity | Finding | Status |
|---|---|---|---|
| F0 | 🔴 blocking | **Nothing was compiled or tested.** This sandbox has no Rust toolchain; every line was hand-wired against the repo's APIs. Across ~3,000 changed/added lines the probability of at least one compile error or failing test is high. `cargo test --lib`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` must run on a machine with Rust before merge. | Open — cannot fix here |
| F1 | 🟡 fixed in review | `search.rs::related` excluded only Alpaca from the cross-venue "also trades as" probe; a Pypsx hit like `OGDC — Oil & Gas…` would have been looked up on crypto venues and shown junk cross-listings. | **Fixed** — `matches!(Alpaca \| Pypsx)` |
| F2 | 🟡 fixed in review | `pypsx/quotes.rs` test `a_404_names_an_unknown_symbol…` asserted `fetch(..).unwrap_err().kind`, but per-symbol HTTP refusals in `fetch_quotes` are collected into `Outcome.failed`, not the outer `Err` — the test would have panicked. | **Fixed** — asserts `outcome.failed[0].1.kind` |
| F3 | 🟠 UX | `assets/source_logos/pypsx.svg` is a **drawn stand-in** (teal rounded rect + white chart line), not PYPSX's real mark: no official logo was reachable from the sandbox. Per `docs/source-logos.md` the owner's artwork should replace it before release. | Open — needs owner asset |
| F4 | 🟠 behavior | `MarketHours::for_source` falls through to `Continuous` for Pypsx, so the symbol detail says "Open 24/7" and the freshness evaluator never marks PSX rows `MarketClosed`. PSX trades ~09:32–15:30 PKT Mon–Thu (with holidays). Correct fix needs a PSX session/holiday calendar — deliberately out of scope here (same class as the Oanda grid gap), but the "Open 24/7" label is misleading. | Open — recorded |
| F5 | 🟡 behavior | `evaluate_freshness` MarketClosed handling is Alpaca-only; outside PSX hours a stale trade shows as live for up to the 45 s max age. Same root as F4. | Open — recorded |
| F6 | 🟡 decision | PYPSX is wired **paper-only** (`x-trading-mode: paper` hardcoded; Settings says "paper keys"). Matches the request explicitly ("Environment PAPER", paper key `PK_…`); live mode would need an environment switch like Oanda's. | Recorded |
| F7 | 🟡 decision | `Caching::Never` for the symbols list (like Alpaca): one bounded JSON download per session, no daily file. | Recorded |
| F8 | 🟡 nit | Quote banner and alerts say "Get PYPSX" — that is how the brand is named (no space), consistent with `display_name()`. | Recorded |

## i18n verification

15 new/renamed `tr!` msgids exist with non-empty `msgstr` in `messages.pot` + `de/es/ru/zh.po`;
the 3 superseded msgids ("Search US stocks and ETFs…", "Stocks need Alpaca market data",
"Add your Alpaca API keys in Settings.") are gone from source and all five catalogs. Checked by
script against the actual catalog entries, not by regex heuristics. Optional on a real toolchain:
`UPDATE_POT=1 cargo test --lib i18n` to regenerate cleanly.

## Verdict

**Not "everything works" — yet.** The change is internally consistent, follows the Alpaca keyed-venue
blueprint across all 16+ integration points, was verified line-by-line against the real PYPSX API
shapes and the repo's fixture tables, and its own review caught and fixed two genuine defects (F1,
F2). But F0 stands: the honest state is **hand-verified, never compiled**. Merge only after
`cargo test --lib` and clippy pass on a Rust machine; treat any compile errors as expected first-run
work, not as scope failure. Replace the logo (F3) before release; schedule the PSX session calendar
(F4/F5) as follow-up.
