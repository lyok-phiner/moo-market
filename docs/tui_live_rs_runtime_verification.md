# Live RS Runtime Verification

This document is the required manual gate for diagnosing benchmark-dependent RS
issues that cannot be established by workspace tests alone.

## Artifact

Build and launch the canonical binary directly:

```bash
cargo build --bin moo-tui
sha256sum target/debug/moo-tui
./target/debug/moo-tui --version
./target/debug/moo-tui
```

Close all prior TUI processes first. The displayed commit must match the source
commit being investigated.

## Renderer sentinel

A diagnostic build may temporarily replace the selected row's RS/current cell
at the final `ratatui::Cell::from` construction site in `src/tui/render.rs` with
`R9-SENTINEL`. The sentinel must be visible before engine/cache/formula changes
are considered. Remove it immediately after source-path confirmation.

## Correlated trace

The interactive run must correlate picker mutation and final rendering using:

```text
pid app_instance_id feature_state_instance_id subject
old_benchmark new_benchmark assignment_generation
raw_rs raw_5m raw_15m raw_30m raw_60m formatted_cell_text
```

A missing sentinel or mismatched artifact stops the investigation. Passing
workspace tests is not evidence that the user's running binary uses the same
renderer.
