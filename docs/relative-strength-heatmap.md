# Relative Strength Text Display

The TUI retains the cumulative intraday relative-strength calculation but no longer provides an RS graph, heatmap, Braille area chart, scale, zero axis, overflow marker, or time axis.

The selected-symbol detail displays only the latest value:

```text
RS vs QQQ: -3.87pp
```

RS remains defined as the symbol return from the regular-session open minus the configured benchmark return from the same session open, in percentage points. Positive and negative text use the existing semantic theme colors. Missing data displays a pending placeholder.

The existing one-minute RS ingestion and session history remain because the engine uses session-open candles and minute updates to maintain the latest value and because calculation regression tests exercise correction, gap, and session-reset behavior. The history is not rendered graphically.
