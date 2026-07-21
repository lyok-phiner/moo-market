# TUI Post-Fixture Navigation Reassessment — Phase-062

## Scope and decision

Phase-062 reassesses the deferred high-risk TUI navigation candidates after
Phase-061 added executable baseline fixtures. It changes no runtime code, page,
focus, selection, worker, IPC, daemon/OpenD behavior, generation/fence,
renderer, or UI output.

**Decision: no deferred navigation extraction is authorized.** Phase-061
materially improves regression evidence, but it does not establish an
independent owner for any candidate: no independent high-risk navigation extraction owner is proven. The evidence confirms that current
boundaries combine App-owned commit authority with feature-specific lifecycle
and reconciliation policy; moving code now would be representation churn, not
a proven responsibility improvement.

## Evidence coverage assessment

| Protected area | Phase-061 executable evidence | What it establishes | Remaining gap |
|---|---|---|---|
| Watchlist Stock Detail restoration | Watchlist reorder identity restoration, group restoration, clamped scroll, vanished-security index fallback | Full `Security` is preferred before saved-index fallback; App commits page/focus/selection/scroll restoration | Repeated open/close and actual worker scheduling/cancellation script remain unexercised. |
| Rank / ETF Stock Detail origins | Rank canonical identity restoration through reorder; ETF origin return | Source panel restoration has feature-specific model semantics | Rank removal/empty fallback and ETF removal/sort-change fallback remain separate required cases. |
| Stock Detail stale acceptance | Exit-before-event, obsolete generation, connection-generation mismatch | Existing App predicate rejects obsolete page/generation/connection outcomes | Successful-result path and same-generation wrong-security path need explicit fixtures before lifecycle movement. |
| Group activation identity/generation | Duplicate coalescing, supersession, reused in-flight generation, injected stale error | App owns current-generation/current-group acceptance and pending/inflight coordination | Current success, current remote error, timeout, dispatch failure, stale success, exact v1 request payload, and live replacement order are not executable yet. |
| Cross-panel navigation | Group-tab versus symbol cursor, detail focus, direct rank focus | Central routing remains context-sensitive | The fixture records an important current detail-scroll behavior: its handler mutates scroll but returns false, so dashboard selection routing continues. The Phase-060 matrix must not claim selection is unchanged. Full page/modal/panel/subfocus matrix remains incomplete. |
| Selection reconciliation | Existing Watchlist/Rank/ETF feature tests plus Phase-061 origin fixtures | Each feature has different identity/index/model lifecycle contract | No common immutable input/output contract exists. |
| Live replacement | Existing live lifecycle tests and documentation | App owns wrapper generation/replacement | Group-activation success ordering is not directly scripted; Phase-051 remains the controlling deferral. |

The Phase-061 test-only channel injection is valid evidence infrastructure. It
is not a production fixture seam and does not make the tested App transition
code independently movable.

## Candidate decisions

| Candidate | Decision | Ownership proof / reason |
|---|---|---|
| Stock Detail transition helper | **Keep feature-local and central page gate** | Entry captures origin and starts a request-generation/connection-generation-fenced worker; exit changes future acceptance and restores source-specific state. No separable pure boundary is proven. |
| Group activation transition helper | **Keep split at current worker/App seam** | Worker already owns request, timeout, one-shot exchange, and response conversion. App owns coalescing, pending/inflight map, generation reuse, stale acceptance, model replacement, and live restart. A new helper would span both owners. |
| Shared `Security`-first restoration helper | **Rejected** | Watchlist includes group/scroll/model rows; Rank maintains canonical security plus accepted-result ordering; ETF uses a dynamic sorted projection; membership merges quotes/live effects first. No shared immutable contract. |
| Cross-panel navigation descriptor | **Rejected** | Its inputs would need page/modal/panel/subfocus/data availability and possibly lifecycle trigger facts. It would become a second navigation state model without owning App commits. |
| Generic navigation router / framework | **High risk / remain deferred** | Phase-061 confirms context sensitivity; it does not reduce it. Prohibited by task constraints. |
| Feature-local pure bounds/reconciliation predicate | **Requires more evidence** | Only eligible if one feature demonstrates complete immutable input/output behavior with no App field, lifecycle, callback, generic collection, or cross-feature reuse pressure. No such candidate is proven now. |

## Corrected compatibility reading

Future work must treat executable behavior as the authority when a prose matrix
is imprecise. In particular, the current `apply_detail_scroll_action` performs
a scroll mutation but returns `false`; `App::apply` then continues through the
normal navigation match. Phase-061 records the resulting selection movement.
No extraction may “fix” or change this as a side effect. Any behavioral change
requires its own reviewed feature task.

## Roadmap reassessment

The existing `src/tui/app_actions.rs` candidate remains deferred, with stronger
entry prerequisites rather than a new extraction target:

1. retain Phase-057 modal route partition and all central precedence;
2. complete the missing executable cases listed above, especially current group
   success/error/timeout and live replacement ordering;
3. freeze a full page × modal × panel × subfocus transition table against the
   actual action outcomes; and
4. prove one non-modal action family has an existing private feature owner and
   no request/fence/lifecycle/selection authority leak.

Until then, `app_actions.rs` remains an intentionally central compatibility
router. The next architectural work should favor non-navigation candidates or
an evidence-only fixture completion phase, not code movement.

## Preservation and rollback

Any future proposal must retain App main-thread writes, key/action precedence,
worker ownership, request/session/membership/group/stock-detail generations,
stale acceptance, full `Security` identity-before-index fallback, and live
replacement behavior. It must run all existing Phase-061 fixtures plus newly
completed cases before and after a candidate change.

This Phase-062 reassessment is documentation/governance only. Rollback is
local: remove this record, report, roadmap prerequisite wording, and audit
guard. No runtime, IPC, daemon, wire, persistence, configuration, or binary
rollback is required.
