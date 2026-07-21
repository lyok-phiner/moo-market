# TUI Renderer Layout Composition — Phase-055

## Scope and decision

Phase-055 extracts only the deterministic responsive dashboard layout policy
from `render.rs` into private `render_layout.rs`. It makes no UI redesign and
changes no App state, IPC, daemon/domain model, worker lifecycle, refresh,
generation, stale-result, timeout, event, or rendering policy.

`render_layout.rs` maps a supplied terminal `Rect` to dashboard panel `Rect`s.
It has no `App`, `Frame`, IPC request, transport, filesystem, daemon, OpenD,
state/cache/workflow declaration, or mutation dependency. The top-level
renderer retains widget construction, theme/style selection, model reads,
render ordering, and the deliberately existing viewport observation used for
group-tab scroll reconciliation.

## Responsibility inventory

| Responsibility | Owner after Phase-055 | Classification | Disposition |
|---|---|---|---|
| Responsive breadth/rank/watchlist geometry and left-stack geometry | private `render_layout.rs` | Pure deterministic layout policy | Extracted. Its terminal-size tests moved with the policy. |
| Application chrome, popup/status placement, page routing | `render.rs` | Renderer composition using App presentation state | Retained: depends on App visibility/page state and widget rendering. |
| Dashboard panel ordering and widget composition | `render.rs` plus existing private panel modules | Presentation rendering | Retained: it reads App/model/theme and invokes panel renderers. |
| Watchlist table rows, selection styling, RS values, price flash | `render.rs` | State-dependent presentation rendering | Retained: reads current App presentation state; no business or IPC writes. |
| Visible group tabs | `render.rs` | Presentation with bounded layout observation | Retained: it calls the existing interior-mutable viewport-width observation for App's group-scroll reconciliation. Do not generalize it as renderer state ownership. |
| Detail/stock/rank/breadth/ETF/core panel widgets | existing `render_*` modules | Feature-local presentation | Unchanged. |

## Preserved model and ownership boundaries

Renderers consume App presentation accessors and `tui::model` presentation
values. `render_layout.rs` consumes only Ratatui layout primitives and
renderer-local width constants. It does not turn layout into a domain/API
contract and introduces no new mutable owner.

The extraction preserves the same responsive thresholds, constraint ordering,
rectangles, and draw order. App remains the main-thread writer; renderers do not accept `&mut App`,
perform IPC, execute I/O, manage worker lifetimes, or make stale-result
decisions.

## Evidence and rollback

The moved terminal-size unit tests verify wide, constrained, narrow, tiny, and
short-height layouts. Existing TUI architecture, theme, renderer boundary, and
representative frame-performance tests continue to cover the unchanged
presentation path.

Rollback is local:

1. restore `render_layout.rs` constants/functions/tests to `render.rs`;
2. remove the private module registration and imports; and
3. restore the direct calls in `render.rs`.

No wire, daemon, domain, persistence, configuration, or release-binary
rollback is required.
