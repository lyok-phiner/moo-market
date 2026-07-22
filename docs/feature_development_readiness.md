# Feature Development Readiness — Phase-101

## Baseline

The Phase-100 post-modularization baseline is certified at commit
`f11410e`. Feature development may proceed from this baseline under the
constraints below.

## Readiness checklist

- [x] Canonical workspace checkout is clean before feature work.
- [x] Workspace dependency graph is acyclic.
- [x] Public compatibility facades remain covered by workspace tests.
- [x] IPC contract governance and fixtures are current.
- [x] Persistence and OpenD protocol ownership are unchanged.
- [x] Technical-debt register has named owners and exit evidence.
- [x] Architecture dependency and modularity registries are frozen for feature
      work.
- [x] Modernization registry records `feature_readiness_phase = 101`.
- [x] No duplicate phase reports exist under `code/reports/`.
- [x] Full validation gate passes.

## Feature-change rules

1. Preserve existing public paths, IPC/OpenD wire shapes, and persistence
   schemas unless a dedicated migration phase authorizes change.
2. Register new dependency edges, external crates, owners, metrics, persistence
   surfaces, or IPC variants before implementation.
3. Do not reopen closed SCC work or perform speculative modularization inside a
   feature phase.
4. Use the technical-debt register for behavior-changing follow-up work; do not
   resolve retained debt through mechanical line splitting.
5. Every feature phase must record focused evidence plus the full validation
   gate and a project-root report.

## Remaining debt requiring behavior-changing work

- TUI App/live lifecycle extraction requires generation, startup-order, and state
  ownership evidence.
- TUI IPC facade changes require timeout, reconnect, response-correlation, and
  soak evidence.
- Daemon reorder and industry policy changes require remote mutation and
  scheduling evidence.
- Public client narrowing requires external-consumer compatibility policy.
- IPC response facade changes require immutable wire fixtures and coordinated
  compatibility review.

No remaining item is an incidental cleanup task authorized by this phase.
