# TUI Theme

## Purpose

This document is the project authority for TUI color usage. All new TUI components and all modifications to existing TUI components must use the semantic theme definitions from `src/tui/theme.rs`. Render modules must not introduce ad-hoc raw colors when an existing semantic role applies.

## Supported terminal background

The default palette targets a black or very dark terminal background with standard ANSI color support.

## Theme design principles

- Name visual meaning, not a favorite color.
- Keep the same meaning consistent across panels.
- Preserve full readability without color.
- Prefer high-contrast foregrounds on dark backgrounds.
- Keep selection visible without destroying gain/loss meaning.

## Semantic color roles

| Semantic role | Intended use | Default color |
|---|---|---|
| `symbol` | ticker/security code | Yellow |
| `positive` | gains, positive change, upward movement | Green |
| `negative` | losses, negative change, downward movement | LightRed |
| `neutral` | zero change, neutral values | White |
| `primary_text` | main values and labels | White |
| `secondary_text` | metadata, timestamps, countdown | Gray |
| `pending` | unavailable/pending values | Gray |
| `border` | normal panel borders | Gray |
| `title` | panel titles | LightCyan |
| `selected_fg` | selected-row text | White |
| `selected_bg` | selected-row background | Blue |
| `warning` | stale, warning | Yellow |
| `error` | errors/failures | LightRed |
| `live` | LIVE marker | Green |
| `membership` | W marker | Cyan |
| `detail_owner` | ▶ marker | Cyan |
| `new_item` | NEW movement state | Cyan |

The constants and semantic style functions in `src/tui/theme.rs` are the executable definition of this table.

## Component usage rules

### Core Symbols

- symbol code: `symbol`
- price: `primary_text`
- positive/negative/zero percent: shared `change_style`
- missing value: `pending`
- border: `border`
- title: `title`

### Watchlist

- symbol: `symbol`
- last price: `primary_text`, with existing non-color flash cue
- signed fields: shared `change_style`
- W: `membership`
- LIVE: `live`
- selected row: selection semantic roles

### Rank

- symbol: `symbol`
- 5m positive/negative/zero: shared `change_style`
- rank up/down/unchanged: positive/negative/neutral semantics
- NEW: `new_item`
- stale: `warning`
- error: `error`

### Selected Symbol Detail

- symbol heading: `symbol`
- primary values: `primary_text`
- gain/loss: shared `change_style`
- labels and metadata: `secondary_text`

## Gain/loss rules

All positive, negative, zero, and unavailable values use `theme::change_style` or `theme::change_style_from_text`. Renderers must not implement their own sign-to-color branches.

## Symbol rules

All ticker and market-qualified security codes use `theme::symbol_style()`. Future panels follow this rule unless an approved, documented exception exists.

## Selection rules

Use `theme::selection_style()` for selected containers and `theme::selected(base, selected)` when semantic foreground meaning must remain visible. Do not replace positive/negative meaning with a generic selection foreground.

## Border/title rules

Normal panel borders use `theme::border_style()`. Panel titles use `theme::title_style()`.

## Status rules

Use `warning`, `error`, `live`, `membership`, `detail_owner`, and `new_item` only for their named meanings. Do not reuse them as decorative accents.

## Accessibility and non-color cues

Color is supplementary. Important states must retain textual or symbolic cues, including `+`/`-`, `↑`/`↓`, `LIVE`, `W`, `▶`, `Stale`, `Error`, and `NEW`.

## Forbidden patterns

- `Style::default().fg(Color::DarkRed)` for user-facing values on black.
- Renderer-local gain/loss branches selecting raw `Color::Green`/`Color::Red`.
- Raw semantic colors where a theme role exists.
- Reusing an unrelated role for a new meaning.

Allowed exceptions are test fixtures, `theme.rs`, or truly local decorative colors with no semantic equivalent. Exceptions must be documented.

## How to add a new semantic role

1. Confirm no existing role fits.
2. Add the role and semantic API to `theme.rs`.
3. Add it to this document and table.
4. Add behavioral and governance tests.
5. Explain it in the phase report.

## Review checklist

- [ ] Does the new component use existing semantic theme roles?
- [ ] Are symbols rendered with symbol style?
- [ ] Are positive/negative/zero/None values handled by the shared helper?
- [ ] Is the component readable on black background?
- [ ] Are non-color cues preserved?
- [ ] Are selection and focus states readable?
- [ ] Were theme tests updated?
- [ ] Was `docs/tui-theme.md` updated if a new semantic role was added?
- [ ] Does the phase report confirm theme compliance?

## Testing requirements

Governance tests must verify document existence, role consistency, no DarkRed in render modules, shared gain/loss helpers, and shared symbol styling. Behavioral render tests must validate positive, negative, neutral, pending, and selected output.

## Examples

```rust
Cell::from(symbol).style(theme::symbol_style());
Cell::from(change).style(theme::change_style(Some(change_value)));
Block::default()
    .border_style(theme::border_style())
    .title(Line::from(title).style(theme::title_style()));
```

Future TUI task specifications must state:

> Theme compliance: Follow `/home/phiner/projects/moo/code/docs/tui-theme.md`. Do not add raw semantic colors in render modules. Any new semantic role must update `theme.rs`, `tui-theme.md`, and tests.
