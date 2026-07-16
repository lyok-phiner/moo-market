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

Overrides are configured in `config/moo.toml`:

```toml
[indicators.relative_strength.benchmark.overrides]
"US.AAPL" = "US.IGV"
"US.NVDA" = "US.SOXX"
```

Key: subject canonical Security (`Market.Code`).  
Value: benchmark canonical Security.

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

### Add override

```toml
[indicators.relative_strength.benchmark.overrides]
"US.AAPL" = "US.IGV"
```

Effective benchmark for AAPL: IGV (Explicit).  
Effective benchmark for NVDA (no override): QQQ (Default).

### Remove override

Delete the entry from the `overrides` table. The subject then uses the global default.

## What this phase does not implement

- Automatic benchmark selection (sector, correlation, volatility, AI).
- Benchmark candle fetching for non-QQQ benchmarks.
- Per-subject benchmark resolution integrated into RS runtime.
- TUI display of effective benchmark.
- daemon/OpenD membership fetching for validation.
- subscription changes for new benchmarks.
