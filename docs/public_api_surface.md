# Public API Surface Inventory and Cleanup Policy

## Scope and decision

Phase-052 inventories Rust visibility and public-path ownership in the current
single-crate workspace. It is not an IPC-wire, daemon behavior, domain-model
semantic, or broad visibility refactor. A `pub` Rust path is treated as a
source-compatibility commitment even when the repository currently builds
binaries and examples together.

The inventory reviewed crate-root re-exports, `api/**` domain/client models,
and `tui/model_types.rs` presentation models, plus their production, binary,
test, example, and documentation consumers. It made one evidence-backed
cleanup only:

- removed the unconsumed `TuiSecondaryFeedDetail` presentation type and its
  `tui::model` re-export.

No serialized type, IPC DTO, public domain type, root API path, daemon trait,
OpenD facade method, or user-visible behavior changed.

## Surface taxonomy

| Classification | Meaning | Visibility policy |
|---|---|---|
| External API | Domain/config/client/error/IPC types and APIs consumed by examples, tests, binaries, or expected library users | Preserve stable module and crate-root re-export paths unless a separately coordinated API migration proves compatibility. |
| Binary-shared API | Items used by `moo-daemon`, `moo-tui`, or reusable runtime helpers but not necessarily intended as an independent library API | Keep public only when binary crate boundaries or registered downstream consumers require it; otherwise prefer `pub(crate)` in a dedicated phase. |
| Test-only API | Helpers exposed solely so integration tests can observe controlled behavior | Prefer `#[cfg(test)]`, test-support module, or `pub(crate)` where integration target boundaries allow it; do not change merely because production grep is empty. |
| Internal implementation detail | Private adapter state, renderer/presentation helper, or implementation-only conversion with no external consumer | Keep private; reduce from `pub` only after repository-wide consumer and behavior review. |
| Compatibility surface | Deprecated/raw/legacy item with a documented consumer or retained contract reason | Preserve until a dedicated consumer/sunset migration, even when ordinary production use is small. |

## Inventory result

### Crate-root re-exports (`src/lib.rs`)

The crate root intentionally provides the coordinated library-facing facade for:

- shared domain/view DTOs (`Security`, `Market`, quote, watchlist, candle,
  rank, industry, and market-breadth types);
- `MooClient` and connection/config/error types;
- daemon startup/service/status traits/types used by daemon binary, examples,
  and integration fakes;
- IPC v1 DTOs/codecs/transport error types used by TUI, probes, fixtures, and
  integration contract tests; and
- OpenD rate-limit/request types used by controlled probes and facade code.

Repository-wide references in binaries, examples, and integration tests use
these root paths extensively. Many root types are serialized directly by IPC,
persistence, config, or fixtures. Reducing or relocating root re-exports is a
coordinated public/type-path and often wire-compatibility concern, not a safe
cleanup. **No root re-export changed.**

### Shared API/domain modules (`src/api/**`)

| Surface | Classification | Evidence and disposition |
|---|---|---|
| `api::types*` public models and `api` re-exports | External API / serialized domain and boundary DTO | Every public struct/enum is governed by `domain_model_registry.toml`; consumers include daemon, IPC, TUI, examples, and tests. Preserve. |
| `MooClient`, `BasicQuoteStream`, `RawOpendResponse` | External/binary-shared API | OpenD facade, supervised daemon client, daemon fanout, examples, and fake-client tests consume them. Preserve paths. |
| `MooClient::raw_request` / `raw_request_limited` | Compatibility surface | Deprecated raw request remains controlled and `raw_request_limited` has rate-limit key semantics. Do not remove or narrow without a consumer/sunset migration. |
| `BasicQuoteStream::from_packet_receiver` | Test/binary-shared constructor | Used by supervised connection code and daemon fake-client tests. Preserve. |
| `BasicQuoteStream::subscribe_packets` | Binary-shared adapter | Used by supervised client and daemon fanout to establish feed listeners. Preserve. |
| `BasicQuoteStream::recv_batch` | Candidate requiring migration | No current non-definition textual consumer was found, but it is a public client facade method. Do not narrow during this phase without public API policy and external-consumer evidence. |
| `api::helpers::format_symbol` | External pure helper | Canonical daemon/IPC/TUI formatter, examples, and architecture docs use it. Preserve. |
| `api::helpers::first_watchlist_symbol` | External compatibility/helper | Shared client helper and an example consume it. Preserve. |
| `api::helpers::normalize_watchlist_symbol_input` | Compatibility/domain-owner candidate | Current TUI manual input has stricter US-only validation under `tui::manual_symbol`; governance identifies this API helper as the normalization owner. Do not remove/narrow or merge semantics without a separate validation/consumer decision. |
| `types_us_industry` DTOs/classifier | External/serialized API | Registered public models and industry policy consumer. Preserve; no abandoned ETF constituent surface is restored by this audit. |

### TUI presentation models (`src/tui/model_types.rs`)

These types are presentation state, not shared domain truth. `tui::model` is
public because integration render/lifecycle tests and the TUI binary consume
selected model paths. The public module path is therefore retained even where
most use is intra-TUI.

| Surface family | Classification | Disposition |
|---|---|---|
| Selection, scroll, focus, page, and watchlist context types | Binary-shared / test-visible presentation API | Used across App feature modules and selected integration tests. Preserve pending a page-family ownership migration. |
| Rows, selected details, group picker, status, loaded view model | Binary-shared / renderer/test presentation API | Used by App and renderer modules; selected public paths are integration-test consumers. Preserve. |
| Formatting/build helpers (`max_detail_scroll_offset`, `build_group_picker`) | TUI presentation helpers | Used by App/render/test consumers through the stable `tui::model` facade. Preserve. |
| `TuiSecondaryFeedDetail` | Internal unconsumed presentation detail | Removed. It had no construction, import, test, example, documentation, renderer, or binary consumer and no serialization/IPC role. |

## Consumer evidence method

Before the cleanup, the audit searched production source, `src/bin`, tests,
examples, and Markdown docs for declaration names and public paths. It also
reviewed:

- `src/lib.rs` and `src/api/mod.rs` facade/re-export sets;
- `docs/domain_model_registry.toml` and domain governance coverage;
- IPC contract governance (serialized DTO compatibility);
- architecture/modularity registries (public TUI model and API extraction
  candidates); and
- daemon trait/supervised/fanout consumers of client-stream APIs.

An empty in-repository search is not enough to remove a public crate API.
The cleanup threshold used here was stricter: a presentation-only type had no
construction, import, re-export consumer, documentation reference,
serialization, IPC, binary, example, or test use.

## Cleanup performed

`TuiSecondaryFeedDetail` was a standalone `pub` presentation struct in
`model_types.rs`, re-exported by `tui::model`, with zero consumers. It had no
serde derive, no IPC DTO presence, no App field, no renderer input, and no
external/binary/example/test/documentation reference.

Removal is source-surface cleanup only. It changes no runtime behavior,
serialized form, state owner, view construction, or public path used by this
repository.

## Deferred candidates and rationale

| Candidate | Why deferred |
|---|---|
| Broad crate-root re-export reduction | Root paths are consumed across binaries/examples/tests and often name serialized domain/IPC data. Requires public compatibility design. |
| Domain DTO visibility changes | Registry treats all public `types*.rs` models as governed domain/API models. Requires registry, consumer, serialization, ordering, and fixture review. |
| `MooClient`/stream facade narrowing | Client methods are used by daemon supervision/fanout, examples, and fakes; raw methods are explicit compatibility surface. Requires a client-facade migration. |
| TUI model family visibility changes | Existing roadmap candidate requires page-family extraction and renderer/integration consumer inventory; do not mass-change `pub` to satisfy a count. |
| `normalize_watchlist_symbol_input` removal | There is a divergence between generic helper and US-only manual-add policy. Consolidation/removal could change validation behavior and needs a dedicated decision. |
| `BasicQuoteStream::recv_batch` narrowing | No current repository call was found, but it remains a public API method. Treat external consumer compatibility as unknown until a separate API policy phase. |

## Future visibility-change checklist

A future visibility reduction must record:

1. exact declaration and all production, binary, test, example, and docs
   consumers;
2. external/source compatibility classification and public re-export impact;
3. domain registry, IPC serialization/fixture, config/persistence, and
   type-identity impact where relevant;
4. replacement/private owner and why it does not create duplicate authority;
5. focused compile/runtime tests plus full build/test/clippy; and
6. a local rollback restoring the prior declaration and re-export path.

Do not reduce visibility mechanically, use `pub(crate)` as a substitute for
consumer evidence, or remove compatibility APIs solely because ordinary source
use is sparse.

## Rollback

The Phase-052 code cleanup rolls back by restoring `TuiSecondaryFeedDetail` in
`src/tui/model_types.rs` and its re-export in `src/tui/model.rs`. Documentation
and governance coverage can be reverted independently. No IPC/daemon/binary
migration is required.
