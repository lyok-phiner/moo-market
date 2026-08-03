# Validation Coverage Matrix (000S.11)

Every guarantee has exactly one primary owner. Real environment work is
separated from deterministic offline validation.

| Guarantee | Mode | Command | Expected (warm) | Network/OpenD | Real daemon | Parallel |
|---|---|---|---|---|---|---|
| Formatting | full-fast / full / ci | `cargo fmt --all --check` | ~9s | no | no | yes |
| Compilation + zero warnings | full-fast / full / ci | `cargo clippy --all-targets --all-features -- -D warnings` | 1-13s cached / ~190s cold | no | no | yes |
| Unit/integration/governance tests | full-fast / full / ci | `cargo nextest run --workspace` (incl. moo-tui-core) | ~38s exec | no | no | yes |
| Doctests | full-fast / full / ci | `cargo test --doc` | ~2s (0 doctests today) | no | no | no |
| Git diff hygiene | full-fast / full / ci | `git diff --check` | <1s | no | no | yes |
| Fixture integrity | full / ci | `scripts/validation/check_fixtures.py` | <1s | no | no | yes |
| Canonical checkout guard | full-fast / full / ci | `guard_canonical_checkout` | <1s | no | no | yes |
| Slow-test report / step timings | full | timings file + nextest log | <1s | no | no | yes |
| Real OpenD / TUI / soak / lifecycle | acceptance only | `scripts/validation/acceptance.sh` | minutes | yes | yes | no |

## Duration notes (measured on the canonical 4-core host)

- Warm no-op full-fast: ~43s (S9 baseline; both clippy check and nextest build
  artifacts are fresh).
- Cold/partial-cold: the monolithic `moo` crate is compiled twice per gate —
  once in check mode (clippy, ~190s) and once in build mode (nextest test
  binaries, ~475s) — because Cargo check and build artifacts do not share
  fingerprints. This is the proven 475s incident root cause and the remaining
  cold floor; see the S11 report.

## Duplicates removed or justified

- `cargo check --all-targets` — removed (clippy all-targets all-features
  compiles every target and fails on any compile error or warning; workspace
  declares no features).
- `cargo test -q` / `cargo test --all-targets` — removed (nextest is the
  single authoritative test execution).
- `cargo test --no-run` — removed (no unique coverage after nextest + doc).
- `cargo test --doc` — retained (doctests are uniquely executed there; the
  workspace currently has 0 doctests, verified by every run's "0 passed").
- Real OpenD/TUI/soak — moved exclusively to `--acceptance`.

## Tooling

- `scripts/validate.sh --plan` — exact commands, profiles, target dir, feature
  set, parallelism, and fingerprint-affecting environment.
- `scripts/validate.sh --explain` — this coverage matrix.
- `scripts/validate.sh --timings` — per-step start/end/elapsed/exit from the
  last run (`/tmp/moo-validate-last.tsv`).
- `scripts/validate.sh <mode> --dry-run` — prints exact commands without
  executing anything.
