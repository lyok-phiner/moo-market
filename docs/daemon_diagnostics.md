# Daemon Diagnostics

## Overview

The daemon includes diagnostic-only infrastructure for verifying failure behavior through IPC without disrupting real OpenD connections.

## Diagnostic Flags

### `MOO_STARTUP_FEED_FORCE_FAIL`

**Type**: Diagnostic-only env flag  
**Default**: `false` (disabled)  
**Valid values**: `1`, `true` (enable); `0`, `false` (disable)

When enabled, the daemon runs the normal startup feed acquisition (connecting to OpenD, querying market state, subscribing open symbols) and then **overwrites** the `startup_feed` status with `Failed`.

This allows operators to observe `StartupFeedStatus::Failed` through `GetStatus` IPC without causing an actual OpenD connection failure.

### How it appears in `GetStatus`

Normal startup:
```json
{
  "diagnostics": { "startup_feed_force_fail": false },
  "startup_feed": { "Success": { ... } }
}
```

Force-fail startup:
```json
{
  "diagnostics": { "startup_feed_force_fail": true },
  "startup_feed": {
    "Failed": {
      "kind": "DiagnosticForceFail",
      "message": "diagnostic force fail (MOO_STARTUP_FEED_FORCE_FAIL)",
      "previous_result_present": true,
      "failed_at_unix_ms": 1782513830614
    }
  }
}
```

### Production safety

- Default is `false`.
- The daemon logs a `WARN` message at startup if enabled.
- `GetStatus` shows `diagnostics.startup_feed_force_fail: true` when enabled.
- Failure kind is `DiagnosticForceFail`, distinguishable from real `RuntimeError`.
- Must not be used in normal production operation.

## `StartupFeedFailureKind`

Distinguishes between real acquisition errors and diagnostic forced failures:

| Variant | Meaning |
|---|---|
| `RuntimeError` | Real acquisition error from OpenD or daemon service |
| `DiagnosticForceFail` | Diagnostic forced failure (e.g. `MOO_STARTUP_FEED_FORCE_FAIL`) |
