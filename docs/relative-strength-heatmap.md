# Relative Strength Braille Area Chart

The TUI visualizes the existing cumulative intraday relative-strength series without changing its definition:

`RS = symbol return from the regular-session open - benchmark return from the regular-session open`, in percentage points.

The chart uses Unicode Braille. Each Braille character contains two horizontal dot columns, and each dot column represents exactly one regular-session minute. Narrow terminals show the newest minutes without aggregation or interpolation. Missing minutes remain empty columns.

The zero axis is fixed at the vertical center. Positive values fill upward using the theme positive semantic color; negative values fill downward using the theme negative semantic color. The axis uses secondary text styling, so direction remains visible without color.

Y scales are symmetric fixed levels: ±0.5, ±1, ±2, ±3, ±5, ±8, and ±12 pp. A symbol starts at the smallest fitting level and expands only when required. It does not shrink within the session or on resize. Values beyond ±12 pp are clipped and marked as overflow.
