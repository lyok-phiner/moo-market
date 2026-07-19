# Agent Workspace and Build Cache Governance

## Purpose

Coding agents work in the main repository checkout for Moo so Cargo can reuse valid local artifacts. Workspace reuse accelerates feedback; it never converts an earlier command result into a pass and never replaces a mandatory validation command.

The executable declaration is `docs/agent_workspace_registry.toml`. Governed validation enforces the policy in `scripts/release-check.py`.

## Required workspace

Agents must:

- work directly in the main checkout whose Git directory and common Git directory are the same;
- keep the repository at its normal absolute path;
- use the repository Cargo target directory, `<workspace-root>/target`;
- use the pinned Rust toolchain, committed lockfile, and the same target/features required by the selected validation tier;
- make normal branch commits with the exact phase subject;
- finish with a clean Git status and record workspace/cache evidence in the phase report.

Agents must not:

- create or execute from a linked `git worktree`;
- clone or copy the repository into a temporary directory for implementation or validation;
- set `CARGO_TARGET_DIR` or pass `--target-dir` during ordinary governed work;
- copy Cargo artifacts between repositories, commits, machines, targets, toolchains, or feature sets;
- claim a cached pass because no compilation occurred.

A stale/prunable worktree registration is not an execution workspace, but it must be removed with `git worktree prune` so workspace evidence remains unambiguous.

## Cargo cache validity

Cargo artifact reuse is valid only when Cargo fingerprints confirm all relevant inputs, including:

- the same canonical workspace path and repository target directory;
- the pinned Rust toolchain and compatible host/target triple;
- the same source/build-script/generated inputs;
- the committed `Cargo.lock` resolution;
- compatible target and feature selection;
- compatible profile and governed compilation environment.

`CARGO_INCREMENTAL=0` remains the validation policy. Reuse therefore means Cargo reuses valid dependency and crate outputs; it does not mean incremental code generation or cached command success.

Developer, pre-merge, and release commands must all execute. Cargo decides whether individual artifacts are fresh. Any changed fingerprint input causes rebuilding.

## Enforcement and failure behavior

Before the first validation command, `release-check.py`:

1. resolves the canonical repository root;
2. verifies `git rev-parse --show-toplevel` equals that root;
3. verifies the checkout is the main worktree by comparing Git directory and common Git directory;
4. rejects an externally supplied `CARGO_TARGET_DIR`;
5. reads Cargo metadata and verifies `workspace_root` and `target_directory` equal the governed paths;
6. records workspace type, worktree usage, target reuse path, toolchain, target, feature, lockfile, profile, and incremental policy in JSON evidence.

A mismatch fails before format/check/build work begins. There is no implicit bypass. Intentionally isolated experiments are observational only, require explicit human approval outside the governed agent workflow, and cannot serve as completion or release evidence.

## Measuring reuse

Cache evidence must distinguish:

- **cold/invalidated work:** Cargo compiles or checks units because fingerprints are absent or changed;
- **warm valid reuse:** the same command executes and Cargo reports existing artifacts as fresh;
- **command result:** always newly executed and never cached as a pass.

When build timing is relevant, reports include comparable commands, repository path, target directory, toolchain, target/features, profile/environment, sample count, and whether the timing is warm or clean. Best-of-one timing claims remain prohibited.

## Phase report requirements

Every phase report must state:

- execution workspace path and `main checkout` versus another path type;
- whether a linked worktree, temporary repository, or copied repository was used;
- Cargo target path and whether compatible artifacts were reused;
- toolchain, target, features, lockfile, profile, and incremental-policy consistency;
- timing comparison when performance or cache reuse is relevant;
- final clean Git status.

## Rollback

Reverting this policy restores the prior documentation and validation behavior, but does not alter product binaries or runtime state. No Cargo target contents need migration; Cargo may safely rebuild any artifact it considers stale.
