# Developer Validation Workflow

## Purpose

Moo uses three validation tiers so local feedback is fast without creating ambiguity about release assurance. Tiers differ only in validation depth. They do not alter product features, runtime behavior, dependency resolution, warning policy, or test semantics.

The executable tier inventory is `docs/validation_tier_registry.toml`. The shared implementation is `scripts/release-check.py`.

## Validation modes (focused / full-fast / full / acceptance / ci)

000S.9/000S.11 define explicit validation modes via one dispatcher:

```bash
scripts/validate.sh --focused <scope>   # during development
scripts/validate.sh --full-fast         # local completion (offline deterministic)
scripts/validate.sh --full              # once before phase completion (authoritative)
scripts/validate.sh --acceptance        # real OpenD/TUI/soak (explicit, never default)
scripts/validate.sh --ci                # deterministic CI/release pipeline
```

Full-fast is the deterministic offline gate: format, strict all-target
all-features clippy, one `cargo nextest run`, doctests, and `git diff --check`.
Full composes full-fast plus fixture integrity, the slow-test report, and the
canonical-checkout guard. Real OpenD, interactive TUI, soak, and long lifecycle
work live only in `--acceptance` (`scripts/validation/acceptance.sh`) and are
never triggered by ordinary full validation.

Tooling: `--plan` prints exact commands/environment, `--explain` prints the
coverage matrix, `--timings` prints the last run's per-step timings, and
`--governance` runs the standing governance gate (000S.30): registry TOML
integrity over all docs/tests/config registries plus the capability budget,
module-size budget, compile-graph registry consistency, and provenance suites;
it is also a step of `--ci`.

`<mode> --dry-run` prints commands without executing them. See
`docs/validation_coverage_matrix.md`.

## Legacy lightweight scripts

## Micro-migration validation policy (000S.22)

Capability micro-migrations (one capability per commit) run **focused
package/cluster validation only**: package-specific
check/clippy/nextest, capability governance tests, and `git diff --check`.
They must NOT run workspace-wide `--full`, `--full-fast`, or workspace-wide
nextest/test — cold workspace compilation is paid once at the
capability-migration checkpoint phase, not once per capability.

Scope resolution for `--focused` (reusable by any future phase):

- `--test NAME` — an exact Cargo test target;
- `category=CATEGORY` — every target whose category in `tests/test_category_registry.toml` equals CATEGORY;
- `NAME` — every registered target whose path and category together contain every `_`-separated token of NAME (for example `resident_session_cache`, `warm_bootstrap`, `canonical_minutebar`, `market_data_service`, `ipc_governance`, `rs1m`);
- `expr( ... )` — passthrough as a cargo-nextest filter expression.
- `capability_subscription` — the 000S.22 capability scope: selects
  `tests/capability_subscription_governance_s22.rs`, additionally runs the
  `moo-subscription-runtime` library tests, and maps to packages
  `moo-subscription-runtime` + `moo-daemon-core` + `moo` in the planner.
- `capability_watchlist` — the 000S.23 capability scope: selects
  `tests/capability_watchlist_governance_s23.rs`, additionally runs the
  `moo-daemon-core` library tests, and maps to packages `moo-daemon-core`
  + `moo` in the planner.
- `capability_market_data_views` — the 000S.24 capability scope: selects
  `tests/capability_market_data_views_governance_s24.rs`, additionally runs
  the `moo-market-data-service` library tests, and maps to packages
  `moo-market-data-service` + `moo-daemon-core` + `moo` in the planner.
- `capability_timeline` — the 000S.25 capability scope: selects
  `tests/capability_timeline_governance_s25.rs`, additionally runs the
  `moo-market-data-service` library tests, and maps to packages
  `moo-market-data-service` + `moo-daemon-core` + `moo` in the planner.
- `capability_warm_bootstrap` — the 000S.26 capability scope: selects
  `tests/capability_warm_bootstrap_governance_s26.rs`, additionally runs the
  `moo-daemon-core` library tests, and maps to packages `moo-daemon-core`
  + `moo` in the planner.
- `capability_industry_market` — the 000S.27 capability scope: selects
  `tests/capability_industry_market_governance_s27.rs`, additionally runs the
  `moo-daemon-core` library tests, and maps to packages `moo-daemon-core`
  + `moo` in the planner.

Focused mode runs one format check, one fast workspace `cargo check`, the
selected test targets via `cargo nextest run`, and `git diff --check`. It never
runs workspace-wide clippy or the complete test suite.

Full mode is the single authoritative pre-completion gate:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings
cargo nextest run
cargo test --doc
git diff --check
```

It performs exactly one complete test execution (cargo-nextest). Doctests are
executed separately because nextest does not run them. `cargo check` is not
repeated in full mode: strict all-target all-features clippy compiles every
target and fails on any compile error or warning. Do not stack additional
full-suite commands (`cargo test -q`, `cargo test --all-targets`, `cargo test
--no-run`) on top of full mode unless a specific missing guarantee is being
investigated.

CI mode runs the same guarantee set deterministically: per-step logs under
`$MOO_VALIDATION_CI_LOG_DIR`, machine-readable `VALIDATE_STEP`/`VALIDATE_RESULT`
lines, explicit timeouts, an added fixture-integrity check, and the original
first-failing exit status (`MOO_VALIDATION_CI_CONTINUE=1` collects the full
failure matrix while preserving it).

## Legacy lightweight scripts

For lightweight local workflows, use the project-owned scripts:

```bash
scripts/validate-fast.sh
scripts/validate-phase.sh --test <affected-test-target>
scripts/validate-full.sh
scripts/profile-validation.sh
scripts/profile-incremental.sh
```

These scripts print elapsed time per stage. `profile-validation.sh` accepts
commands as arguments and otherwise profiles the canonical stages. The scripts
are development aids; the full pre-commit gate remains mandatory. Target intent
is recorded in `docs/validation_target_taxonomy.toml`; classification does not
remove any target from full or release coverage. Use `profile-incremental.sh`
only for the optional Tier-1 incremental experiment; governed full validation
continues to use its reproducible policy.

## Choose the smallest valid tier

### Developer — local coding iteration

Run:

```bash
scripts/developer-validation.sh developer
```

This performs:

1. `cargo fmt --check`
2. `cargo check --all-targets --all-features --locked`
3. `cargo clippy --all-targets --all-features --locked -- -D warnings`

Use it after ordinary source edits for the fastest governed compile/lint feedback. Developer and pre-merge tiers intentionally permit a dirty worktree because they validate in-progress local edits; the JSON report still records the current commit rather than claiming a releasable artifact. It does **not** run tests, build release artifacts, benchmark, audit, validate binary identity, or create packages. Developer success is not merge or release evidence.

Next action:

- failure: fix the first failing stage and rerun `developer`;
- success: run `pre-merge` before review or integration.

### Pre-Merge — integration confidence

Run:

```bash
scripts/developer-validation.sh pre-merge
```

This includes the complete developer tier and adds:

```bash
cargo test --all-targets --all-features --locked
```

The canonical Phase-081 full validation command is intentionally non-redundant:

```bash
cargo fmt --all -- --check && cargo check --all-targets && cargo clippy --all-targets --all-features -- -D warnings && cargo test -q
```

It does not run the formatter in write mode or separately repeat
`cargo check --examples --bins`, because `cargo check --all-targets` covers the
normal example and binary targets.

The full command executes all unit, integration, governance, architecture, IPC, security, operational, and example test targets. It does not build or certify production packages.

Next action:

- failure: fix the first failing stage and rerun `pre-merge`; a prior developer PASS is insufficient;
- success: request review/integration, or run `release` for a final release candidate.

### Release — production artifact assurance

Run from a clean committed worktree:

```bash
scripts/release-check.sh --json-report <report.json> --package-dir <directory>
```

Release is the default validation profile. It preserves format, full check, strict Clippy, full tests, release binaries and benchmark build, five benchmark runs, available offline audit, binary identity checks, exact package inventory, and SHA-256 verification.

Only release success is release evidence. Developer and pre-merge profiles cannot create a package and cannot replace the release tier.

Next action:

- failure: fix the first failing release stage and rerun the complete release tier from a clean worktree;
- success: retain the JSON report, package, checksums, and matching daemon/TUI identities.

## Failure feedback

Every workflow invocation prints:

- selected tier and purpose before work begins;
- the failed stage and command;
- a tier-specific next action;
- the JSON report path when one is requested.

Failures are never converted to success and warnings are never hidden. Later stages do not run after a prerequisite fails.

## Agent workspace and Cargo artifact reuse

All agent tiers must execute from the main repository checkout. Linked Git worktrees, temporary/copied repositories, externally configured `CARGO_TARGET_DIR`, and `--target-dir` are prohibited for ordinary governed work. `scripts/release-check.py` verifies the Git root, main-worktree identity, Cargo workspace root, and repository target directory before running a gate and records the result in JSON.

All tiers use the same repository target directory and the governed compilation policy:

```text
CARGO_INCREMENTAL=0
CARGO_PROFILE_DEV_DEBUG=0
CARGO_PROFILE_TEST_DEBUG=0
```

`Cargo.toml` also declares matching `[profile.dev]` and `[profile.test]`
`debug = 0` settings, so direct local Cargo validation and governed scripts use
the same low-overhead validation artifact shape. This changes debug-info
packaging only; test assertions, symbols needed for normal diagnostics, and
validation coverage remain unchanged.

A pre-merge invocation can reuse valid developer check/Clippy artifacts; a release invocation can reuse valid validation artifacts while still performing every mandatory release command. Artifact reuse is an optimization, not a cached pass: Cargo validates its fingerprints and each required command executes.

Do not set a different `CARGO_TARGET_DIR` or use `--target-dir` for governed agent tier progression. Intentionally isolated experiments require explicit human approval, remain observational, and cannot serve as phase completion or release evidence. Do not copy target artifacts between commits or machines as validation evidence.

Cache reuse may be claimed only when workspace path, toolchain, target, features, lockfile, profile, and compilation environment remain compatible. Every command still executes; Cargo fingerprints, not an agent assertion, decide which artifacts are fresh.

## IDE workflow

Recommended rust-analyzer settings:

```json
{
  "rust-analyzer.check.command": "check",
  "rust-analyzer.check.allTargets": true,
  "rust-analyzer.cargo.features": "all"
}
```

IDE diagnostics are advisory feedback only. They do not run governed formatting, strict Clippy, the complete test suite, release benchmarks, or package verification and therefore never count as completion of any tier.

## Misuse prevention

Prohibited:

- reporting developer or pre-merge PASS as release PASS;
- packaging with a non-release profile;
- skipping the release tier because unchanged files appear unrelated;
- replacing full tests with selected tests for pre-merge or release evidence;
- weakening `-D warnings`, locked dependencies, all-target, or all-feature coverage;
- hiding output, accepting false cache results, or treating IDE status as a governed gate.

Focused tests may be run before the developer tier for faster diagnosis, but they are additional feedback and do not replace the declared tier command.
