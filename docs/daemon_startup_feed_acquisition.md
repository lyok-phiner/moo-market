# Daemon Startup Feed Acquisition

## Startup Sequence

1. Read daemon configuration from env vars (`DaemonRuntimeConfig`)
2. Connect to OpenD (TCP)
3. Run `InitConnect` (protocol 1001)
4. Load server-side custom groups via `GetUserSecurityGroup` (3222)
5. Build runtime symbol universe from loaded groups
6. Call `OpenDMarketSessionProvider::decide_for_symbols()` to query `Qot_GetMarketState` (3223)
7. Auto-subscribe Basic quote feeds for symbols with `Open` market state
8. Start IPC server
9. Start delayed-unsubscribe drain loops

## Symbol Universe Source

Symbols come from OpenD server-side custom groups only.
No hardcoded symbols, no fallback symbols, no default symbol list.

## Market State Decision Source

`OpenDMarketSessionProvider` queries `Qot_GetMarketState` (3223) for all universe symbols.
If OpenD succeeds, decisions are authoritative with source `OpenD`.
If OpenD fails, decisions fall back to local `MarketSessionPolicy` with source `PolicyFallback`.

## Auto-Subscribe Behavior

| Decision | Auto-Subscribe Basic |
|---|---|
| Open | Yes |
| Closed | No |
| Unknown | No |
| PolicyFallback (open) | Yes |
| PolicyFallback (closed) | No |
| PolicyFallback (unknown) | No |

## Interaction with Restored Subscriptions

Persisted subscriptions from previous sessions are restored before market state query.
Symbols that were subscribed before restart but are Closed/Unknown are released.

## Interaction with GetCandlesView

`GetCandlesView` is independent of startup feed acquisition.
It always works via `Qot_RequestHistoryKL` (3103) cache-first + fetch-on-miss.
No prior `EnsureSymbolFeeds` required.

## Failure Handling

- OpenD connection failure: daemon exits with error.
- OpenD market state failure: fallback to `MarketSessionPolicy`, logged as warning.
- Auto-subscribe failure: logged per-symbol but does not prevent daemon startup.

## Hardcoding Prevention

No hardcoded symbols, market codes, protocol IDs, or date ranges.
All protocol IDs come from OpenD protocol modules.
All session rules come from `MarketSessionPolicy` or `OpenDMarketSessionProvider`.
