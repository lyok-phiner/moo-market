# Relative Strength Braille Area Chart

The TUI visualizes the existing cumulative intraday relative-strength series without changing its definition:

`RS = symbol return from the regular-session open - benchmark return from the regular-session open`, in percentage points.

The chart uses Unicode Braille with one character position per regular-session minute. Each minute uses only the left vertical dot column (dots 1, 2, 3, and 7), allowing every minute to carry an independent positive or negative semantic foreground style. Narrow terminals show the newest minutes without aggregation or interpolation. Missing minutes retain a complete character position and the zero-axis geometry.

The zero axis is fixed at the vertical center. Positive values fill upward using the theme positive semantic color; negative values fill downward using the theme negative semantic color. The axis uses secondary text styling, so direction remains visible without color.

Y scales are symmetric fixed levels: ±0.5, ±1, ±2, ±3, ±5, ±8, and ±12 pp. A symbol starts at the smallest fitting level and expands only when required. It does not shrink within the session or on resize. Values beyond ±12 pp are clipped and marked as overflow.
