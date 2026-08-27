# Contributing

Thank you for contributing to `moo`. This is a Rust daemon/client project for
MooMoo/Futu OpenD market-data access. Please read `AGENTS.md` first — it is the
authoritative agent/contributor guide for scope, architecture, and ownership.

## Architecture posture (post-000S.31)

The architecture is **frozen**: the 8 capability clusters (000S.20-000S.27) are
decoupled from `DaemonService`, the workspace was stabilized (000S.29), and
permanent governance is in place (000S.30-000S.31). No new capabilities,
feature work, or capability refactoring without an explicit task spec.
(Phase numbers reference the internal governance ledger; cluster definitions
live in `docs/architecture/capability_registry.toml`.)

## Standing gates (always run before committing)

```text
scripts/validate.sh --governance    registry TOML integrity + capability/module-size/
                                    compile-graph budgets + provenance suites
scripts/validate.sh --dashboard     regression dashboard vs the frozen 000S.31 baseline
scripts/validate.sh --full          the pre-release gate (full-fast + fixture integrity)
scripts/validate.sh --acceptance    explicit real OpenD/TUI acceptance (never default)
```

Budget registries are frozen at `architecture-baseline-000S.31`; changing a
budget requires a new measured baseline + governance review. Do not edit the
release baseline (`docs/performance/release_baseline_000S.31.toml`) without a
new measured capture.

## Linux build prerequisites

Linux x86_64 builds use the target-specific LLD configuration in
`.cargo/config.toml`. Debian/Ubuntu developers need the system packages:

```bash
sudo apt install clang lld
clang --version
ld.lld --version
```

The repository does not auto-install system packages. CI parity is maintained
by the build environment rather than by Cargo configuration in this repository.

## Development loop

```text
scripts/validate.sh --focused <scope>    focused development validation
scripts/validate.sh --focused <scope> --dry-run    inspect the exact commands
scripts/validate.sh --plan / --explain / --timings
```

Focused scopes: `capability_subscription`, `capability_watchlist`,
`capability_market_data_views`, `capability_timeline`,
`capability_warm_bootstrap`, `capability_industry_market`, `governance`,
`daemon`, `tui`, `rs1m`, `domain`, `ipc`, `lifecycle`.

## Rules

- Work only in the repository checkout itself (the git toplevel); no git worktree,
  copied repository trees, or alternate `CARGO_TARGET_DIR`. The validation
  scripts derive the checkout root dynamically, so any clone location works.
- Zero warnings: `cargo clippy --all-targets --all-features -- -D warnings`.
- Every `tests/*.rs` file registered in `tests/test_category_registry.toml`.
- Cross-crate shared contracts live in `moo_domain`/model crates and are
  registered in `docs/architecture/domain_contract_registry.toml`.
- No credentials, transient logs, screenshots, traces, or private market data
  in commits.
- Real evidence only: never fabricate replay/market/timing/performance data.
