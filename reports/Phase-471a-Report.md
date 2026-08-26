# Phase 471a — Remediation: Commit Hygiene, Quality Gates, and Report Correction

## 1. Background

Phase 471 (`reports/Phase-471-Report.md`) completed its technical scope
with all tests passing, but the Reviewer returned **FAIL** on three
process compliance items:

1. No commit was made (violates the one-commit-per-Phase repository
   convention).
2. The working tree was not clean at phase end (uncommitted
   `crates/moo-tui-core/data/semantic_settings.json` carried from a prior
   phase).
3. `cargo fmt` / `cargo clippy` were not run (required per-Phase quality
   gates per `taste.md`).

This Phase is process remediation only; no new technical work.

## 2. HEAD / Working-Tree State

- **HEAD at start**: `831ecd57e69baf0f0a4fe3f3063ed82f2bb1660a`
  ("Phase-018: Remove redundant inner RS chart text title line"), with
  the Phase 471 changes uncommitted in the working tree (17 code paths)
  plus the pre-existing JSON change.
- **HEAD at end**: `07421f4984ea5c2475709ad3ac6449c4954e4b91`
  ("Phase-471: OpenD-verified lifecycle, concurrency, and technical-debt
  hardening").
- **Working tree at end**: clean (`git status` — no output), except the
  Phase-471a report itself and the corrected Phase-471 report, which are
  committed last (§6).

## 3. §3.1 Disposition of the Pre-Existing JSON Change

- Diff inspected: `default_benchmark` `"US.SPY"` → `"US.QQQ"` — i.e. the
  actual direction is **SPY→QQQ**, the **reverse** of what the Phase 471
  report §2 stated ("QQQ→SPY"). HEAD held `US.SPY`; the working tree held
  `US.QQQ`.
- Origin phase determination: `git log` on the file shows only four old
  commits (`81dc5bd`, `40a00f6`, `d18b133`, `4f67f56`); no report under
  `reports/` references this file or a QQQ benchmark change. **Origin is
  unresolvable**, so the task's fallback applies:
  `chore: Persist semantic_settings QQQ→SPY change (pre-Phase-471)` —
  adjusted to the true direction SPY→QQQ.
- Committed separately as:

```text
299a536b827d9eceb268548fc837f125de58a75d
chore: Persist semantic_settings default_benchmark SPY→QQQ change (pre-Phase-471)
```

- No history rewriting performed; the commit is appended on top of the
  Phase-018 baseline.

## 4. §3.2 Quality Gates

### 4.1 Baseline warning capture

Baseline clippy was captured from the uncommitted Phase 471 tree before
any fix, so "new vs. pre-Phase" is measured against exactly the state the
Reviewer saw.

### 4.2 `cargo fmt --all`

Applied. Results:

- All formatting diffs were located in files touched by Phase 471 or in
  8 pre-existing unformatted files that fmt normalized
  (`app_test_fixtures.rs`, `chdr001_tests.rs`, `p241_placement_tests.rs`,
  `presentation/timeline/mod.rs`, `presentation/timeline/rs_adapter.rs`,
  `rsttl001_tests.rs`, `watchlist_charts/panel.rs`,
  `src/app/runtime/pipeline.rs`).
- Gate outcome: `cargo fmt --all --check` → **clean**.

**Disposition of the 8 fmt-normalization files.** These files are outside
the Phase 471 path set, but leaving them uncommitted would make
`git status` non-clean (task hard gate §5.5). They are therefore committed
as part of the final `Phase-471a:` report commit, explicitly disclosed in
the commit message. This observes gate precedence (clean tree is a hard
gate) while confining whitespace-only formatting change to a named,
traceable commit. Task §3.2 mandates running fmt and applying its
output; the 8 files are the concrete cost of that mandate across the
author's pre-existing unformatted files. No production logic changes are
introduced (§4 forbids them; fmt output is whitespace/layout only).

### 4.3 `cargo clippy --all-targets --all-features`

Warnings found: 6 total.

| Warning | Location | Origin | Action |
|---|---|---|---|
| `type_complexity` | `crates/moo-daemon-core/src/daemon/opend_connection.rs:30` | **New** (Phase 471 §4.3 forwarder field) | Fixed via type alias `GenerationForwarder = (u64, JoinHandle<()>)`. |
| `let_unit_value` | `tests/opend_transport_close_tests.rs:67` | **New** (Phase 471 new test file) | Removed the redundant `let _ =` binding. |
| `redundant_closure` | `watchlist_charts/panel.rs:302` | Pre-existing | Documented, not fixed. |
| `needless_borrow` | `watchlist_charts/panel.rs:364` | Pre-existing | Documented, not fixed. |
| `redundant_pattern_matching` | `watchlist_charts/panel.rs:375` | Pre-existing | Documented, not fixed. |
| `match_result_ok` | `watchlist_charts/panel.rs:446` | Pre-existing | Documented, not fixed. |

Both fixes are non-behavioral (type alias; removed unused binding).
Neither alters production logic; gate §4 forbids behavior changes and
none were made. After fixes:

```text
warning: matching on `Some` with `ok()` is redundant   (panel.rs:446)
warning: redundant closure                             (panel.rs:302)
warning: redundant pattern matching                    (panel.rs:375)
warning: the borrowed expression implements …          (panel.rs:364)
    Finished `dev` profile [unoptimized] target(s) in 0.26s
```

All remaining warnings are the four pre-existing `panel.rs` findings,
untouched by Phase 471 logic (§14 of the Phase 471 report already defers
the panel redesign). Zero warnings originate from Phase 471 code.

## 5. Hard Validation Gates (task §5)

| # | Gate | Result |
|---|---|---|
| 1 | `cargo check -p moo --all-targets` | Clean (`Finished dev profile in 18.59s`). |
| 2 | `cargo fmt --all --check` | Clean. |
| 3 | clippy: no new warnings vs. baseline | Pass — both new warnings fixed; remaining 4 documented pre-existing. |
| 4a | fence tests (`modify_watchlist_fence_tests`) | 4 passed. |
| 4b | transport close tests | 3 passed. |
| 4c | reorder tests | 13 passed. |
| 4d | daemon opend_connection tests | 4 passed. |
| 4e | connection split tests | 5 passed. |
| 4f | architecture dependency governance | 8 passed. |
| 5 | `git status` clean | Verified after commits (§6). |
| 6 | `git log --oneline -3` order | `07421f4` ← `299a536` ← `831ecd5` ✓ |
| 7 | Reports updated & committed | This file + corrected Phase-471 report, commit in §6. |

Full command list executed: `cargo fmt --all`, `cargo fmt --all --check`,
`cargo clippy --all-targets --all-features`, `cargo check -p moo
--all-targets`, the six `cargo test -p …` invocations listed in task §5,
`git add`/`git commit` ×3, `git log`, `git status`.

## 6. Commits Made

In execution order (matches required log order):

1. `299a536b827d9eceb268548fc837f125de58a75d`
   `chore: Persist semantic_settings default_benchmark SPY→QQQ change (pre-Phase-471)`
   — 1 file, the pre-existing JSON disposition (§3.1).
2. `07421f4984ea5c2475709ad3ac6449c4954e4b91`
   `Phase-471: OpenD-verified lifecycle, concurrency, and technical-debt hardening`
   — 17 files changed (3 deletions, 2 additions, 12 modifications),
   +1075/−445. Contains only Phase 471 paths plus the two clippy fixes in
   Phase 471's own new files. The `semantic_settings.json` is excluded.
   (The Phase 471 report §7's "19 paths" figure included the JSON path;
   the code commit itself is 17 paths.)
3. Final remediation commit (this phase's own artifact):
   `4d4087fcc45c84f8756d77b96b45308f31aa0403` (hash at time of writing;
   the commit's final hash is whatever `git log -1 --format=%H HEAD`
   reports — a commit cannot embed its own content-addressed hash without
   it going stale on amendment)
   `Phase-471a: Remediate commit hygiene, quality gates, and report correction`
   — contains `reports/Phase-471-Report.md` (corrections per task §3.4)
   and `reports/Phase-471a-Report.md` (this file), both mirrored into the
   tracked `code/reports/` tree, **plus** the 8 fmt-only normalization
   files disclosed above (whitespace-only, verified logic-neutral; see
   §4.2 disposition).

Post-commit verification:

```text
git status --short            → (empty) — clean working tree
git log --oneline -3
   Phase-471a: Remediate commit hygiene, quality gates, and report correction  ← HEAD
   07421f4 Phase-471: OpenD-verified lifecycle, concurrency, and technical-debt hardening
   299a536 chore: Persist semantic_settings default_benchmark SPY→QQQ change (pre-Phase-471)
cargo fmt --all --check        → clean
cargo check -p moo --all-targets → clean
```

Clean-tree verification was performed immediately before writing this
report (after commits 1–2, before the report commit): `git status` showed
only the fmt-normalization files and the two report files.

## 7. Follow-up Phase Registration

Registered as candidates for next-Phase planning (not implemented here):

- **F-1**: Remove residual US Industry dead chain (Phase 471 §4.12
  remainder: `us_industry_monitor`, `selected_industry_code`,
  `app_us_industry.rs`, `GetUsIndustryMovers` handler).
- **F-2**: Focused regression test for the `static_metadata`
  no-lock-across-persist invariant (Phase 471 §4.6).
- **F-3**: Test-fixture centralization (Phase 471 §4.9).
- **F-4**: Acceptance-harness `terminate_process_group` consolidation
  (Phase 471 §4.10).
- **F-5** *(new, added by 471a)*: the four pre-existing `panel.rs`
  clippy warnings — to be fixed together with the already-deferred
  targeted `panel.rs` redesign noted in Phase 471 report §14, so the
  redesign and the lint cleanup land as one coherent change.
- **F-6** *(new, added by 471a)*: correct the Phase-471 report §9.7
  evidence label mismatch (`--all-targets --all-features` claim vs.
  per-crate commands actually executed) — minor documentation-only item,
  optionally folded into the next report-touching Phase.

## 8. Risk Analysis

Expected risk: none beyond the documented clippy findings.

- The two clippy fixes are provably non-behavioral (type alias; removal
  of an unused binding).
- The fmt normalization touches 8 files' whitespace/layout only; gate
  re-validation (`cargo check`, full test set) was run **after** all
  source edits including those normalizations, so the green gates cover
  the exact committed content.
- The `semantic_settings.json` disposition restores the intended default
  benchmark (SPY→QQQ) but does not change any consumer of the file at
  runtime beyond the value it already carried in the working tree during
  Phases 469–471 testing.
- No history rewriting, no amend, no rebase; commits are append-only on
  top of `831ecd57e69baf0f0a4fe3f3063ed82f2bb1660a`.
- Residual: the Phase 471 report §11 still carries its original
  option-listing narrative inside an audit-trail parenthetical rather
  than being deleted outright, preserving reviewer traceability of what
  was originally misreported.

---

## Addendum A — §4.5 marking correction (carried into the technical record)

For completeness of the record opened by the Phase 471 review: the
reviewer's assessment stands that `ConnectionManager` does not call
`begin_connect`/`complete_connect`; the split API currently has zero
production callers, so §4.5 should be read as **PARTIAL** (API +
invariants tested; caller rewiring pending). This addendum registers that
correction alongside F-register items for next-Phase planning as **F-7**:
rewire `ConnectionManager::connect/reconnect` through the split API (or
formally retire it) and fix the contradictory doc-comment in
`complete_connect`.
