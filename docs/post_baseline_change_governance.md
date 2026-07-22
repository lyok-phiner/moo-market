# Post-Baseline Development Change Governance

## Purpose

This document defines the review and acceptance process for all changes after the Phase 164 operational baseline was frozen.

Any change that touches daemon startup, subscription, market-state, K-line, diagnostics, or persistence semantics **must** go through this process before code is written.

## Scope: what counts as a baseline-sensitive change

A change is baseline-sensitive if it affects any of these accepted invariants:

1. Daemon startup flow (config loading, OpenD connection, InitConnect).
2. Watchlist/custom group loading.
3. Persisted subscription intent loading and reconciliation.
4. Candidate universe construction and deduplication by full `Security`.
5. Market-state gating authority (`Qot_GetMarketState = 3223`).
6. Startup auto-subscribe logic (Open only; SkipAutoSubscribe for Closed/Unknown).
7. `GetCandlesView` fetch-on-miss path (`Qot_RequestHistoryKL = 3103`).
8. `Qot_GetKL = 3006` prohibition in daemon fetch-on-miss.
9. `GetStatus` observability fields and shapes.
10. `StartupFeedStatus` and `StartupFeedFailureKind` semantics.
11. Diagnostics visibility (`DaemonDiagnosticsStatus`).
12. Persistence write behavior.
13. No GUI, no local market-data calculation, no polling/retry loops.
14. Daemon business hardcoding rules.

Changes limited to documentation, test-only code, examples, governance files, or CI/quality infrastructure are **not** baseline-sensitive.

## Required proposal format

Before writing code for a baseline-sensitive change, create a task spec under `tasks/` following the template at `tasks/templates/phase-change-proposal-template.md`.

The proposal must be reviewed before implementation begins.

## Required official-source verification

For any change involving OpenD protocol IDs, fields, enum meanings, API support, version differences, or request/response shapes:

1. Check official MooMoo/Futu OpenD documentation or verified project proto/source evidence.
2. Put the confirmed value in the phase task spec.
3. Add or update docs/tests so the same uncertainty cannot reappear.
4. Never guess protocol IDs.

## Required runtime evidence for behavior changes

Every phase that changes daemon behavior must provide runtime evidence:

- Normal daemon session with `GetStatus` output.
- Diagnostic force-fail session if startup feed behavior changed.
- K-line verification for affected symbols/periods.
- Any other evidence specific to the change.

Runtime evidence must be from a real OpenD connection, not mocked.

## Project-root report artifact policy

Phase reports are delivery/review artifacts and must live under the **project root**:

```text
reports/<phase-report>.md
```

Do not write phase reports under:

```text
code/reports/
```

Rules:

1. Every phase must produce a report under project-root `reports/`.
2. Starting with Phase-080, every completed Phase requires a dedicated
   completion commit. A pre-existing dirty worktree is not a reason to omit
   that commit. The phase report must record the starting commit, completion
   commit, exact message, validation results, and final clean status.
   A Phase is not PASS until validation, report, commit, hash recording, and
   final Git status are all present.
2. Reports must be readable/writable by agents for future review.
3. Reports are **not** required to be committed to the nested `code/` Git repository.
4. Repository cleanup must not leave duplicate phase reports under `code/reports/`; legacy in-worktree reports are migrated to the project-root reports directory and removed from the workspace.
5. Code/docs/tests changed inside `code/` must still be committed normally.
5. If a phase changes only root-level `reports/`/`tasks/` artifacts outside the `code/` Git worktree, the report should explicitly say that no `code/` commit was required.
6. If a phase changes files inside `code/`, the report must include the actual `code/` commit hash.
7. TUI work remains client-isolated and must not contaminate daemon runtime; project-root report placement does not relax the `moo-daemon <-- IPC --> moo-tui` boundary.

## Required report contents

Every phase report must include:

1. Pre-flight `git status --short` for `code/`.
2. Baseline commit hash.
3. `code/AGENTS.md` read confirmation.
4. Files changed/added.
5. Official-source verification section (if protocol/API behavior touched).
6. Runtime verification section.
7. Quality gate table.
8. No-GUI confirmation.
9. No local market-data calculation confirmation.
10. No polling/retry-loop confirmation.
11. Known remaining risks or `None`.
12. Actual `code/` commit hash, or an explicit statement that no `code/` commit was required because only root-level artifacts changed.
13. Final `git status --short` for `code/`.

Use the template at `reports/templates/phase-report-template.md`.

## Required review outcomes

| Outcome | Meaning |
|---|---|
| `ACCEPTED` | Proposal accepted, work may proceed. |
| `RESOLVED` | Phase completed successfully. All deliverables met. |
| `PARTIAL` | Phase completed but some deliverables are deferred or incomplete. Next phase required. |
| `NEEDS FIX` | Phase completed but a specific defect must be addressed in the next phase. |
| `BLOCKED` | Phase cannot proceed due to external dependency or unresolved conflict. |

## Conditions that force a follow-up phase

A follow-up phase is required when:

- `PARTIAL` or `NEEDS FIX` outcome is assigned.
- A new accepted invariant is added that needs dedicated test/guard coverage.
- Runtime evidence reveals an issue that needs separate investigation.
- Documentation was deferred.

## Agent workflow enforcement

Every phase task must instruct the agent to read `code/AGENTS.md` (or in-repo `AGENTS.md`) before any implementation work.

Every completed phase must:

1. Produce a report under `reports/` following the phase-report-template.
2. End with a commit hash, report path, quality gate results, runtime verification when applicable, and final `git status --short`.
3. Pass all quality gates before reporting completion.

Any OpenD protocol/API uncertainty must be resolved from official documentation or verified source/proto evidence before implementation. Guessing protocol IDs is not allowed.

## Conditions that block acceptance

A phase is blocked when:

- `code/AGENTS.md` was not read before implementation.
- Protocol IDs were guessed without official-source verification.
- Runtime evidence does not match the claimed behavior.
- Quality gates fail.
- `git status --short` is not clean at report time.
- No report file was created.
- Daemon behavior was changed without a proposal.
- Baseline-sensitive behavior was changed without following this governance process.
