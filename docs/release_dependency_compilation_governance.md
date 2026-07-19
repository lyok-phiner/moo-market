# Release Dependency Compilation Deep Dive

## Scope and evidence

Release compilation decisions require Cargo timing, duplicate-tree, feature-tree, and normal/build graph evidence. Cargo remains freshness authority and the main-checkout target remains governed by Phase-031/032.

The executable analysis inventory is `docs/release_dependency_compilation_registry.toml`.

## Contributor analysis

The controlled clean timing baseline identified the Moo library and daemon binary as the largest units. Dependency contributors were `toml_edit`, Ratatui, `regex-automata`, Tokio, and tracing-subscriber. The mandatory benchmark example also contributes but cannot be removed because it produces release performance evidence.

The application crate remains dominant. Splitting binaries into different product feature sets was rejected because validation tiers must retain identical features and behavior, and both coordinated binaries plus the benchmark are release artifacts.

## Feature review

### tracing-subscriber

Daemon logging requires:

- `EnvFilter` directive parsing;
- formatted event output;
- subscriber registry and tracing integration.

The project does not use the `log` facade as its diagnostic API and release logs do not require ANSI terminal coloring. Therefore tracing-subscriber now disables default features and enables only `env-filter` and `fmt`. The fmt layer explicitly sets `with_ansi(false)`, preserving deterministic plain-text operational logs.

This removes `nu-ansi-term`, `tracing-log`, and `valuable` from the locked graph. It does not remove regex-automata because EnvFilter requires it; removing EnvFilter would change runtime log-level behavior and is prohibited.

### Ratatui and Crossterm

Ratatui defaults remain. Directional price flash explicitly uses and tests underline color, and its Crossterm backend is required by `moo-tui`. Crossterm events and terminal lifecycle are runtime capabilities. Feature reduction was investigated and rejected where transitive defaults remained or behavior would change.

### Tokio

The declared Tokio features map to production networking, IO utilities, timers, macros, multi-thread runtime, synchronization, and shutdown signals. No feature is removed.

### TOML and protobuf build path

Phase-030 already narrowed TOML to parse-only and removed release-time prost code generation. Those optimizations remain unchanged.

## Duplicate versions

Remaining duplicates are transitive compatibility splits:

- hashbrown via Ratatui/LRU and TOML/indexmap;
- rustix via Crossterm and the tempfile dev/benchmark dependency;
- unicode-width via unicode-truncate and Ratatui.

No direct dependency pin or patch is introduced because it would force upstream compatibility changes without measured product benefit. Duplicate-version presence alone is not authorization to alter dependency semantics.

## Measurement

Changing tracing-subscriber features invalidated ten units while retaining 89 fresh units. The feature-change release build took 82.665 seconds. An immediate unchanged repeat took 0.147 seconds with 99 fresh units and zero compiling units.

These measurements prove bounded graph invalidation and warm reuse. They do not isolate a statistically significant clean-build wall-time improvement for a small dependency subset. The accepted measurable improvements are:

- feature graph lines: 597 to 569;
- three transitive packages removed;
- ANSI/log-bridge compile paths removed;
- warm build returns to zero compiling units after the one-time invalidation.

No stronger wall-time claim is made. Final release timing and Cargo Fresh/Compiling evidence remain recorded by the governed release pipeline.

## Runtime and artifact equivalence

Runtime equivalence is protected by:

- unchanged EnvFilter parsing and typed invalid-filter errors;
- unchanged formatted structured tracing output, now explicitly non-ANSI;
- unchanged daemon/TUI binaries and release profile;
- unchanged Tokio, Ratatui, Crossterm, IPC, config, and benchmark capabilities;
- full locked tests and five-run benchmark;
- current-commit binary identities;
- exact package inventory and SHA-256 verification.

Binary bytes may change because dependency features and current commit identity changed. Artifact equivalence means the governed artifact set, identities, capabilities, and checksums are valid, not that old and new binaries are byte-identical.

## Stale artifacts and rollback

Every release still runs Cargo build. Cargo rebuilds feature-invalidated units, identity validation rejects prior-commit binaries, and package checksums are recomputed.

Rollback restores tracing-subscriber default features and removes `.with_ansi(false)`. Cargo then invalidates the affected dependency/application units and rebuilds them. No data, config, IPC, or deployment migration is required.
