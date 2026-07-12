# Watchlist Rolling Relative Strength

The TUI displays rolling RS only in Watchlist rows. No RS graph or Selected Symbol Detail panel exists.

The first Watchlist RS column is the existing session-open-to-current cumulative RS. Rolling windows then use `N` in 1, 5, 15, or 60 minutes:

```text
RS_N(t) = (symbol_close(t) / symbol_close(t-N) - 1) * 100
        - (QQQ_close(t) / QQQ_close(t-N) - 1) * 100
```

Both target endpoints and both exact start endpoints must exist in the same regular trading session. Missing endpoints yield `--`; intermediate missing minutes do not matter. Returns are calculated from endpoint price ratios rather than sums of one-minute percentages.

Only the configured benchmark and authoritative Ready watchlist membership are tracked. Top50-only symbols do not enter the RS universe and Top50 rows never display RS. The fixed order is `RS, RS1m, RS5m, RS15m, RS60m`. Width degradation hides noisy RS1m first, then RS60m, RS15m, and RS5m, preserving current RS until the extreme-narrow layout.
