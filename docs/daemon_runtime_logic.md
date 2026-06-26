# Daemon Runtime Logic — Architecture Boundary Document

## 1. Daemon Responsibilities

- Connect to OpenD and maintain connection.
- Load server-side custom groups as symbol universe.
- Subscribe to market data feeds based on market session state.
- Serve IPC clients with cached and on-demand market data.
- Manage subscription lifecycles (ensure, release, delayed unsubscribe).
- Persist and restore subscription state across restarts.
- Never calculate market-data fields locally (no 涨跌, 涨跌幅, etc.).

## 2. Startup Flow

1. Read daemon configuration from env vars (DaemonRuntimeConfig).
2. Connect to OpenD (TCP, host:port from config).
3. Run InitConnect (protocol 1001).
4. Load custom groups via GetUserSecurityGroup (3222).
5. Build in-memory watch universe from loaded groups.
6. Determine market session state via MarketSessionPolicy.
7. Start IPC server on configured socket path.
8. Subscribe to live feeds if market is open; fetch historical data if closed.
9. Start delayed-unsubscribe drain loops.

## 3. Custom Group Loading Policy

| Aspect | Policy |
|---|---|
| Source | OpenD server-side custom groups via GetUserSecurityGroup |
| Default mode | CustomGroupsOnly |
| Group selection | All or named filter via MOO_WATCHLIST_GROUPS |
| Empty group list | Valid state, logs warning |
| Auto-mutation | Never -- mutations only via explicit IPC requests |
| Refresh after mutation | Automatic via refresh_configured_watchlist_and_subscribe |
| Cache TTL | 30 seconds (MOO_CUSTOM_GROUP_CACHE_TTL_MS) |

## 4. Market/Session Policy

Defined in src/daemon/runtime_policy.rs (MarketSessionPolicy).

| Day | US Market Status |
|---|---|
| Monday-Friday, 09:30-16:00 ET | Open |
| All other times | Closed |

Limitations: US-only, no holidays, no DST, fixed hours.

## 5. Open-Market Behavior

- Subscribe to realtime BasicQuote feeds via Qot_Sub (3001).
- GetCandlesView still works on demand for any period via Qot_RequestHistoryKL (3103).

## 6. Closed-Market Behavior

- GetCandlesView fetches historical data via Qot_RequestHistoryKL (3103) on cache miss.
- Uses dynamic date window from runtime_policy::history_kline_date_range().

## 7. K-Line Default Behavior

| Aspect | Behavior |
|---|---|
| Fetch protocol | Qot_RequestHistoryKL (3103) |
| Fallback | Qot_GetKL (3110) -- legacy |
| Cache | Cache-first; miss fetches from OpenD |
| Date window | Dynamic from current date + per-period lookback |
| Lookback | 3m:30d, 15m:60d, 1h:90d, Day:365d |
| Prior subscription | Not required |

## 8. Configuration Boundary Table

| Value | Owner | Configurable | Hardcoded? | Notes |
|---|---|---|---|---|
| OpenD host | Config | Yes (MOO_OPEND_HOST) | No | Default 127.0.0.1 |
| OpenD port | Config | Yes (MOO_OPEND_PORT) | No | Default 11111 |
| IPC socket path | Config | Yes (MOO_IPC_SOCKET_PATH) | No | Default /tmp/moo.sock |
| Subscription state path | Config | Yes (MOO_SUBSCRIPTION_STATE_PATH) | No | Default data/subscriptions.json |
| Watchlist bootstrap mode | Config | Yes (MOO_WATCHLIST_BOOTSTRAP_MODE) | No | Default CustomGroupsOnly |
| Watchlist groups filter | Config | Yes (MOO_WATCHLIST_GROUPS) | No | Default All |
| Watchlist write enabled | Config | Yes (MOO_ENABLE_WATCHLIST_WRITE) | No | Default false |
| Custom group cache TTL | Config | Yes (MOO_CUSTOM_GROUP_CACHE_TTL_MS) | No | Default 30000 |
| Market code | Config | Implicit (US-only) | Scaffold | Future: configurable |
| Market timezone | Policy | Implicit (ET, -5) | Scaffold | MarketSessionPolicy |
| Market open/close times | Policy | No | Policy constant | 09:30-16:00 ET |
| Realtime quote sub-types | Daemon | No | Domain constant | SubType::Basic |
| Default K-line period | Client | Passthrough | No | IPC client supplies |
| Default historical lookback | Policy | No | Per-period constant | default_lookback_days_for_period() |
| Default candle limit | Client | Passthrough | No | IPC client supplies, clamped to 1000 |
| Qot_RequestHistoryKL ID | Protocol | Override via env | Constant | 3103 in request_history_kline.rs |
| Qot_GetKL ID (legacy) | Protocol | No | Constant | 3110 in get_kline.rs |
| Symbols / stock codes | Client | Passthrough | No | IPC client supplies |

## 9. Client Passthrough Values

| Field | IPC Source | Daemon Action |
|---|---|---|
| Symbol | GetCandlesView, EnsureSymbolFeeds, etc. | Market-data eligibility check |
| K-line period | GetCandlesView | Must be valid KlinePeriod |
| Candle limit | GetCandlesView | Clamped to 1000 max |
| Subscription types | Subscribe, EnsureSymbolFeeds | Must be valid SubType |
| Group name | AddSymbolsToCustomGroup, etc. | Must exist as custom group |

## 10. Values Never Hardcoded in Daemon Service Logic

- Calendar years as K-line date ranges (e.g. 2026-01-01)
- Protocol IDs (must come from OpenD protocol layer)
- Symbol names or stock codes
- Market session hours (must come from MarketSessionPolicy)
- Client request parameters (symbol, period, limit)

## 11. Known Limitations

- Market session: static US-only heuristic. Not holiday-aware, no DST.
- Date arithmetic: custom Rust implementation without chrono.
- Lookback periods are conservative.
