# Release Engineering Governance

## Purpose

Every Moo commit intended for release must be reproducible from declared inputs, validated through one automated gate, identifiable at runtime, package-complete, migration-safe, and rollback-ready.

The executable inventory and gate contract is `docs/release_manifest.toml`.

## Version management

Moo uses three distinct versions:

1. **Package version** — SemVer in `Cargo.toml` `[package].version`; applies to the coordinated daemon/TUI product.
2. **IPC protocol version** — declared in `docs/ipc_contract_registry.toml`; changes only under IPC governance.
3. **Persisted schema versions** — declared by their owner (currently TUI preferences version 1; subscription state is the registered v1 JSON shape).

Rules:

- A release tag is `v<package-version>` and must point at the exact release commit.
- Package version and tag must match for a tagged release.
- Daemon and TUI are built and released together; independently versioned binaries are not claimed.
- Build commit/timestamp are identity metadata, not compatibility versions.
- SemVer classification must consider public Rust API, configuration, IPC, persisted data, CLI, and operator behavior.
- A version bump must update release notes/report and migration classification before tagging.
- Reusing or moving a published tag is prohibited.

## Rust toolchain and dependency reproducibility

- `rust-toolchain.toml` pins the exact Rust channel and required `rustfmt`/`clippy` components.
- `Cargo.lock` is committed and all release/CI commands use `--locked`.
- Release builds must not regenerate or update dependency resolution.
- Crates.io dependencies are governed by `docs/security_governance.md`; git/wildcard dependencies require an explicit exception.
- Cargo default feature resolution is the current feature matrix because the package declares no custom features. Adding a feature requires declaring supported combinations and tests.
- Source protobufs and the reviewed prost-generated Rust under `generated/` are deterministic inputs; `build.rs` copies the committed generated files into `OUT_DIR` byte-for-byte.

## Build environment

Required release inputs:

- clean Git checkout at the release commit;
- pinned Rust toolchain;
- committed `Cargo.lock`;
- repository protobuf files, committed `generated/` Rust, and `build.rs`;
- target triple and platform toolchain;
- optional `SOURCE_DATE_EPOCH` for source-archive builds without Git metadata.

Build scripts must not use network, current wall-clock time, random values, hostnames, usernames, or mutable workspace files as artifact identity. Current timestamp metadata is the immutable commit epoch, or an explicitly supplied `SOURCE_DATE_EPOCH` fallback.

Bit-for-bit cross-host reproducibility is not claimed because platform linkers and target toolchains can differ. Deterministic source/dependency/identity inputs are required; release checksums are produced per target artifact.

## Build metadata

Every binary embeds:

- package version (`CARGO_PKG_VERSION`);
- Git commit (`MOO_BUILD_COMMIT`);
- immutable commit/source epoch (`MOO_BUILD_TIMESTAMP`);
- rustc release (`MOO_BUILD_RUSTC`);
- target triple (`MOO_BUILD_TARGET`).

`moo-daemon --version` and `moo-tui --version` print the same stable one-line identity. Daemon structured startup diagnostics and typed daemon status also expose release identity. Credentials, source paths, usernames, and environment dumps are forbidden metadata.

A source archive with no Git metadata may report commit/timestamp as `unknown`; a published package must record the source commit in its release manifest/checksum evidence.

## Release validation gate

`scripts/release-check.py` is the single pre-release orchestrator. Default execution requires a clean worktree and runs, in order:

1. manifest/toolchain/version validation;
2. `cargo fmt --check`;
3. `cargo check --all-targets --all-features --locked`;
4. `cargo clippy --all-targets --all-features --locked -- -D warnings`;
5. `cargo test --all-targets --all-features --locked`, including security, performance, architecture, release, operational, and all other governance tests;
6. `cargo build --release --bins --example performance_baseline --locked`;
7. the five-run performance baseline using the prebuilt release example;
8. available offline advisory review;
9. binary `--version` identity validation;
10. release package assembly and SHA-256 checksums when `--package-dir` is supplied.

The command emits a JSON report when `--json-report` is supplied. A nonzero gate aborts release; skipped mandatory gates are failures. `cargo audit` is recorded as unavailable only when the approved tool/database is absent, consistent with security governance.

### Release-check execution efficiency

The orchestrator preserves coverage while avoiding duplicate Cargo work. The executable stage, artifact-producer, parallel-group, and cache-validity contract is `docs/release_pipeline_registry.toml`:

- the mandatory all-target/all-feature test command executes every integration/governance target, so those same targets are not rerun as standalone Cargo commands;
- validation compilation sets `CARGO_INCREMENTAL=0`, `CARGO_PROFILE_DEV_DEBUG=0`, and `CARGO_PROFILE_TEST_DEBUG=0`; check, Clippy, and test semantics remain unchanged while unused debuginfo and incremental state are not produced;
- the release build remains an ordinary release-profile build and compiles both binaries and the performance benchmark example in one Cargo invocation;
- the performance harness uses `--skip-build` only after the orchestrator has verified that prebuilt release example exists;
- package assembly immediately verifies every generated checksum and exact registered inventory;
- after serial format, check, and strict Clippy, the full test-profile regression, release-profile artifact build, and offline security audit may overlap; test and release artifacts use distinct Cargo profile directories while audit reads only `Cargo.lock` and advisory data;
- same-profile Cargo producers remain serial, and the release build still produces both binaries and the benchmark in one invocation;
- daemon and TUI identity probes may run together only after the release build completes;
- every reusable artifact has one producer and explicit validity conditions; command results themselves are never cached;
- the JSON report records the validation profile, Cargo invocation dependency graph, parallel groups and failures, compilation policy, named stage durations, total duration, command count, aggregate test coverage, package verification, and checksum timing.

Three explicit profiles are available and governed by `docs/validation_tier_registry.toml` and `docs/developer_validation_workflow.md`:

- `developer` runs format, full all-target/all-feature check, and strict Clippy for quick local feedback;
- `pre-merge` adds the mandatory full all-target/all-feature locked test command;
- `release` is the default and adds release artifacts, five-run benchmark, audit, binary identity, package assembly, and checksum verification.

`scripts/developer-validation.sh` is the purpose-declaring entry point for daily tier selection and prints tier-specific next actions on success or failure. Developer and pre-merge profiles are optional workflows, not substitutes for the default release gate. Package assembly is accepted only in the release profile. A covered test is not skipped from release validation: it is executed by `cargo test --all-targets --all-features --locked` exactly once. Optimization must never replace the full command with a smaller target list, suppress output, hide warnings, reuse a false cache result, or accept a missing benchmark/artifact.

### Release critical-path evidence

Cargo timing evidence must be captured before changing release compilation strategy. The current clean release build shows the package library and binaries dominate, while dependency contributors include `toml_edit`, `regex-automata`, `ratatui`, `tokio`, and `tracing-subscriber`. The `build.rs`/`prost-build` protobuf path is present but is not the dominant critical-path unit. Dependency removal, feature reduction, or build-script bypass is therefore not authorized by timing alone and would require separate product and compatibility evidence.

The governed critical-path optimization overlaps the full test-profile regression with the release-profile artifact build only after format, check, and strict Clippy pass. Cargo stores test and release artifacts in distinct profile directories. This changes scheduling, not optimization level, targets, features, source inputs, generated protobufs, binary inventory, metadata, identities, or package checksums.

CI/CD must call this orchestrator or execute an exactly equivalent manifest-derived gate. CI may add targets but may not omit mandatory gates.

## Artifact governance

A release package contains only registered files:

- `moo-daemon`;
- `moo-tui`;
- `config/moo.example.toml`;
- release governance/manifest;
- IPC contract registry;
- security data registry;
- `Cargo.lock`;
- generated `SHA256SUMS`;
- generated `release-metadata.json`.

Release packages do not contain:

- credentials or `.env`;
- runtime `data/*.json`;
- sockets, logs, diagnostic JSONL, core dumps, or PID files;
- `target/`, test artifacts, historical `artifacts/`, or user configuration;
- unregistered binaries/examples.

Artifact filenames include product version and target triple. Checksums are computed after package assembly. Signing is not currently implemented and must not be claimed; adding signing requires key custody, rotation, and verification governance.

## Configuration compatibility

- `config/moo.example.toml` must deserialize and validate under the release binary.
- Built-in defaults remain a recovery path when no config file is selected.
- Unknown fields fail rather than being silently ignored, except explicitly retained deprecated compatibility fields.
- Removing/renaming/changing the meaning of a config field requires migration instructions, rollback input, and version classification.
- A release must never overwrite operator configuration.

## Persistence and state migration

Every persisted owner declares schema, compatibility, backup, migration, and rollback behavior.

Current surfaces:

- **Subscription state v1:** JSON `Vec<PersistedSubscription>`; written atomically/private. Releases changing shape must support old-reader/new-reader fixtures or introduce an explicit schema envelope and migrator.
- **TUI preferences v1:** explicit version; mismatches fall back safely to defaults. A future migration must preserve the prior file until successful replacement.
- **Daemon caches:** process-local and rebuilt; no release migration.
- **IPC v1:** coordinated daemon/TUI pair; rollback both binaries together.

Destructive in-place migration is prohibited. A migration sequence is: inspect -> backup -> write new temporary -> validate -> atomic replace. Failure leaves the old file usable.

## Rollback strategy

Before deployment:

1. retain prior daemon/TUI package and checksum;
2. back up config and registered persisted files;
3. record active package version, commit, target, and IPC version;
4. ensure no forward-only migration is planned without a reverse/read-compatibility path.

Failed release rollback:

1. stop the TUI and daemon cleanly;
2. preserve failed-release logs/diagnostics without copying credentials;
3. restore both prior binaries together;
4. restore prior config if changed by the operator;
5. restore persisted backups only when the prior binary cannot read the current schema;
6. remove stale Unix socket only through governed socket preparation;
7. start daemon, validate `--version`, status/build identity, OpenD readiness, and IPC;
8. start matching TUI and run smoke acceptance.

Never run mismatched daemon/TUI versions as a rollback shortcut. Never delete persisted state before preserving forensic/backup evidence.

## Failed release handling

A release is failed if any mandatory gate fails, artifact metadata/checksum is incomplete, startup identity differs from package metadata, a migration cannot be validated, or smoke verification fails.

Failed artifacts are quarantined and not retagged. Fixes use a new commit and, after publication, a new package version. Reports must preserve the failed gate and remediation evidence.

## CI/CD quality gates

Required protected-branch/release behavior:

- clean checkout and locked dependencies;
- exact pinned toolchain;
- all-target/all-feature compile, lint, and test;
- governance, architecture, security, performance, IPC compatibility, and fixture checks;
- release binary build and metadata validation;
- package inventory/checksum validation;
- no tag creation or publication before all gates pass;
- immutable reports/checksums retained with the release.

Secrets used by a future publisher/signing job must be isolated from untrusted pull-request builds and never passed to test/build logs.

## Release checklist

### Prepare

- [ ] Choose SemVer and update `Cargo.toml` if releasing a new version.
- [ ] Classify config, persistence, IPC, public API, CLI, security, and performance changes.
- [ ] Confirm migration and rollback instructions.
- [ ] Confirm advisory warnings/exceptions have owners and disposition.
- [ ] Verify release commit and worktree are clean.

### Validate and package

- [ ] Run `scripts/validate.sh --governance` (standing gate, 000S.30): every
  registry TOML parses cleanly; capability budgets, module-size budgets,
  compile-graph registry consistency, and provenance suites pass.
- [ ] Run `scripts/release-check.sh --json-report <path> --package-dir <dir>`.
- [ ] Verify every mandatory command passed.
- [ ] Verify both binaries report matching version/commit/toolchain/target.
- [ ] Verify package inventory and `SHA256SUMS`.
- [ ] Verify example config loads.
- [ ] Verify no runtime/user/credential artifacts are present.

### Publish/deploy

- [ ] Create immutable tag `v<package-version>` at the validated commit.
- [ ] Publish target package/checksums together.
- [ ] Retain prior package and data backups.
- [ ] Deploy daemon and TUI as a coordinated pair.
- [ ] Run local startup/status/IPC smoke verification.
- [ ] Record release result and rollback readiness.

## Prohibited release practices

Automatic release failure:

- floating Rust toolchain or unlocked dependency resolution;
- dirty-worktree production build;
- version/tag mismatch or moved tag;
- wall-clock/random build identity;
- omitted full regression, clippy, security, architecture, or performance gate;
- packaging runtime data, credentials, logs, diagnostics, or historical artifacts;
- undocumented destructive config/state migration;
- mismatched daemon/TUI deployment;
- claiming signatures, compatibility, reproducibility, or rollback evidence not actually produced.

## Release build dependency feature policy

Release dependencies use only features required by product behavior:

- `toml` enables parsing but not display/serialization because production configuration only calls `toml::from_str`; governance tests use debug formatting rather than enabling a release dependency feature.
- OpenD prost-generated Rust is committed under `generated/`; `build.rs` copies it byte-for-byte into `OUT_DIR`. This removes release-time `prost-build`, `protoc`, graph, regex, tempfile, and formatter work while retaining the exact generated source previously compiled. Any proto change must regenerate and review the committed Rust together with the official proto hash manifest.
- `tokio`, `ratatui`, and `crossterm` retain their required runtime features. `tracing-subscriber` enables only `env-filter` and `fmt`; ANSI and the `log`-facade bridge are disabled while plain-text structured tracing and runtime filters remain. Feature removal is not allowed merely because a crate appears expensive in one timing report.

Dependency feature changes require a locked dependency-tree diff, clean-target timing distributions, generated/output validation, full regression, binary identity checks, package checksum verification, and a rollback plan. A timing change smaller than observed machine variance must be reported as inconclusive rather than as an improvement.

## Required phase report

Every phase touching package version, Cargo inputs, build scripts, binaries, CLI, config, persistence, IPC, dependencies, release scripts, or deployment behavior must include `Release Engineering Impact`:

- package/toolchain/lock/feature impact;
- build metadata and reproducibility impact;
- validation/CI gate impact;
- binary/package inventory and checksum/signing impact;
- config/persistence/IPC migration impact;
- rollback/failed-release impact;
- focused/full/release-build evidence and limitations.
