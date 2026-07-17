# TUI Formatter Governance

Status: Normative for `src/tui/` display formatting.

## Authority

Shared, behavior-identical numeric display rules belong in:

```text
src/tui/formatter.rs
```

The formatter module is presentation-only. It must not perform market-data calculations, unit conversion, sorting, color classification, state changes, or string-to-number parsing.

## Governed shared formatters

- `format_decimal_2(f64)` — finite value, two decimals, `-` when non-finite.
- `format_signed_decimal_2(f64)` — finite value, explicit sign and two decimals, `-` when non-finite.
- `format_signed_percent(f64)` — already-calculated percentage, explicit sign and two decimals, `%`, `--` when non-finite; both zero signs display as `+0.00%`.

## Required usage

A TUI call site must use the shared formatter when all semantics match exactly:

- same input unit;
- same sign policy;
- same precision;
- same placeholder;
- same zero/negative-zero behavior;
- no width-specific padding or truncation.

Direct duplicate numeric format expressions and duplicate local wrappers are prohibited.

## Allowed local formatters

A local formatter is allowed only when its contract is intentionally different, such as:

- adaptive precision (`.4` below 1, `.2` otherwise);
- compact width-dependent precision;
- leading-space alignment;
- timestamps, ranges, movement labels, symbols, or quantities;
- a different placeholder or zero-sign contract;
- parsing an existing display string before applying a domain-specific rule.

The function name and nearby tests must make the distinct contract clear. A local formatter must not duplicate a shared contract under a feature-specific name.

## Change workflow

1. Search `src/tui/` for existing equivalent formatting.
2. Reuse `tui::formatter` when semantics match.
3. Add a shared formatter only for a repeated, stable display contract.
4. Migrate only behavior-identical call sites.
5. Keep layout, color inputs, calculations, and state independent of the formatted string.
6. Add centralized contract tests and affected-panel regression tests.
7. Run `tui_formatter_governance_tests`, TUI architecture tests, formatting, check, Clippy, and relevant render tests.

## Prohibited patterns

Outside `src/tui/formatter.rs`, production TUI code must not reintroduce direct behavior-identical expressions for:

```text
format!("{value:.2}")
format!("{value:+.2}")
format!("{value:+.2}%")
```

Equivalent positional or differently named expressions are also prohibited when they implement the same contract.

## Evidence

This policy implements the presentation responsibility in project `governance/LAYER_RULES.md`, the `tui` responsibility in `governance/MODULE_RULES.md`, and the safe duplicate-extraction rules in `governance/REFACTORING_RULES.md`.
