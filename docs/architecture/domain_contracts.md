# Domain Contracts (000S.18)

Cross-crate shared data contracts that IPC and service boundaries depend on.
Implementation state stays with the owning runtime; contracts live in
`moo_domain` (or the protocol/model crates) so the IPC Runtime can depend on
contracts without depending on daemon-core implementation types.

| Contract | Owner | Serialization | Consumers | Prohibited deps |
|---|---|---|---|---|
| `WatchlistMembershipPublication` | moo_domain (watchlist_publication.rs) | serde JSON | daemon-core watchlist/commit, warm bootstrap IPC | daemon-core implementation |
| `WatchlistPublicationSource` | moo_domain | serde JSON | watchlist commit, IPC watchlist handlers | daemon-core implementation |
| `today_date_string()` | moo_domain | n/a | warm bootstrap session identity, market-data mirrors | daemon-core implementation |
| `DaemonStatus` | moo-daemon-models | serde JSON | status IPC, TUI | daemon-core implementation |
| `OpenDConnectionStatus` | moo-daemon-models | serde JSON | status/health IPC, TUI | daemon-core implementation |
| `RefreshStatus` / `StartupFeedStatus` | moo-daemon-models | serde JSON | status IPC, TUI | daemon-core implementation |
| `TimelineSnapshot` / `TimelineDatasetKey` | moo_domain | serde JSON | timeline IPC | daemon-core implementation |
| `ResidentManifest` / `ResidentReplay` | moo_domain | serde JSON | resident-manifest IPC | daemon-core implementation |
| `WarmBootstrapSnapshot` | moo-daemon-models | serde JSON | warm bootstrap | daemon-core implementation |
| `SubscriptionTable` / `FeedLeaseTable` | moo-subscription-runtime | serde JSON | subscription IPC, daemon service | TUI/lifecycle |

## Versioning

Contracts use the `schema_version` field on Product envelopes where applicable;
DTO contracts follow the workspace serde model. Any change to a serialized
contract requires the IPC contract registry update and a compatibility fixture.

## Prohibited dependencies

- IPC APIs must never reference daemon-core implementation structs/enums/helpers.
- `moo_domain` must not depend on daemon, TUI, IPC, or subscription crates.
- Contract owners must not be re-exported through daemon-core for new code.
