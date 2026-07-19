# Release Build Cache and Artifact Reuse Governance

## Authority and safety

Cargo fingerprints are the only authority for build freshness. Moo never caches a command result as a pass, manually copies build artifacts, changes the governed target directory, or accepts a pre-existing release binary without running the current release build and identity checks.

The executable lifecycle inventory is `docs/release_cache_registry.toml`. Workspace prerequisites remain governed by `docs/agent_workspace_policy.md`.

## Profile separation

Cargo artifacts are profile-specific:

- developer/check and Clippy outputs live under `target/debug`;
- test binaries live under `target/debug/deps` and may reuse compatible dev dependencies;
- optimized binaries and the benchmark live under `target/release`;
- package artifacts are assembled outside Cargo target state only after release validation.

A compatible dependency may be reused within Cargo's fingerprint model. Test and release profile products are not interchangeable. Release-core overlap does not manually share profile outputs.

## Invalidation model

Expected invalidation inputs include source files, generated protocol Rust, `build.rs`, compiler/toolchain, host/target triple, features, `Cargo.lock`, profile settings/environment, and relevant environment variables tracked by Cargo/build scripts.

A changed product source normally rebuilds the Moo crate and affected binaries while dependencies remain fresh. An unchanged repeat should report no compiling units. Lockfile, toolchain, feature, target, or profile changes may invalidate broader dependency sets. Removing `target/` is a cold build and intentionally destroys reuse.

`CARGO_INCREMENTAL=0` remains mandatory. Reuse means complete prior crate/dependency outputs are valid; it does not mean incremental compilation or skipped commands.

## Measurable evidence

The release build runs Cargo verbose mode and records counts from Cargo's own unit-status lines:

- `Fresh`: fingerprint-valid unit;
- `Compiling`: unit Cargo rebuilds;
- `Dirty`: explicit invalidation diagnostic when emitted;
- classification `warm_unchanged` only when no compiling unit appears;
- classification `rebuilt_units` when at least one compiling unit appears.

The full Cargo command still executes. A zero-compilation warm build is evidence of artifact reuse, never evidence that the release gate was skipped.

Controlled phase measurements distinguish cold, warm, changed-source, and unchanged-source scenarios. Temporary source mutation for measurement must be restored byte-for-byte in the main checkout and must never be committed. No worktree, copied repository, or target override is permitted.

## Artifact lifecycle

Every reusable artifact has one producer and declared consumers, validity, invalidation, and stale policy. In particular:

- release build produces both binaries and the benchmark;
- benchmark execution requires its current producer artifact;
- identity probes require version, commit, rustc, and target to match current release metadata;
- package assembly occurs only after tests, build, audit availability handling, benchmark, and identities;
- package destination is replaced and SHA-256 digests are recomputed and independently verifiable.

Missing, stale, mismatched, extra, or digest-invalid artifacts block release success.

## Preventing accidental invalidation

Agents preserve the main checkout and `target/`, avoid touching lockfile/toolchain/features/profile configuration without scope justification, and avoid broad clean operations. `cargo clean`, manual target deletion, target copying, and target-directory overrides are prohibited in ordinary governed workflows.

When a change legitimately alters an invalidation input, the report must identify it rather than claiming expected warm reuse.

## Rollback

Revert the Phase-032 registry, evidence parser, tests, and documentation to return to duration-only release reporting. Existing Cargo artifacts require no migration; Cargo remains able to rebuild stale outputs. Product binaries and runtime behavior are unaffected.
