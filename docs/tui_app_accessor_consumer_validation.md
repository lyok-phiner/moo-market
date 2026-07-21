# TUI App Accessor Consumer Validation and Cleanup

## Scope and conclusion

Phase-066 validates the Phase-065 private implementation split in
`src/tui/app_accessors.rs`. It changes no App method, field, visibility,
consumer call path, renderer input, state owner, lifecycle, IPC, daemon
behavior, or UI behavior.

**Conclusion: the accessor boundary remains clean. No further accessor extraction or compatibility cleanup is authorized.** The completed extraction
is declaration-location-only: the private sibling supplies existing inherent
`App` methods, while callers continue to use `app.method()`. App remains the
sole main-thread presentation/UI writer and renderers retain `&App` inputs.

## Consumer path validation

Repository evidence covers production TUI modules, `moo-tui`, helper/probe
modules, TUI-local tests, integration tests, governance tests, examples, and
documentation/public-path constraints. No consumer imports `app_accessors`, no
alternate accessor call path exists, and no caller migration occurred.

| Getter family | Current consumers | Path/ownership conclusion |
|---|---|---|
| Theme and display styling (`theme`) | top-level renderer, all panel renderers, theme governance | Generic immutable presentation read; exact `app.theme()` path remains. No theme owner moved. |
| Watchlist display (`main_panel_focus`, `selected`, group/focus/index/items, `current_group`, `current_group_label`) | dashboard/group renderer, group feature, selection/reorder/row/detail modules, transition and group tests | Generic presentation reads remain in the private sibling. Feature modules retain transitions, reconciliation, and mutation authority. |
| Screen presentation (`state`, `current_model`, `last_error`, visibility flags, `detail_scroll`) | top-level/detail/status renderers, live/rank/reload/row/detail features, tests | Returned borrows/copies and `ScreenState` matching remain unchanged. Consumers retain `app.method()`; no snapshot/view was introduced. |
| Core/quote display (`core_symbols`, `core_quote`, `price_flash_direction`) | core/dashboard renderers and live unit tests | Observational presentation reads only. `PriceFlashState::direction_for` queries state and supplied time without expiry/pruning. |
| Integrity display (`data_integrity_snapshot`) | diagnostics renderer helper | Returns the existing presentation snapshot; diagnostics lifecycle and current-time health APIs remain outside the sibling. |
| No in-repository call (`active_watchlist_focus`) | none found outside its declaration | Retained as an existing public inherent compatibility path; empty repository use is not evidence to remove/narrow it. |

## Responsibility review

`app_accessors.rs` contains only the frozen Phase-065 generic observational
getter set. Every method has `&self`; none has an `&mut self` receiver, mutable
return, interior-mutation write, client/socket/IPC access, worker/channel
drain, generation/fence check, scheduling decision, status arbitration call,
or lifecycle action.

The module remains private through the single declaration in `app.rs`:

```rust
#[path = "app_accessors.rs"]
mod app_accessors;
```

It is not a public module, `AppView`, renderer snapshot, generic state
container, `Deref`/`AsRef` facade, or new data owner. Inherent implementation
placement does not produce a second access path: Rust callers still resolve the
same `App` methods and return types.

## Duplicate-path review

| Value family | Existing paths | Decision |
|---|---|---|
| Generic private fields represented by Phase-065 getters | Existing `App` methods only | Retain. Private implementation movement created no competing caller-facing path. |
| Public `page`, `etf_market`, benchmark/RS fields, `selected_industry_code`, `stock_detail`, diagnostics sink | Existing direct public-field paths; some also have feature-derived methods | Keep direct public fields and feature APIs. Removing/narrowing or adding replacement getters is a Phase-052 public-surface compatibility task, not cleanup. |
| Rank/live/RS/rows/detail/picker/manual/membership/status/breadth/industry feature state | Existing feature-local App methods | Keep at feature owners. Moving them merely because they use `&self` would leak feature semantics into the generic accessor sibling. |
| Layout viewport values | Existing App layout getter/setter methods and documented renderer observation calls | Keep current owner. The `Cell` setters are writes despite `&self`; no read-only cleanup applies. |
| Socket/preferences/diagnostics/live health | Existing App infrastructure/persistence/time-sensitive methods | Keep current owner pending distinct evidence. No generic accessor move. |

No duplicate compatibility path warrants removal: adding a getter for a public
field would preserve rather than remove the field and create a second path;
removing a method with no repository caller would be unsupported public API
narrowing.

## Roadmap decision

| Future App work | Classification | Decision |
|---|---|---|
| Maintain the frozen `app_accessors.rs` generic getter set | Safe maintenance only | New method admission requires the Phase-064 purity test and exact inherent-path preservation; do not expand opportunistically. |
| Remove unused-looking `active_watchlist_focus` or reduce visibility | Requires public API evidence | Repository non-use is insufficient under Phase-052 policy. |
| Move socket/preferences/diagnostic/time-sensitive reads | Requires dedicated evidence | Requires client/persistence/observability ownership analysis. |
| Move layout `Cell` observation | Keep centralized/current owner | It is App UI state observation/write, not a read-only accessor. |
| Move feature-local derived getters | Keep feature-local | Existing feature modules own derived presentation semantics and associated transitions/lifecycle rules. |
| Event-loop, worker acceptance, lifecycle, navigation, or state grouping | Keep centralized/deferred | Phase-063 and Phase-058–062 gates remain unchanged; accessor grouping is not a path to an event framework or second state owner. |

## Verification and rollback

Governance validates the private registration, representative preserved inherent
methods, retained unsafe-method owners, and forbidden tokens in the accessor
module. Full formatting, build, test, clippy, and diff validation remain
required.

Rollback remains local: move the unchanged getter bodies back to `app.rs`,
remove the private module declaration and `app_accessors.rs`, and retain all
callers unchanged. No runtime, IPC, daemon, persistence, configuration, wire,
or binary rollback is required.
