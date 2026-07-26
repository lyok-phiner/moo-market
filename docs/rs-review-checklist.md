# RS Architecture Review Checklist

## Boundary Violations (must be absent)

```bash
# No direct rs_store() access
rg -n "rs_store\(" src/tui src/app

# No RSStore/SessionCache/BarAggregator in presentation
rg -n "RSStore|SessionCache|BarAggregator|computed_pairs" src/tui

# No synthetic batch timestamps
rg -n "rs_batch_minute|advance_rs_batch|batch_minute" src

# No App-generated session date
rg -n "MarketDate\|SessionId" src/tui/app.rs | grep -v "rs_benchmark_symbols\|rs_start_session"

# No public RsEngine
rg -n "pub struct RsEngine\|pub.*RsEngine" src

# No SystemTime fallback in unexpected places
rg -n "SystemTime::now" src/app src/tui | grep -v "rs_health\|normalizer"
```

## Invariant Checks

- [ ] `rs_series(&Symbol)` is the ONLY production caller of RSStore series lookup
- [ ] Presentation does NOT access `RsEngine`, `SessionCache`, `BarAggregator`, `computed_pairs`
- [ ] No synthetic timestamps (batch counters, arrival-order time)
- [ ] `SessionResolver` is the only session identity authority
- [ ] Tracked and benchmark symbols from the same market minute resolve to identical minute_idx
- [ ] Both tracked-first and benchmark-first arrival orders produce matches
- [ ] `health_snapshot()` is read-only; presentation does not mutate counters

## Dependency Direction

```text
Allowed:  Presentation → Runtime public API → RsEngine (private)
Forbidden:  Presentation → RsEngine
            Presentation → RSStore
            RsEngine → TUI
            SessionResolver → TUI
```

## Common Anti-Patterns

| Anti-pattern | Instead |
|---|---|
| Adding `pub` to `RsEngine` methods | Keep engine private; add to Runtime API |
| Calling `rs_store().series()` from presentation | Use `rs_series(&Symbol)` |
| Adding `Cell<u64>` counters in panel code | Use Runtime health snapshot read-only |
| Using `SystemTime::now()` for event time | Use `freshness.last_update_ms` |
| Computing `SessionId` in App | Delegate to `SessionResolver` |
| Reading `BarAggregator` or `SessionCache` from TUI | Route through engine-only |
| Forcing aggregator rollover | Allow natural minute boundaries |
