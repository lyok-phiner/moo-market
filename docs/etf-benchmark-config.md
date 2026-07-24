# ETF Benchmark Configuration

## Purpose

This document describes the per-subject Relative Strength benchmark configuration model.

## Subject vs benchmark distinction

- **RS subject**: A security for which Relative Strength is calculated.
- **RS benchmark**: The reference security against which a subject's return is compared.

A subject can be any security. A benchmark must be a member of the authoritative remote ETF group (unless it is the global default US.QQQ).

ETF-group securities are excluded as RS-ranked subjects but may serve as benchmark inputs.

## Default benchmark

When a subject has no explicit benchmark override:

```
benchmark = US.QQQ
source = Default
```

This is the global fallback. No ETF membership validation is required.

## Manual override format

Benchmark assignment configuration was removed in RS-DECOM-003. ETF membership and ranking remain runtime features, but no user configuration or persistence path assigns RS benchmarks.

## Validation rules

| Scenario | Result |
|---|---|
| No override | Default QQQ |
| Explicit QQQ | QQQ (source: Explicit) |
| Explicit non-QQQ in ETF group | Configured benchmark |
| Explicit non-QQQ not in ETF group | Error |
| Explicit non-QQQ with unavailable ETF membership | Error |
| Self-benchmark (subject == benchmark) | Error |
| Invalid subject or benchmark | Error |

## Explicit invalid behavior

An explicitly configured non-QQQ benchmark that fails validation (not in ETF group, membership unavailable, malformed, etc.) **does not silently fall back to US.QQQ**. A typed error is returned.

## Configuration examples

Benchmark overrides are no longer accepted as application configuration.

## TUI picker workflow

The normal user workflow is the TUI benchmark picker: focus a Watchlist
symbol, press `b`, choose one of the supported ETF entries, or choose
`Use default benchmark`, then press Enter. Esc cancels without changing the
assignment. The picker uses the same approved ETF manifest as the existing ETF
benchmark presentation and keeps full market-qualified `Security` identities.
Assignments are stored in the atomic local benchmark-assignment store and are
loaded on the next TUI startup. TOML remains the advanced/manual configuration
path.

## Runtime behavior

The TUI resolves each active Watchlist subject to one benchmark, preserves the
subject-to-benchmark association in the RS plan, and sends the existing batch
securities. Benchmark series are cached by full `Security`; shared benchmarks
are reused by multiple subjects. A missing assigned benchmark leaves only its
dependent subject pending/unavailable and never silently substitutes QQQ.

Watchlist ownership remains membership-only. Benchmark configuration and RS
runtime state remain owned by the existing configuration and TUI relative-
strength feature owners. No new IPC endpoint or market-data path is introduced.

The Watchlist `RS ETF` column displays the effective benchmark for each visible
symbol. The cell contains the symbol portion only, such as `QQQ`, `XLK`, or
`SMH`. A subdued value means the symbol uses the effective default; an
emphasized value means it has an explicit override. Press `b` to change the
selected symbol's benchmark. If the assignment cannot be resolved safely, the
cell displays `-` rather than inventing a fallback.

Inside the picker, press `/` to enter live ETF search. Search is case-insensitive
and matches the existing ETF code, industry/name label, and category text. Press
Enter once while searching to leave search mode and retain the current match;
press Enter again to apply it. `Esc` first leaves search mode and clears the
query, then closes the picker when pressed again. `Ctrl+U` clears the query.
The default row is shown for an empty query or a query matching `default` or the
effective default code.

## What this phase does not implement

- Automatic benchmark selection (sector, correlation, volatility, AI).
- User-editable benchmark UI.
- Database persistence for assignments.
- Per-Watchlist-group, per-timeframe, or composite benchmarks.
- Multiple simultaneous benchmarks per subject.
