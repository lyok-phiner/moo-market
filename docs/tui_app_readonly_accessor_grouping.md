# TUI App Read-Only Accessor Grouping Design

## Scope and decision

Phase-064 evaluates the read-only App accessor grouping candidate identified by
Phase-063. This is an evidence and design phase only. It moves no method,
field, module, visibility, state, lifecycle, scheduling, worker policy, IPC,
daemon behavior, render behavior, or UI output.

**Decision: a future private, mechanical `app_accessors.rs` implementation
split is conditionally safe for a narrow set of existing pure presentation
getters, provided every existing `App` method path and signature is retained.
Phase-065 implements this approved declaration-location-only extraction.** App
remains the sole main-thread presentation/UI writer. The private sibling
contains inherent `impl App` read methods only; it is not an `App` view object,
a state container, an event consumer, or a new owner.

The following remain outside any read-only grouping:

- all setters and all `&mut self` methods;
- `Cell`-backed layout-observation writes, even though their receiver is
  `&self`;
- client calls, worker/channel drains, generation/fence checks, scheduling,
  status arbitration, and lifecycle policy;
- direct public fields and feature-local accessors already located with their
  coherent feature; and
- generic snapshot, state-container, `Deref`, `AsRef`, `Cell`, or `RefCell`
  exposure designs.

The retained ownership direction is unchanged:

```text
Daemon authority -> immutable IPC DTO/outcome -> App main-thread presentation/UI state -> renderer (&App)
```

## Consumer inventory and current boundaries

The inventory covers production `src`, TUI binary, TUI-local tests,
integration/governance tests, helper probes, and documentation/public-path
constraints. A repository search cannot prove that a public `App` method has
no external consumer; the Phase-052 public API policy therefore treats all
existing public method paths as compatibility surfaces.

| Consumer | Fields/read values | Current path | Candidate access boundary |
|---|---|---|---|
| Top-level dashboard renderer | page, `ScreenState`, modal visibility, focus, watchlist selection/rows, group identity/items/cursor, RS windows, market breadth, activation status, theme | `render.rs` uses existing `App` methods; it directly reads public `app.page` | Keep renderer on `&App` and existing methods. A stable-method implementation split is possible only for pure generic presentation getters. Do not wrap page in a new view or move page ownership. |
| Panel renderers | core symbols/quotes, rank workflow/selection/movement/live status, ETF public state, selected detail/scroll, stock detail, status/help styling | `render_core_symbols.rs`, `render_rank.rs`, `render_etf_market.rs`, `render_selected_detail.rs`, `render_stock_detail.rs`, `render_helpers.rs` | Keep feature-specific accessors with their feature App impl modules. Generic theme/visibility/group/model getters may retain their exact methods from a private accessor implementation sibling. `render_etf_market.rs` directly reads public `app.etf_market`; preserve direct field path. |
| Renderer layout observation | detail body visible rows; visible-group viewport width | `render_selected_detail.rs -> set_detail_visible_body_rows`; `render.rs -> set_visible_group_viewport_width` | **Not read-only.** These are bounded `Cell` writes used for App-owned scroll reconciliation. Retain separately and never place in a read-only group. |
| Input/event loop | picker/help/manual-modal predicates; status/poll/current UI state | `App::run`, `input::map_key_event`, `app_actions.rs` | Keep in App/event/action owners. Even getters used by the loop must not pull loop scheduling or routing into an accessor module. |
| Feature App impls | model/rows/selection, rank, membership, group activation, stock detail, live/RS, breadth, industry, status | `app_rows.rs`, `app_rank.rs`, `app_membership.rs`, `app_group_picker.rs`, `app_stock_detail.rs`, `app_live.rs`, `app_market_breadth.rs`, `app_us_industry.rs`, `app_status.rs` | Keep each cohesive feature accessor next to its associated transitions and derived presentation policy. Do not consolidate by receiver type alone. |
| Infrastructure-facing feature calls | socket path, preferences projection, diagnostics snapshot/health | `app_actions.rs`, group/membership/reorder feature modules, `moo-tui.rs`, `live_probe.rs`, renderer helpers | Keep outside the generic presentation group. `socket_path` delegates to client infrastructure; preferences clone persistence input; diagnostics snapshots are time-sensitive live observations. |
| TUI-local unit/transition tests | current group/label, selection/focus/cursors, state/model/error, detail scroll, ETF selection, core quote, live diagnostics/health | `app_*_tests.rs`, renderer tests, transition fixtures | Preserve exact public methods and public test-visible fields. Tests may set fields under the private module family; this does not justify exposing mutable production access. |
| Integration/governance tests | detail visibility/scroll, focus, render theme method spelling, App source loop/accessor structure | `tests/detail_panel_rendering.rs`, `tests/detail_panel_scrolling.rs`, `tests/tui_theme_governance_tests.rs`, architecture/state ownership governance | Preserve method names and direct public field paths. Update only dedicated governance evidence in a separately authorized implementation phase. |
| Helper utilities | live diagnostic snapshots and controlled live drain | `live_probe.rs` | Keep probe-specific diagnostics/lifecycle helpers out of the grouping; `drain_live_updates_for_probe(&mut self)` is explicitly non-read-only. |

### Existing accessor families

| Family | Existing methods / fields | Consumer character | Disposition |
|---|---|---|---|
| Generic immutable presentation getters | `theme`, `price_flash_direction`, `main_panel_focus`, `core_symbols`, `core_quote`, `data_integrity_snapshot`, visibility flags, `detail_scroll`, `selected`, `state`, `current_model`, `last_error`, current-group and visible-group getters/items | Mostly renderer reads; selected tests and feature reads | **Conditionally safe extraction.** Keep exact inherent `App` method signatures and visibility; implementation-only move to private `app_accessors.rs` is the sole candidate. |
| Feature-derived read APIs | picker, manual-add, rows/detail, rank, live/RS, breadth, membership, status, stock detail, industry methods | Renderer and feature-specific consumers; many encode derived feature meaning | **Keep at existing feature owner.** Grouping them would reverse prior owner-local extractions and obscure the policy behind a generic bucket. |
| Public direct state | `page`, `etf_market`, benchmark/RS public fields, `selected_industry_code`, `stock_detail`, diagnostics sink | Renderer and tests, plus public-path compatibility uncertainty | **Keep direct access.** A new accessor would not remove existing public field compatibility and could create two competing paths. Visibility changes are out of scope. |
| Infrastructure or derived-time reads | `socket_path`, `current_ui_preferences`, `live_event_diagnostics_snapshot`, `live_session_health` | Binary, feature operations, probes, diagnostics renderer/tests | **Needs more evidence / retain.** These either delegate to an infrastructure object, construct persistence data, or depend on current time/diagnostic semantics. |
| Interior-mutable layout observation | `detail_visible_body_rows`, `set_detail_visible_body_rows`, `set_industry_constituent_visible_rows`, `set_visible_group_viewport_width` | Detail/group render composition and App reconciliation | **Keep separate; setters rejected.** An `&self` receiver does not make a `Cell::set` read-only. |
| Mutating command/lifecycle methods | core symbol setters/refresh, startup/retry, load/rebuild/revalidate, run, status/live drain, all feature transitions | App composition root and feature owners | **Keep at current owner.** Not accessor candidates. |

## Accessor boundary design

A future implementation may add a private sibling registration in `app.rs`:

```rust
#[path = "app_accessors.rs"]
mod app_accessors;
```

That file may contain only inherent `impl App` methods that satisfy every rule
below. The public call remains, for example, `app.show_help()` or
`app.current_model()`; no caller imports `app_accessors`, receives a separate
view object, or obtains references to App internals beyond the existing return
types.

### Approved Phase-065 extraction

`app.rs` privately registers `app_accessors.rs`. Phase-065 moved only these
existing inherent methods, retaining their exact paths, visibility, signatures,
and borrowing/copy behavior: `theme`, `price_flash_direction`,
`main_panel_focus`, `core_symbols`, `core_quote`, `data_integrity_snapshot`,
`show_status`, `show_detail`, `show_help`, `detail_scroll`, `selected`,
`active_watchlist_focus`, `state`, `current_model`, `last_error`,
`current_group`, `current_group_label`, `visible_watchlist_focus`,
`visible_group_index`, `visible_group_scroll_offset`, and
`visible_group_items`.

The group is intentionally limited to methods that:

1. take `&self`;
2. read only App presentation/UI data or return the existing global immutable
   theme reference;
3. do not call client/IPC, workers, channels, clock-sensitive diagnostics,
   scheduling, status arbitration, or lifecycle code;
4. do not call `Cell::set`, mutate through interior mutability, or return a
   mutable reference; and
5. retain their exact name, argument types, return type, visibility, and
   borrowing/copy behavior.

This permits only a mechanically reviewed subset of the generic immutable
presentation getters listed above. `current_model` and `last_error` remain
eligible only if their `ScreenState` matching behavior and returned borrows are
unchanged byte-for-byte in meaning. `price_flash_direction` remains eligible
only if it is established that `direction_for` is observational at the supplied
`Instant`; otherwise it stays with live presentation state.

### Explicitly forbidden designs

| Unsafe pattern | Rejection reason |
|---|---|
| `AppView`, generic state container, or renderer snapshot aggregate | Duplicates/obscures the App presentation root, creates a new compatibility surface, and risks stale copies. |
| Setter accessor, `&mut App` accessor group, or command method | Moves or disguises mutation authority; violates the phase boundary. |
| `Cell`, `RefCell`, mutex, or mutable iterator/reference exposure | Lets renderer/helper consumers mutate App state outside the existing App transition owners. |
| `Deref`/`AsRef` to an internal state aggregate | Broadens field exposure and bypasses future field/lifetime controls. |
| Client/socket/IPC call placed in accessor module | Blurs infrastructure transport ownership with presentation reads. |
| Worker drain, generation check, retry/deadline, poll, or status decision | Couples observation naming to lifecycle/acceptance authority and risks event-loop extraction by indirection. |
| Consolidating feature-local derived getters | Undoes existing feature ownership and hides rank/live/membership/industry semantics behind a generic module. |

## Migration decisions and evidence gates

| Candidate | Decision | Evidence required before an implementation phase |
|---|---|---|
| Private implementation-only `app_accessors.rs` for the approved generic immutable getter subset | **Extracted privately in Phase-065** | The complete method list is frozen above. Preserve all App paths/signatures and the private-only module boundary; retain renderer, transition, live, startup, state-ownership, API, and architecture governance coverage. |
| `theme` and basic copied UI booleans/focus/group/selection getters | **Lowest-risk members of the candidate** | Preserve the existing global-theme reference and exact return values; retain theme governance source expectations or deliberately update them with equivalent evidence. |
| `ScreenState`/model/error and slice/reference getters | **Safe only with borrow/path evidence** | Prove no lifetime/type/visibility or direct-reference behavior changes; retain `tui::app::ScreenState` and all existing `App` method paths. |
| `price_flash_direction` | **Needs more evidence** | Inspect and test `PriceFlashState::direction_for` for expiration/pruning or other observation-side writes. If it mutates, it is not a read-only accessor. |
| socket/preferences/live diagnostics reads | **Needs more evidence; retain** | Separate client, persistence, and clock/diagnostic ownership audit; no automatic move because receiver is `&self`. |
| `Cell` layout getters/setters | **Keep direct/current owner** | No extraction under a read-only label. Renderer viewport observation remains the documented narrow exception, not renderer state ownership. |
| Public `page`, `etf_market`, and other public fields | **Keep direct field access** | Requires the Phase-052 external-consumer/public-path compatibility process before introducing/replacing public boundaries. |
| Feature-local getters in `app_live`, `app_rank`, `app_rows`, etc. | **Keep current feature owner** | A dedicated feature ownership case must show cohesion improvement without moving derived policy, lifecycle, or renderer compatibility. |
| `app_event_loop.rs`, generic event bus, App state/view object | **Rejected/deferred** | Phase-063 event-loop gates remain mandatory; accessor grouping cannot be used as a precursor to moving collection, commit, or scheduling authority. |

## Phase-066 consumer validation

Phase-066 re-audited renderer, feature, test, helper/probe, binary, example,
and public-path consumers after the private extraction. All consumers retain
existing inherent `app.method()` calls; no consumer imports `app_accessors` and
no alternate view/access path exists. The module remains limited to the frozen
Phase-065 getter set. It admits no additional cleanup: feature-derived,
infrastructure/time-sensitive, `Cell` layout, public-field, lifecycle, and
unused-looking public API candidates remain at their current owners. See
`tui_app_accessor_consumer_validation.md`.

## Compatibility, validation, and rollback

An implementation phase must be declaration-location-only. It must preserve:

- App as the only main-thread writer for presentation/UI state;
- direct public field availability and all public `App` method paths;
- renderer `&App` inputs and the existing bounded layout observation exception;
- first-frame/startup, event-loop, worker acceptance, generation/fence,
  reconnect, refresh, persistence, IPC, and daemon behavior; and
- return ownership/borrowing, error/status strings, render selection, and UI
  output.

Minimum validation: `cargo fmt --check`, `cargo build -q`, `cargo test -q`, and
`cargo clippy --all-targets --all-features -- -D warnings`, plus focused theme,
renderer, startup, live lifecycle, transition fixture, public API, architecture,
and state-ownership governance tests. Because grouping has no intended hot-path
or scheduling change, no performance claim is made; if a future change alters
per-frame calls or timing it must satisfy the Phase-063 performance gate.

Rollback of the Phase-065 mechanical extraction is local: restore the unchanged
inherent method implementations to `app.rs`, remove `app_accessors.rs`, and
remove the private module registration. No caller path, runtime, IPC, daemon,
persistence, configuration, wire, or binary rollback is necessary.
