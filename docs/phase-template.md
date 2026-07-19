# Short Phase Template

## Goal

## Baseline

## Allowed scope

## Forbidden scope

## Hard gates

If a mandatory observed-directly item fails: status = BLOCKED, stop, and do not claim completion.

## Execution profile / test manifest

## Failure rule

## Artifacts

## Agent Workspace and Build Cache Impact

- Execution workspace path and type:
- Linked worktree used:
- Temporary or copied repository used:
- Cargo target path and reuse status:
- Toolchain/target/features/lockfile/profile consistency:
- Incremental artifact policy:
- Relevant warm/clean timing comparison:
- Command results executed rather than cached as passes:

## State Ownership Impact

- Business state added or changed:
- Single owner and writer:
- Cache added or changed; invalidation policy:
- Daemon/TUI duplicate value; presentation-only justification:
- Refresh/update direction change:
- Lifetime/generation/persistence/disposal change:

## Test Infrastructure Impact

- Test target categories added or changed:
- Fixtures added/changed/removed and registry impact:
- CWD/environment/filesystem/network/OpenD assumptions changed:
- Isolation and cleanup strategy:
- Focused and full-suite results:

## IPC Contract Impact

- Registry variants added/changed/removed:
- Compatibility classification and version impact:
- Request/response/event ownership impact:
- Error-contract impact:
- Representative encoded sizes before/after:
- Event ordering/backpressure/recovery impact:
- Duplicate DTO analysis:
- Compatibility fixtures changed:

## Domain Model Impact

- Models/services added, changed, or removed:
- Model class and single business-rule owner:
- Invariant/validation/identity/ordering impact:
- DTO/IPC compatibility impact:
- Duplicate logic removed or introduced:
- Renderer/calculation boundary impact:
- Migration and fixture impact:
- Domain tests added/changed:

## Observability Impact

- Metrics added/changed/removed and owner:
- Structured log events/fields/levels changed:
- Error class/retryability impact:
- Diagnostic context propagation impact:
- Diagnostic sink/schema/bounds impact:
- Startup/IPC/OpenD lifecycle visibility impact:
- Renderer/domain/DTO logging-boundary impact:
- Observability tests added/changed:

## Security and Data Safety Impact

- Sensitive classes and owners affected:
- Credentials/secrets introduced or explicitly absent:
- Log/error/diagnostic exposure and redaction impact:
- Configuration validation/environment impact:
- IPC validation/size/error/socket-permission impact:
- Cache/file permissions, atomicity, lifetime, cleanup, and migration:
- Dependency/unsafe/advisory review:
- Security tests and runtime limitations:

## Release Engineering Impact

- Package/toolchain/lock/feature impact:
- Build metadata and reproducibility impact:
- Validation/CI gate impact:
- Binary/package inventory and checksum/signing impact:
- Config/persistence/IPC migration impact:
- Rollback/failed-release impact:
- Release tests/build evidence and limitations:

## Operational Readiness Impact

- Health signals/states and operator action impact:
- Automatic/manual recovery impact:
- Startup/shutdown/background-task cleanup impact:
- Diagnostics/support-bundle safety impact:
- Backup/restore/schema/verification impact:
- Maintenance/upgrade/rollback impact:
- Incident response, tests, and limitations:

## Performance Benchmark Impact

- Benchmarks/metrics/hot paths affected and owner:
- Workload, profile, environment, and sample count:
- Before/after distribution or recorded baseline:
- Absolute/relative threshold impact:
- CPU/RSS/allocation/clone/lock/task/channel impact:
- Correctness coverage preserved:
- Benchmark gate result and unavailable observational metrics:

## Architecture Dependency Impact

- Modules/layers/owners affected:
- Dependency edges added/removed and reasons:
- Cycle/SCC impact:
- Coupling/external crate impact:
- Responsibility/state/boundary impact:
- Exceptions and removal plan:
- Graph/boundary/full test evidence:

## Modularity and Refactoring Impact

- Files/modules/layers/owners affected:
- Touched oversized files and old/new line counts:
- Dependency edges/exceptions/SCCs/external crates before/after:
- Duplicate helper/facade/adapter impact:
- Cohesion benefit and semantic extraction boundary:
- State/public API/IPC/config/persistence/performance impact:
- Risks, rollback, and deferred follow-up:
- Graph/ownership/boundary/focused/full test evidence:

## Architecture Modernization Roadmap Impact

- Roadmap entries/waves/status changed:
- Candidate prerequisites satisfied or deferred:
- Before/after dependency graph evidence:
- Ownership and state ownership impact:
- IPC compatibility and migration impact:
- Performance evidence/threshold impact:
- Rollback evidence:
- Next eligible roadmap item and remaining risks:

## Report
