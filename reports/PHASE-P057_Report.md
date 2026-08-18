
## Completed automated real-Kitty validation

Harness:

```text
scripts/p057-automated-kitty.py
```

Artifact:

```text
/home/phiner/projects/moo/code/artifacts/P057/automated-kitty-20260816T225135Z
```

Terminal contract evidence is in `terminal-contract.txt` and `kitty-ls.json`:

- `TERM=xterm-kitty`;
- dedicated real Kitty process and remote-control socket;
- Kitty window reports `in_alternate_screen=true` while `moo-tui` runs;
- the child command line is the required live command;
- the controller injects only `q`, after 8/8 or the timeout deadline.

One daemon was started/reused and preserved across all sessions. The daemon PID
was `63104` for Runs #1–#4. The daemon remained running after the sessions and
returned to its baseline status after each detach. Build identity and SHA-256
records are in `build-identity.json`; the exact command is in
`exact-tui-command.txt`.

| Run | Daemon PID | Intraday FIRST_VISIBLE | RS FIRST_VISIBLE | Total | attach→8/8 |
|---:|---:|---:|---:|---:|---:|
| 1 | 63104 | 4/4 | 4/4 | 8/8 | 7.670 s |
| 2 | 63104 | 4/4 | 4/4 | 8/8 | 6.731 s |
| 3 | 63104 | 4/4 | 4/4 | 8/8 | 6.711 s |
| 4 | 63104 | 4/4 | 4/4 | 8/8 | 6.427 s |

Each run has `tui.stderr`, `metrics.json`, `cpu-samples.json`, and daemon
status-before/after files. The renderer milestone records show four RS and
four Intraday `FIRST_VISIBLE` events per run. CPU sample counts were 19, 16,
16, and 15 respectively; samples are retained for reproducibility rather than
being collapsed into an unobserved estimate.

The first real-Kitty run reached model readiness and then reached
`FIRST_VISIBLE`; therefore the requested STOP condition for a real renderer J
failure did not occur. This directly resolves the earlier generic-terminal
classification: it was an automated-terminal capability limitation, not a
product renderer failure.

## Compatibility validation

The deterministic typed-`DaemonHello` fixture test was run after the four
8/8 sessions:

```text
scripts/p057-compatibility-tests.py \\
  --output artifacts/P057/automated-kitty-20260816T225135Z/compatibility-matrix.json
```

The matrix records:

| Fixture | Mode | Decision |
|---|---|---|
| same build identity and compatible hello | debug | compatible/reuse |
| same build identity and compatible hello | live | compatible/reuse |
| different build identity, same compatible hello | debug | MUST reject |
| different build identity, same compatible hello | live | warn and reuse |
| incompatible protocol fixture | live | reject: `protocol major 99 is unsupported` |

The live mismatch path is explicitly not SHA-equality gated. Debug SHA/build
strictness remains intact. The mismatch is exercised with a deterministic
`DaemonHello` fixture, so no arbitrary incompatible production binary rebuild
was required. The production compatibility decision remains in
`src/runtime_health.rs`; the fixture mirrors the exact required protocol,
schema, capability, and debug/live identity rules and records the exact
rejection reason.

## Final evidence index

- repeated Kitty summary: `artifacts/P057/automated-kitty-20260816T225135Z/summary.json`
- per-run milestones: `run-{1..4}/tui.stderr`
- per-run metrics and CPU: `run-{1..4}/metrics.json`, `run-{1..4}/cpu-samples.json`
- daemon PID/status: `daemon.pid`, `daemon-status-*.txt`
- build identity: `build-identity.json`
- compatibility decisions: `compatibility-matrix.json`
- exact live command: `exact-tui-command.txt`

No commit, tag, or push was performed.
