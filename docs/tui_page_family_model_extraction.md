# TUI Page-Family Model Extraction — Phase-054

## Scope and preserved boundary

Phase-054 performs one narrow, owner-local TUI presentation-model extraction.
It moves no App fields, worker policy, renderer behavior, IPC DTO, daemon/domain
model, request ID, generation, stale-result rule, serialization, or public
`tui::model` path.

The retained ownership direction is:

```text
Daemon IPC view -> TUI model builder / App presentation state -> Renderer (&App)
```

App remains the main-thread writer. Renderers read the resulting values and
perform no IPC or business writes.

## Consumer evidence and disposition

| Family | Previous owner | App/model-builder consumers | Renderer consumers | Tests / public-path evidence | IPC/domain/serialization evidence | Disposition |
|---|---|---|---|---|---|---|
| Dashboard watchlist values: `LiveRowState`, `WatchlistTableRow`, `DataState`, `CandleDetailRow`, `SelectedSymbolDetail`, `StatusSummary`, `LoadedViewModel` | `model_types.rs` | `app.rs`, `app_live.rs`, `app_reload.rs`, `app_membership_rows.rs`, `app_rows.rs`, `app_rank.rs`, `model_build.rs` | `render.rs`, `render_helpers.rs`, `render_selected_detail.rs` | model row/detail/state tests; market-time integration test; existing `tui::model` imports | No declarations or references in `src/ipc`, `src/daemon`, or `src/api`; no serde derives | Moved together to private `model_watchlist.rs`; stable `tui::model` re-exports retained. |
| Group picker: `GroupPickerItem`, `GroupPickerState`, `build_group_picker` | `model_types.rs` | `app.rs`, `app_group_picker.rs`, `app_reload.rs` | `render.rs` reads items through App accessor | group-picker and model tests; existing `tui::model` imports | No declarations or references in `src/ipc`, `src/daemon`, or `src/api`; no serde derives | Moved together to private `model_picker.rs`; stable `tui::model` re-exports retained. |
| Selection/focus/page/scroll: `WatchlistSelection`, `WatchlistContext`, `DetailScroll`, focus/page enums and scroll bound helper | `model_types.rs` | broadly shared across App actions, rows, detail, initialization and tests | read by top-level and detail rendering | broadly shared stable model facade | Presentation-only, but not one page family | Retained in `model_types.rs`; no artificial split. |
| Stock-detail request page state | `model_stock_detail.rs` | `app_stock_detail.rs` | stock-detail renderer via App | existing page-specific module and tests | `GetSnapshotResult` remains a consumed daemon/IPC result inside the existing state; no new move | Unchanged; already has a cohesive page-family owner. |

## Extraction boundary

`model_watchlist.rs` owns dashboard display data and its `LoadedViewModel`
aggregate. `model_picker.rs` owns group-picker data and the pure projection of
`WatchlistGroupsView` into the TUI's picker values. Both are private siblings
registered only from `model.rs`.

`model.rs` remains the compatibility facade. It re-exports the exact prior
names, so App, renderers, tests, and any repository consumer keep their
existing `tui::model::*` imports. The extraction changes declaration location,
not type identity, visibility at the facade, or runtime construction.

## Verification and rollback

Focused validation covers model construction, picker behavior, renderer/TUI
boundaries, state ownership, and public API inventory. Full build/test/clippy
remain mandatory.

Rollback is local:

1. move the declarations and picker projection back into `model_types.rs`;
2. remove `model_watchlist.rs` and `model_picker.rs` registrations from
   `model.rs`; and
3. retain the unchanged `tui::model` re-export list.

No IPC, daemon, domain, persistence, configuration, matching-binary, or wire
rollback is required.
