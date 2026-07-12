# TUI Theme Framework

## Purpose

This document is the project authority for TUI color usage. All new TUI components and modifications must use the semantic definitions from `src/tui/theme.rs`. Render modules must not introduce ad-hoc raw colors when an existing semantic role applies.

## Supported terminal background

Built-in themes target black or dark terminal backgrounds with standard ANSI colors.

## Framework architecture

```text
AppConfig.tui.theme (ThemeName)
 -> theme_by_name registry
 -> one immutable &'static TuiTheme resolved at TUI startup
 -> App::theme()
 -> semantic style methods used by renderers
```

Renderers never select a concrete theme or contain concrete semantic colors. The configured startup theme is resolved from config; the active session theme can be cycled at runtime with `t`.

## Configuration

```toml
[tui]
theme = "high_contrast"
```

Runtime cycle order is `high_contrast -> classic -> colorblind_safe -> high_contrast`. The switch is immediate and session-only: no TOML file is rewritten, and restart returns to the configured startup theme.

Environment override:

```bash
MOO_TUI_THEME=colorblind_safe cargo run --bin moo-tui
```

Precedence is built-in default, TOML, then environment. The default is `high_contrast`. Supported stable names are `high_contrast`, `classic`, and `colorblind_safe`. Invalid explicit values fail and list supported names.

## Theme design principles

- Separate semantic meaning from concrete palette.
- Keep meaning consistent across panels.
- Preserve readability without color.
- Keep selection visible without erasing gain/loss meaning.
- Resolve the active theme once; do not allocate or parse per frame.

## Semantic color roles and built-in themes

| Role | high_contrast | classic | colorblind_safe |
|---|---|---|---|
| symbol | Yellow | Yellow | Yellow |
| positive | Green | Green | LightCyan |
| negative | LightRed | LightRed | LightMagenta |
| neutral | White | White | White |
| primary_text | White | White | White |
| secondary_text | Gray | DarkGray | Gray |
| pending | Gray | DarkGray | Gray |
| border | Gray | DarkGray | Gray |
| title | LightCyan | Cyan | Cyan |
| selection_marker | Cyan | Cyan | LightCyan |
| warning | Yellow | Yellow | Yellow |
| error | LightRed | LightRed | LightRed |
| live | Green | Green | LightCyan |
| membership | Cyan | Cyan | Yellow |
| detail_owner | Cyan | Cyan | Cyan |
| new_item | Cyan | Cyan | LightCyan |

`high_contrast` preserves Phase 314 behavior. `classic` is restrained but readable on black. `colorblind_safe` is a colorblind-conscious palette using cyan/magenta separation; it is not a medical accessibility certification.

## Component usage rules

### Core Symbols
Symbol code uses `symbol`; price uses `primary_text`; signed percent uses `change_style`; missing values use `pending`; border/title use their roles.

### Watchlist
Symbol uses `symbol`; last price uses `primary_text`; signed fields use `change_style`; selected rows use a fixed-width `› ● ` marker prefix styled with `selection_marker`; W uses `membership`; LIVE uses `live`.

### Rank
Symbol uses `symbol`; signed 5m value uses `change_style`; selected rows use a fixed-width `› ● ` marker prefix styled with `selection_marker`; movement retains arrows; NEW uses `new_item`; ▶ (detail owner) uses `detail_owner`; stale/error use warning/error.

### Selected Symbol Detail
Symbol heading uses `symbol`; values use `primary_text`; gain/loss uses `change_style`; labels use `secondary_text`.

## Gain/loss rules

All positive, negative, zero, and unavailable values use `TuiTheme::change_style` or `change_style_from_text`. Renderers must not implement sign-to-color branches.

## Symbol rules

All ticker/security code presentation uses `TuiTheme::symbol_style()` unless a documented exception is approved.

## Selection rules

Selection is indicated by a fixed-width `› ● ` marker prefix in the first column, styled with `selection_marker_style()`. Unselected rows use four spaces to preserve column alignment. No background color, reverse-video, or row-wide foreground override is applied for selection. Per-column semantic colors (symbol, positive, negative, neutral, pending, membership, live, detail_owner, new_item) remain visible on selected rows.

## Border/title rules

Use `border_style()` and `title_style()`.

## Status rules

Warning, error, live, membership, detail owner, and new item roles are semantic, not decorative.

## Accessibility and non-color cues

Color is supplementary. Preserve `+`/`-`, `↑`/`↓`, LIVE, W, ▶, Stale, Error, NEW, and `› ● ` (selection marker).

## Forbidden patterns

- User-facing `Color::DarkRed` on black.
- Renderer-local raw semantic `Color` values.
- Renderer-local `ThemeName` matching or theme construction.
- Renderer-local gain/loss branches.
- Reusing an unrelated semantic role.
- Selection background color, reverse-video, or row-wide foreground override.
- Selection marker literals outside the constants in `render_helpers.rs`.

Exceptions are limited to theme definitions, tests, or documented local decoration without an existing role.

## How to add a new theme

1. Add a stable `ThemeName` variant and serialized name in config.
2. Define every semantic field once in `theme.rs`.
3. Register it in `theme_by_name`.
4. Add it to this comparison table and example configuration documentation.
5. Add config, registry, semantic, renderer, and governance tests.
6. Validate it on a black-background terminal and explain it in the phase report.

## How to add a new semantic role

1. Confirm no existing role fits.
2. Add the field to `TuiTheme` and every built-in theme.
3. Add a semantic method when appropriate.
4. Update this table and component rules.
5. Add tests and phase-report rationale.

## Review checklist

- [ ] Does the component use the active `App::theme()`?
- [ ] Does it use existing semantic roles?
- [ ] Are symbols rendered with symbol style?
- [ ] Are positive/negative/zero/None values handled by the shared helper?
- [ ] Is it readable on black?
- [ ] Are non-color cues preserved?
- [ ] Are selection/focus states readable in all themes?
- [ ] Were all three themes tested?
- [ ] Was this document updated for new themes or roles?
- [ ] Does the phase report confirm compliance?

## Testing requirements

Tests must cover stable names, registry lookup, every role in every theme, configuration precedence and invalid values, renderer independence from concrete colors/theme variants, text/layout stability, style differences, and code/document table consistency.

## Examples

```rust
let theme = app.theme();
Cell::from(symbol).style(theme.symbol_style());
Cell::from(change).style(theme.change_style(Some(value)));
```

Future TUI tasks must state:

> Theme compliance: Follow `/home/phiner/projects/moo/code/docs/tui-theme.md`. Do not add raw semantic colors in render modules. Any new semantic role must update `theme.rs`, `tui-theme.md`, and tests.

## Relative-strength heat palette

Watchlist heat cells use `TuiTheme::relative_strength_heat_style`; renderers contain no concrete colors. High contrast/classic use red-to-light-red for negative and green-to-light-green for positive. Colorblind-safe uses magenta/light-magenta versus cyan/light-cyan. Neutral uses the theme neutral role and gap/pending uses the heat-gap role. Density glyphs provide a non-color intensity cue; sign remains color-driven in v1 and the selected detail supplies an explicit signed numeric value. Runtime `t` switching restyles cells without mutating engine data.
