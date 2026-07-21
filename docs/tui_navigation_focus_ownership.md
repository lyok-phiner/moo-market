# TUI Navigation and Focus Ownership Audit

## Scope and decision

Phase-058 is an audit/design record. It changes no key mapping, Action variant,
App field, page/focus/selection/scroll transition, modal behavior, IPC,
daemon/OpenD behavior, generation, worker lifecycle, renderer, or UI output.

Navigation is a TUI UI-state concern, not upstream business authority. The
preserved execution order is:

```text
KeyEvent -> input::map_key_event -> Action -> App::apply
  1. Stock-detail Quit/Back origin restoration
  2. Focused dashboard-detail scroll interception
  3. Modal classification/commit (Phase-057)
  4. Dashboard page/focus/navigation routing
```

App remains the sole main-thread writer. Helpers and feature modules may
calculate/select/reconcile their own presentation values, but they do not own a
second navigation state authority or accept worker outcomes.

## Navigation ownership inventory

| Flow | Current owner | State dependencies | Risk |
|---|---|---|---|
| Physical key and modal-mode precedence | `input.rs::map_key_event` | `picker_open`, `show_help`, `manual_add_open` passed by App loop | Medium: changing precedence changes which action reaches navigation. Remain in input. |
| Stock Detail entry from dashboard | central `App::apply::Enter` routes to `app_stock_detail.rs` | `page`, `main_panel_focus`, selected watchlist/rank/ETF identity, current group, scroll offset, detail generation/connection generation | High: entry records restoration origin and starts a fenced worker. Keep page gate central and lifecycle in stock-detail owner. |
| Stock Detail exit | central `App::apply` intercepts `Quit`/`Back`; `restore_stock_detail_origin` in `app_stock_detail.rs` | page, `StockDetailOrigin`, watchlist/rank/ETF identities and indices, group, scroll, current data | High: restores by canonical `Security` when possible and clamps fallback selection. Keep central precedence and feature-local restoration together. |
| Dashboard focused detail panel | `app_actions.rs` dispatch plus `app_detail_scroll.rs` | `show_detail`, `main_panel_focus`, `DetailScroll`, rendered viewport rows, current detail | Medium/high: scroll actions must be intercepted before dashboard selection movement. Keep existing early route. |
| Watchlist rows selection | `App` action routing with `WatchlistContext` methods in `model_types.rs` | active focus, row count, selection index, detail scroll reset | Medium: pure selection primitive is reusable, but action meaning depends on picker/tabs/panel. App commits. |
| Visible group tabs | `app_actions.rs`, `app_visible_groups.rs`, `app_group_picker.rs` | `main_panel_focus`, `VisibleWatchlistFocus`, group cursor/scroll/viewport, picker state | Medium/high: horizontal tab navigation is deliberately independent from vertical symbol navigation; Enter can start generation-fenced activation. |
| Group-picker modal | Phase-057 modal helper delegates to `app_group_picker.rs` | picker open/selected item, current group; reload/activation follow-on state | Medium/high: simple modal open/close is local, but applying a group changes reload lifecycle. |
| Manual-input modal restoration | Phase-057 helper delegates to `app_manual_add.rs` | input buffer, stored restore focus, current focus, membership/mutation handoff | Medium/high: close restores captured focus; submit may enter mutation workflow. |
| Rank selection | action helpers in `app_actions.rs`; reconciliation in `app_rank.rs` | rank result, index and canonical selected `Security`, refresh success/error state | High: accepted refresh preserves selection by identity across reorder/removal. |
| ETF benchmark selection | action helpers plus `EtfMarketState::move_selection` | current unified sorted rows, selected index, live membership/quote presentation state | Medium/high: selection is display-local but must clamp against the current sorted projection. |
| Panel cycle and direct focus | `toggle_panel_focus` and `App::apply` | `main_panel_focus`, ETF row availability, detail visibility, visible group focus | Medium: transition graph is state-dependent; retain central. |
| Reload/membership/live reconciliation | App membership/reload/live methods | group, row set, selection clamping, detail scroll/price flash, generations | High: asynchronous results and model replacement must retain App acceptance authority. |

## Focus and UI-state ownership

| State | Owner/writer | Why it belongs there | Reconciliation / restoration rule |
|---|---|---|---|
| `TuiPage` and `StockDetailPageState` | App main thread; stock-detail feature methods | Page entry/exit couples user navigation with worker generation and origin | `StockDetailOrigin` restores Watchlist, PeriodRank, or ETF focus by canonical security, then index fallback. |
| `MainPanelFocus` | App main thread | Cross-panel routing and renderer focus styling use one current focus | `Tab` cycle depends on ETF availability/detail visibility; direct keys select watchlist/rank; stock-detail exit restores source panel. |
| `VisibleWatchlistFocus` | App main thread | Separates group-tab cursor from symbol selection | `w` toggles only while Watchlist main panel is active; groups use left/right, symbols retain vertical navigation. |
| `WatchlistContext` / `WatchlistSelection` | App main thread through pure model methods | Current rows and active focus are App presentation/UI state | Movement clamps to row length; successful model/membership replacement clamps/resets as applicable; movement resets detail scroll. |
| Group picker state/cursor | App main thread through `app_group_picker.rs` | Picker lifetime/modal selection is UI state | Open selects current group when present; close keeps model/presentation; apply delegates reload; activation has separate generation fencing. |
| Visible group cursor and scroll offset | App main thread | Layout observation and user cursor are UI state | Reconciled on group refresh; renderer provides bounded viewport observation only, not ownership. |
| `DetailScroll` and viewport rows | App main thread; detail feature methods | Scroll depends on current model and rendered viewport | Detail opening resets; focused detail intercepts scroll actions; offset clamps on model/viewport changes and watchlist-origin restoration. |
| Rank selected security/index | App main thread; rank feature reconciles accepted result | Index alone is unstable under ranking reorder | Preserve full `Security` when found; otherwise clamp logical index; clear only for empty result. |
| ETF selected index | App main thread via `EtfMarketState` | Presentation-local selection of dynamic sorted display rows | Clamp against current unified row length; empty rows clear selection. |
| Manual-add restore focus | App main thread / manual feature | Modal close must restore the focus captured at open | Cancel and successful/duplicate submit close through the existing restoration method. |

None of these are daemon business state. The daemon remains authoritative for
watchlist membership, quotes, subscriptions, and remote mutations; the TUI
holds presentation/UI copies and issues typed commands only through existing
paths.

## Compatibility matrix

| Context before key/action | Input mapping / App precedence | Resulting navigation behavior | Evidence owner |
|---|---|---|---|
| Manual input open | `input.rs` suppresses normal/picker shortcuts | Esc/Enter/edit/clear are manual actions only; close restores captured focus | input and manual-add focus tests |
| Help open | `input.rs` allows Esc/h/? toggle and q quit | Help toggle leaves model/group intact; q reaches central quit path | input and status/help tests |
| Picker open | `input.rs` maps Enter/Esc/Up/Down/help only | Up/down move picker cursor; apply/cancel use picker methods; normal navigation is not mapped | input and group-picker tests |
| Stock Detail page | `App::apply` runs before modal/dashboard routing | Quit/Back restore recorded source; other actions do not drive dashboard navigation | stock-detail lifecycle/origin methods and tests |
| Dashboard detail panel focused | `App::apply` invokes detail scroll before modal/non-modal match | Up/down/page/home/end scroll only; dashboard selection is unchanged | detail-scroll regression tests |
| Dashboard Watchlist + groups focus | central directional routing | Left/right move only group tab cursor; vertical keys do not move either tab or symbol cursor | group-picker visible-selector tests |
| Dashboard Watchlist + symbols focus | central directional routing | Vertical/page/home/end move active symbol selection and reset detail scroll; group cursor unchanged | selection/model and visible-selector tests |
| PeriodRank focus | central navigation delegates rank helpers | Vertical/page/home/end select rank rows; accepted refresh reconciles canonical security | rank selection/reconciliation tests |
| ETF benchmark focus | central navigation delegates ETF state | Vertical/page/home/end select/clamp ETF row in current unified sort | ETF state and App action behavior |
| `Enter` on Watchlist groups | central `Enter` condition | Starts/reuses group activation; generation/pending result handling stays feature-local | group activation coalescing/fencing tests |
| `Enter` on Watchlist/Rank/ETF rows | central `Enter` condition | Starts Stock Detail with origin appropriate to source panel | stock-detail entry/origin methods |
| `Tab` or direct focus action | central focus transition | Cycle uses current ETF availability/detail visibility; `w` can toggle group/symbol focus only when already Watchlist | App action and detail-scroll tests |

## Safe-boundary assessment

### Keep centralized

A generic navigation helper or transition engine is **not** currently safe.
The same action has context-dependent meaning determined by page, modal,
focused detail, panel, group-tab subfocus, current data availability, and
feature-specific selection invariants. Centralizing it prematurely would either
make a hidden second state machine or require moving App fields/fences into a
new abstraction.

Keep these in the central `App::apply` precedence path:

- Stock Detail Quit/Back interception;
- focused detail-scroll interception;
- `Enter` source choice;
- cross-panel up/down/page/home/end dispatch;
- `Tab`, `w`, and `m` focus transitions; and
- direct interaction with modal routing order.

### Existing feature-local boundaries

`app_detail_scroll.rs`, `app_group_picker.rs`, `app_visible_groups.rs`,
`app_manual_add.rs`, `app_rank.rs`, `app_stock_detail.rs`, pure
`WatchlistContext` selection methods, and `EtfMarketState::move_selection`
already provide appropriately narrow local boundaries. They should retain their
state-specific invariant logic.

### Future candidates and deferrals

| Candidate | Classification | Preconditions |
|---|---|---|
| Explicit navigation transition table as documentation/test fixture | Safe future audit/evidence step | Freeze every matrix row above, including terminal modal precedence and page origin restoration. |
| Pure, input-free destination calculation for one isolated focus cycle | Requires dedicated migration | Prove it can use an immutable snapshot, has no hidden App write, and preserves ETF/detail availability branches exactly. |
| Cross-panel navigation router | High risk / defer | Full page/panel/subfocus/data-availability matrix, detail-scroll interception evidence, rank/ETF selection reconciliation, and rollback fixture suite. |
| Stock-detail page transition extraction | High risk / defer | Preserve worker start, request/connection generations, canonical identity restoration, scroll/group restoration, and stale event acceptance. |
| Move group activation into navigation helper | High risk / defer | Generation coalescing, pending records, worker lifecycle, stale result, group reload/live ordering evidence. |
| Move focus/selection to renderer/input/IPC DTO | Must remain unchanged | Violates App writer ownership and renderer/input/contract boundaries. |

## Verification and rollback

Future navigation work must preserve every compatibility-matrix row, key mapping,
Action return/quit behavior, focus/page values, selection/scroll restoration,
worker/generation/fence semantics, group activation coalescing, and stale-result
handling. It requires focused input, group-picker, detail-scroll, stock-detail,
rank, ETF, lifecycle, TUI architecture/state governance, and full regression
evidence.

### Phase-059 high-risk deferral review

Phase-059 reviewed Stock Detail entry/exit, group activation, membership/live
replacement, reorder reconciliation, cross-panel navigation, and selection
restoration. No implementation extraction is authorized: each boundary remains
coupled to App-owned page/focus commits plus generation, pending, canonical
identity, worker, live-session, or stale-result rules. The detailed transition
dependency mapping and evidence-first candidates are in
`docs/tui_high_risk_navigation_deferral.md`. Phase-060 turns those gates into
pre-change Stock Detail, group-activation, and cross-panel fixture/matrix
specifications in `docs/tui_transition_fixture_matrix.md`. Phase-061 makes the
owner-local Stock Detail and stale group-activation baseline scenarios
executable using only private `#[cfg(test)]` channel helpers; no production
fixture seam or transition code moved. Phase-062 reassesses that executable
evidence and retains all high-risk navigation owners in place because no
independent extraction boundary is proven.

This audit is documentation/governance only. Its rollback is local: remove this
document, its report, related ownership note, and audit guard. No IPC, daemon,
wire, persistence, configuration, or binary rollback is required.
