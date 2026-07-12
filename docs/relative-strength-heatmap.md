# Watchlist Rolling Relative Strength

The TUI displays rolling RS only in Watchlist rows. No RS graph or Selected Symbol Detail panel exists.

For window `N` in 1, 5, or 15 minutes:

```text
RS_N(t) = (symbol_close(t) / symbol_close(t-N) - 1) * 100
        - (QQQ_close(t) / QQQ_close(t-N) - 1) * 100
```

Both target endpoints and both exact start endpoints must exist in the same regular trading session. Missing endpoints yield `--`; intermediate missing minutes do not matter. Returns are calculated from endpoint price ratios rather than sums of one-minute percentages.

Only the configured benchmark and authoritative Ready watchlist membership are tracked. Top50-only symbols do not enter the RS universe and Top50 rows never display RS. Wide Watchlist panels show RS1m, RS5m, and RS15m; narrower panels progressively retain RS5m/RS15m, RS5m only, then no RS columns while preserving membership, symbol, last, and change percentage.
