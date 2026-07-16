# Live Acceptance Harness

## Overview

`scripts/run-live-acceptance.py` is the reusable daemon/TUI PTY harness. Expectations live in JSON profiles under `test-manifests/live-profiles/`; the harness is not duplicated per phase.

## Example

```bash
scripts/run-live-acceptance.py \
  --profile benchmark-history-qqq-request \
  --socket-path /tmp/moo-acceptance-qqq.sock \
  --tui-diagnostic-path /tmp/moo-acceptance-qqq-tui.jsonl \
  --daemon-diagnostic-path /tmp/moo-acceptance-qqq-daemon.jsonl \
  --timeout 45 --cooldown 10 \
  --terminal-cols 160 --terminal-rows 45 \
  --artifacts-dir ../artifacts/my-phase/live
```

Optional `--config-path` sets `MOO_CONFIG_PATH`; `--skip-build` uses existing debug binaries.

## Ownership and cleanup

The harness:

1. refuses to delete pre-existing socket, diagnostics, or state paths;
2. creates separate daemon and TUI process groups;
3. records PIDs and owned files in `ownership.json` while running;
4. sends `q` to the PTY, then uses bounded SIGTERM/SIGKILL only for its own process groups;
5. records and validates the owner UID for interrupted-run cleanup;
6. removes only the socket/state paths it created;
7. retains diagnostics, logs, validation, and metadata as evidence.

It does not use broad `pkill` and never removes generic `/tmp/moo.sock` without ownership proof. `scripts/cleanup-live-acceptance.py --ownership ...` is an explicit recovery utility for an interrupted owned run.

## Profiles

Profiles define event selectors, exact counts, correlations, duplicate constraints, legal cache transitions, retry sequences, timeout/cooldown, and environment overrides. Existing profiles:

- `benchmark-history-qqq-request`
- `benchmark-history-qqq-response`
- `benchmark-history-etf-response`
- `benchmark-history-multi`
- `benchmark-history-retry`

Add a profile by creating one JSON file; do not copy the harness.

## Validator

```bash
scripts/validate-benchmark-diagnostics.py \
  --tui /tmp/tui.jsonl --daemon /tmp/daemon.jsonl \
  --profile benchmark-history-qqq-request \
  --output /tmp/validation.json
```

Validation covers JSONL syntax, recognized events, exact counts, security filtering, generation equality, batch/request correlation, duplicate detection, legal cache transitions, and retry sequence presence.

## Artifacts

The harness records `live-summary.json`, `validation.json`, daemon log, PTY session, and copied JSONL files. `scripts/collect-phase-artifacts.py` combines command reports, validation, git state, allowlisted environment, PID/socket details, and diagnostic metadata.
