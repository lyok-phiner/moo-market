# TUI UI Optimization Roadmap and Visual Audit

## Scope and decision

Phase-070 begins the TUI interface-optimization program after the architecture
stabilization phases. This is an audit and sequencing record only. It changes
no renderer, palette, layout threshold, App state, action/key mapping, IPC,
daemon/OpenD behavior, live-session behavior, ETF scope, or trading logic.

**Decision: optimize the existing keyboard-first terminal product
incrementally, behind deterministic visual and interaction evidence.** App
remains the sole main-thread presentation/UI writer; renderers consume `&App`
and remain presentation-only. UI work must not become a route to move state,
start background work, add providers, restore ETF constituent functionality,
or bypass the action-routing baseline.

The roadmap deliberately distinguishes:

```text
presentation improvement -> renderer/theme/layout/label change
workflow discoverability -> existing Action/help/status presentation change
business/remote behavior -> out of scope; daemon/OpenD/IPC authority remains unchanged
```

No major redesign is authorized by this roadmap.

## Audit method and evidence quality

The audit reviewed deterministic renderer structure and tests, terminal-size
layout rules, theme/component policy, help/status text, action/help ownership,
existing transition fixtures, and the historical PTY text artifacts under
`artifacts/phase-*`.

Historical PTY captures are context only, not a current visual baseline: they
contain terminal escape/partial-frame output and predate this phase. They must
not be treated as an approval of current spacing, color, or data presentation.
Before a visual implementation phase, capture stable deterministic frames at
specified dimensions and state fixtures, compare normalized text/cell styles,
and run an optional manual terminal review on a current daemon only when one is
available. No OpenD/network data is required for deterministic visual tests.

## Current interface inventory

| Area | Current behavior | UX observation / issue | Priority |
|---|---|---|---|
| Application chrome and bottom status | Application background, optional diagnostics, main content, and one-row bottom status bar; idle state is `Ready`, active status is severity-labelled | Compact default protects scan space, but the active status line carries only the latest status and does not itself communicate panel focus, key mode, or freshness at a glance | P1 visual hierarchy; P2 discoverability after baseline capture |
| Dashboard composition | Core symbols optionally consume three rows; responsive layout places breadth/ETF left, Top30/rank middle, Watchlist right; narrow layouts hide breadth then stack rank/watchlist | Information density is intentional, but users need evidence of which panel/row gets priority at wide, constrained, narrow, and short terminal sizes before tuning thresholds | P0 baseline capture; P1 layout tuning only after comparison |
| Watchlist groups and table | Group tabs above watchlist; Watchlist table presents selection marker, symbol, change, last, and responsive RS columns | Tabs use bracket labels and arrows, while Watchlist selection uses a dot marker; active group versus tab cursor/focus can be visually subtle in dense terminal output. Existing viewport observation must remain App-owned | P1 clarity candidate; preserve tab cursor, active group, scroll, and `Cell` observation behavior |
| Watchlist quote readability | Symbol is bold; change and last use market direction; bounded price flash underlines latest changes | Direction is available through color and flash, but no audit-approved decision yet establishes whether typography/column emphasis is sufficient under monochrome, narrow, or rapid-update conditions | P1 accessibility/readability study; no market-data formatting change without fixtures |
| Core symbols strip | Up to four configured symbols shown in compact fixed-width cells; below width 89 it reports a narrow-terminal warning | Strong quick-market context at normal widths, but fixed three-row height and the abrupt narrow warning need deterministic width/state review before changing density or fallback wording | P0 width baseline; P1 compact fallback candidate |
| Top30 / rank | Table has marker, movement, 5m%, symbol/live dot, and last; title carries freshness/status suffix | Movement, live state, and change are useful but compete for limited width; current owner-local rank selection and identity reconciliation must remain untouched | P1 column-label/readability candidate after rank width snapshots |
| ETF benchmark panel | Optional left-stack ETF table, loading/empty messages, selected marker, and focused title affordance | ETF availability and focus affect panel cycle; loading/empty/focused copy is useful but needs small-area capture for clipping and comparable hierarchy with rank/watchlist | P1 visual consistency candidate; no ETF universe/feature expansion |
| Market breadth | Width-aware vertical bars, percentage column, directional gradient/extreme emphasis, stale/error/loading states | Semantically rich and responsive, but it is hidden before the rank/watchlist stack at narrower widths; validate discoverability and stale/error distinction at each threshold before changing geometry | P1 state/readability candidate; preserve source data and breadth calculations |
| Selected-symbol detail panel | Optional dashboard bottom panel with scroll range title, field/value table, candles and diagnostics | Comprehensive but potentially tall and dense; focus/scroll state, viewport measurement, and documented action fallthrough make it a high-risk interaction surface | P0 current-state visual/scroll baseline; P2 progressive disclosure only after action fixtures and no behavior change plan |
| Stock Detail page | Dedicated header, loading/error state, quote summary, and `Esc/q Back` hint | The workflow is clear at normal size, but header/body/bottom-hint allocation and loading-to-loaded continuity need fixed-frame audit at narrow/short sizes | P0 visual lifecycle baseline; P1 hierarchy/empty-state candidate; preserve origin/generation semantics |
| Help overlay | Full-screen popup with controls, IPC list, safety boundary, and status-label explanation | It is authoritative but long, dense, and includes context-sensitive wording; it is a high-value discoverability surface but must remain aligned with `input.rs` and `App::apply` behavior | P0 help/action accuracy audit; P1 scannability candidate after exact mapping matrix |
| Group picker and manual add | Top-of-screen popup regions with picker rows or inline input hints | Controls are visible while open, but picker error/selection/scroll and manual focus restoration are behaviorally coupled to modal routing | P1 modal affordance/spacing candidate; preserve modal precedence and focus restoration |
| Diagnostics and live state | Optional expanded diagnostics has socket, group, daemon/feed, rows, data state, live health/age/gap/recovery/integrity fields | Excellent support detail but very dense and can be hard to scan; default-hidden policy is correct, while grouping/label clarity needs a controlled readability audit | P1 diagnostics hierarchy; never hide error/integrity facts or alter observation/lifecycle semantics |

## Visual-system review

### Existing strengths to retain

- One active semantic theme API centralizes surfaces, text, status, selection,
  borders, change direction, price flashes, and breadth presentation.
- Standard panel, popup, table-header, and titled-block helpers reduce ad hoc
  renderer styling.
- Focus is represented through border/title/marker semantics rather than
  renderer-owned state.
- Layout policy is private and deterministic in `render_layout.rs`; responsive
  RS columns already have threshold tests.
- Loading, stale, error, empty, pending, live, and integrity states have
  distinct renderer paths and must remain visible.

### Audit finding: visual-system documentation mismatch

`docs/tui-theme.md` declares a Fable hex/RGB palette, whereas
`src/tui/theme.rs` and executable `tui_theme_governance_tests.rs` currently
specify the sole active palette as **Terminal Black** (`Color::Black`, gray,
cyan, light-green, light-red, yellow). This is a documentation/product-source
conflict, not evidence that either palette should be changed in Phase-070.

**P0 prerequisite for any color/style implementation:** conduct a narrowly
reviewed visual-system source-of-truth correction. It must choose and document
the approved current product palette, synchronize the product document and
executable assertions, preserve one active palette and semantic renderer API,
and include terminal contrast/manual review evidence. It must not add runtime
theme switching, configuration, multiple palettes, raw renderer colors, or a
visual redesign by documentation drift.

### Visual review priorities

| System dimension | Current rule | Audit risk | Roadmap response |
|---|---|---|---|
| Colors and semantic roles | Theme owns product colors; renderers use role APIs | Product documentation and executable palette disagree | P0 source-of-truth correction before palette work |
| Borders and focus | Normal/focused semantic border roles; active panel titles vary by renderer | Dense three-panel dashboard can make current focus less obvious, especially on terminal color limitations | P1 compare focused/unfocused deterministic style frames; change only semantic theme/component policy if evidence supports it |
| Selection and active state | Dot selection marker; group tabs distinguish selected/focused and active group | Row selection, group cursor, and active group are different concepts that can compete visually | P1 capture all combinations; retain separate state meanings and do not merge state owners |
| Spacing and density | Fixed row heights plus responsive layout/column thresholds | Short/narrow layouts may show abrupt hiding/stacking or dense information without a current capture corpus | P0 capture matrix; P1 threshold/label changes only with before/after fixtures |
| Labels and status | Tables use terse headings; help and diagnostics carry long explanatory strings | Compact labels favor scanning; help/diagnostics favor completeness; inconsistency can slow discovery | P1 terminology and grouping audit tied to exact Action/state semantics |
| Table readability | Direction color, symbol emphasis, responsive RS windows, fixed rank/ETF widths | Width loss and terminal color capability could reduce column comprehension | P1 monochrome/narrow/readability validation; preserve numeric data and ordering |
| Status indicators | Bottom line severity and optional diagnostics; live/pending/error styles | Current state is available but may be too distributed across title, table, status line, and diagnostics | P1 state-location audit; P2 compact status summary only after no-observability-loss proof |

## Trading-workflow review

This TUI is a read-oriented market-monitoring workflow. It is not a trading
execution surface and must not gain order-entry or trading logic.

| Workflow | Current discovery/action path | Speed/clarity finding | Improvement class |
|---|---|---|---|
| Scan market context | Core strip -> breadth/ETF/rank/watchlist dashboard | Normal-width dashboard supplies several useful signals concurrently; priority changes at width thresholds require visual evidence before optimization | P0 capture; P1 hierarchy refinement |
| Find and inspect a watchlist symbol | Watchlist selection -> optional detail or Enter -> Stock Detail | Keyboard path is direct; distinction between dashboard detail and Stock Detail needs clearer visual/help validation, not a routing change | P1 copy/hierarchy review; preserve action precedence |
| Compare movers | Rank panel with movement/5m/live columns; focus via `m`/Tab | Useful compact data, but width competition and focus discoverability need frame review | P1 rank readability |
| Inspect ETF benchmark state | Tab cycle/focus -> ETF rows | Existing limited benchmark panel is intentionally bounded; loading/empty/focused affordances need consistency audit only | P1 consistency; no ETF expansion |
| Change Watchlist group | `g` picker or Watchlist group tabs -> Enter | Modal picker is discoverable via help; tabs are efficient but stateful; group activation lifecycle must not be simplified for UI polish | P1 affordance audit with generation/liveness baseline |
| Add/remove/reorder membership | `z`/`x`, Ctrl+K/Ctrl+J, manual add, rank add | Explicit actions and status feedback exist; discoverability and pending/failure visibility need audit, while remote mutation/fences remain unchanged | P1 feedback/copy audit; P2 only after mutation evidence gate |
| Diagnose data/live health | `s` diagnostics and detail errors | Rich technical information is available without default clutter; grouping and support readability are candidates, not removal or new health policy | P1 diagnostics hierarchy |
| Recover from load/connection issues | error screen/help/status then `r` | Retry instruction exists; error copy, status placement, and loading continuity should be tested at small dimensions | P0 loading/error frame baseline; P1 copy/layout candidate |

## Optimization roadmap

Priorities are sequencing classes, not implementation authorization. Every
implementation phase must name its narrow visual scope, current/future owner,
fixed-frame fixtures, action/lifecycle impact, rollback, and validation.

### P0 — usability and evidence prerequisites

| ID | Improvement target | Required deliverable before implementation | Constraints |
|---|---|---|---|
| UI-P0-01 | Visual-system source of truth | Resolve the `tui-theme.md` / `theme.rs` palette documentation conflict with executable/product evidence | One palette only; no switching/configuration/raw renderer colors; no unreviewed palette redesign |
| UI-P0-02 | Deterministic visual baseline corpus | Capture dashboard Loading/Error/Loaded, Watchlist group cursor/active/scroll, rank/ETF loading/empty/ready/focused, detail focused/unfocused/scrolled, Stock Detail loading/loaded/error, picker/manual/help, diagnostics, and bottom-status states at wide/constrained/narrow/short dimensions | Use fixture App states and test backend; normalize frame output/styles; no network/OpenD dependence or production seam |
| UI-P0-03 | Responsive threshold audit | Record current core-strip, breadth, left-stack, rank/watchlist, RS-column, group-tab, detail-height, and stock-detail short-screen behavior | Preserve existing geometry/action behavior until before/after assertions approve a narrow adjustment |
| UI-P0-04 | Help/action accuracy audit | Reconcile every displayed control/label with `input.rs`, modal precedence, and `App::apply`, including no-action and detail-scroll fallthrough wording | Documentation/presentation only; no Action mapping or routing change |
| UI-P0-05 | Error/loading/stale visibility baseline | Fixed frames for dashboard, breadth, ETF, rank, Stock Detail, picker, live/diagnostics, and empty state | Do not suppress daemon/IPC/data-integrity/live error information |

### P1 — visual improvements after P0 evidence

| ID | Candidate | Expected user value | Evidence and owner boundary |
|---|---|---|---|
| UI-P1-01 | Focus/selection/active-group contrast refinement | Faster recognition of keyboard destination versus active group/selected row | Theme/components/render presentation only; compare group cursor/active/focus combinations; no App state merge |
| UI-P1-02 | Dashboard hierarchy and responsive density refinement | Faster scanning at normal and constrained sizes | Private layout/renderer policy only after terminal-size/frame comparison and five-run performance evidence if render hot path changes |
| UI-P1-03 | Watchlist/rank/ETF table label and column readability pass | Reduce ambiguity between direction, movement, live, last, and RS fields | Phase-071 orders Watchlist after the marker as `Last`, `Change%`, `Symbol`, then responsive RS. Phase-072 tightens Last/Change% fixed widths from 10 to 9 and increases the flexible Symbol minimum from 14 to 16; responsive RS order/threshold formula, values, selection, and existing bounded ETF panel remain unchanged. Phase-073 removes the separate Top30 Move column and adds compact `▲N`/`▼N`/`NEW` presentation to the Symbol cell while retaining rank movement source data and selection. ETF remains future review. |
| UI-P1-04 | Core strip narrow-state refinement | Clearer market context or fallback at limited width | Preserve configured symbols and data; no configuration/data-source changes |
| UI-P1-05 | Modal/help scannability | Faster discovery of controls and modal state | Maintain `input.rs` precedence, modal routing, picker/manual focus restoration, and exact actions |
| UI-P1-06 | Diagnostics/status grouping and live-state readability | Faster support interpretation without default clutter | Preserve all diagnostics/health/integrity observations, status arbitration, current-time semantics, and hidden-by-default default |
| UI-P1-07 | Detail and Stock Detail hierarchy/empty/error presentation | Faster quote and state comprehension | Preserve scroll/viewport behavior, Stock Detail origin/generation acceptance, and all data/error content |
| UI-P1-08 | Breadth stale/extreme/empty readability refinement | Better market-state recognition | Preserve existing continuous gradient, calculations, stale/error policy, and semantic theme ownership |

### P2 — workflow enhancements after visual stability

| ID | Candidate | Preconditions | Explicit non-goals |
|---|---|---|---|
| UI-P2-01 | Contextual compact key hints in existing presentation surfaces | P0 help/action accuracy, full action matrix, action-routing maintenance baseline; no key behavior change | No router, command bus, or action remap |
| UI-P2-02 | Presentation-only panel-state summary | P0/P1 state-location audit proves no diagnostic/integrity loss and fixed-frame equivalence | No new live policy, polling, data source, or daemon query |
| UI-P2-03 | Detail progressive-disclosure presentation study | Complete detail-scroll and Stock Detail lifecycle fixtures plus a precise no-state-move proposal | No navigation framework, state container, or change to current scroll fallthrough |
| UI-P2-04 | Mutation/reorder feedback presentation study | Phase-068/069 mutation/reorder action evidence, request/fence/status equivalence | No remote mutation behavior, request ID, worker, timeout, or reload/live ordering change |

### Future redesign candidates — deferred

These are product research topics, not approved work: a different dashboard
information architecture, configurable layouts/themes, multi-page navigator,
generic command palette, generalized notification center, virtualization/table
framework, or new market/trading workflows. Each would alter current ownership,
Action, state, public behavior, or product scope and requires a separately
approved product and architecture program.

## Implementation protocol and guardrails

For each future UI implementation phase:

1. Scope one presentation concern and state what does **not** move.
2. Freeze affected fixed-size text/style frame fixtures before changing code.
3. Preserve `&App` renderer reads, except the documented bounded viewport
   observation; do not put business/cache/workflow state in renderers.
4. Preserve App state writing, action precedence, modal routing, request IDs,
   generations/fences, worker lifecycle, reconnect/refresh ordering, IPC v1,
   daemon authority, and ETF scope.
5. Use `theme.rs` semantic roles and component helpers; do not embed renderer
   colors or introduce palette selection.
6. Run focused renderer/theme/layout/detail/transition/action tests, state and
   architecture governance, full regression, clippy, and `git diff --check`.
7. If a render hot path/layout or frame cadence changes, satisfy the registered
   five-run performance evidence; otherwise do not claim performance gains.
8. Provide a local renderer/theme/layout rollback with no IPC/daemon/wire/
   persistence/configuration/binary rollback.

## Acceptance plan

The existing interactive checklist remains useful only with a real current
daemon. Extend it only after deterministic P0 fixtures exist. A future manual
review should cover at least a 160×45 wide terminal, constrained three-column
width, 100-column narrow dashboard, and a short terminal; standard-color and
reduced-color/monochrome terminal behavior; loading/error/stale/empty/pending/
live states; keyboard focus, modal, group tabs, detail scroll, Stock Detail,
status, and diagnostics transitions.

This roadmap is documentation/governance only. Rollback removes this document,
its report, roadmap/registry/governance references, and no runtime artifact.
