# Fable TUI Visual System

This document is the product authority for TUI color usage.

## Active palette

The TUI has exactly one active palette: **Fable**.

| Semantic role | Hex | RGB |
|---|---|---|
| Background | `#0B1320` | `11, 19, 32` |
| Surface | `#111C2C` | `17, 28, 44` |
| Border | `#29364B` | `41, 54, 75` |
| Text primary | `#F0F1F2` | `240, 241, 242` |
| Text secondary | `#979BA2` | `151, 155, 162` |
| Text muted | `#6E7887` | `110, 120, 135` |
| Accent | `#5A9FE8` | `90, 159, 232` |
| Positive | `#38C994` | `56, 201, 148` |
| Negative | `#F06B75` | `240, 107, 117` |
| Warning | `#D7B56D` | `215, 181, 109` |

Market convention is positive/gain green and negative/loss red.

## Architecture

`src/tui/theme.rs` defines the immutable palette and all semantic styles. `App::theme()` returns that single palette. Renderers consume semantic roles and must not select themes or embed product colors.

The application background uses Background. Selected rows and modal bodies use Surface. Normal borders use Border; focused borders and titles use Accent. Symbols use Text primary. Quiet metadata uses Text secondary or Text muted. Pending data uses Warning; errors use Negative.

Market Breadth uses a continuous magnitude gradient. Exactly 0% is near-white neutral (`#EEF0F2`); positive values interpolate toward deep green (`#00844E`), and negative values interpolate toward deep red (`#C42C3E`). Intensity is `clamp(abs(percent) / 10, 0, 1)`, so adjacent magnitudes can render distinct colors without fixed buckets. Limit and infinity ranges clamp to the directional endpoint. Directional buckets with signed magnitude `abs(percent) >= 7.0` receive bold emphasis to mark extreme breadth conditions while retaining the same hue interpolation. Neutral 0% and unavailable/unknown buckets are never bolded.

## Removed behavior

Runtime theme switching, theme configuration, environment theme overrides, theme persistence, and multiple palette implementations are not product features. The former `t` key is unbound. An old TOML `[tui].theme` field is accepted only for backward deserialization and is inert.

## Renderer rule

Do not add `Color::...` product colors to feature renderers. New visual meaning must be represented by a semantic helper in `src/tui/theme.rs`. Terminal reset/default mechanics are the only technical exception.
