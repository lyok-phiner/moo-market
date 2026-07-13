# Phase 378 Report: Vertical Market Breadth Bars Beside Top30

## 1. Baseline and final commit

- Baseline: `ad58d2bf3bf36aaf730362a6241bbfb183788d2f` (`ad58d2b Phase 377: Add detail panel viewport scrolling`)
- Phase implementation commit: `851302d` (`Phase 378: Add vertical market breadth bars`)
- Final report-close commit: the documentation-only successor that records this implementation hash
- Baseline implementation tree was clean before the Phase 378 edits were applied.

## 2. Modified files

- `src/tui/render.rs`
- `src/tui/render_market_breadth.rs`
- `src/tui/render_market_breadth_tests.rs`
- `src/tui/market_breadth.rs`
- `tests/phase377_detail_panel_scrolling_tests.rs`
- `tasks/phase-378-vertical-market-breadth-bars-report.md`

No daemon, OpenD request, model, or IPC schema files changed.

## 3. Prior and final layout

Prior normal layout:

```text
Top30 | Watchlist
Market Breadth (full-width lower panel)
selected-symbol detail
```

Final wide layout:

```text
Market Breadth | Top30 | Watchlist
selected-symbol detail
```

The lower duplicate breadth allocation and hidden-message strip were removed. Breadth remains read-only and outside the focus cycle.

## 4. Exact breadth bucket inventory

The renderer uses `MarketBreadthSnapshot.ranges` exactly in the normalized order supplied by the existing model. It does not invent or sort buckets during rendering.

The real US `USAALL` response validated in Phase 368 contains these nine buckets:

1. `<-7%`
2. `-7~-5%`
3. `-5~-3%`
4. `-3~0%`
5. `0%`
6. `0~+3%`
7. `+3~+5%`
8. `+5~+7%`
9. `>+7%`

Limit-up, limit-down, and unknown labels remain supported by the existing `format_range_label` mapping if returned by the model.

## 5. Bar-length formula

For every row:

```text
bar_length = floor(bucket_count * available_bar_width / total_count)
```

Implementation uses saturating integer multiplication and checked division. A zero total or zero available width produces a zero-length bar. The result is capped at the available width for malformed count/total combinations. All rows share the same available width, and no largest-bucket normalization is performed.

Exact tests cover:

- `100 / 303` at width 10 = 3
- `100 / 303` at width 20 = 6, proving the largest sample bucket does not fill the bar
- `50 / 100` at width 10 = 5
- `100 / 100` at width 10 = 10
- zero count and zero total = 0

## 6. Width allocation policy

Constants:

- Top30 minimum width: 55 columns (existing policy)
- Watchlist base minimum: 40 columns
- Breadth minimum: 30 columns
- Breadth preferred maximum: 42 columns
- Breadth percentage threshold: 38 columns
- Full Watchlist width with all RS columns: 80 columns (existing policy)

Policy:

1. Reserve at least 55 columns for Top30 and 40 for Watchlist.
2. Give remaining width to breadth, bounded to 30–42 columns.
3. Give Watchlist up to its existing 80-column full-RS width.
4. Top30 receives the remaining horizontal width.
5. If breadth cannot receive 30 columns, omit breadth while retaining Top30 and Watchlist.
6. If Top30 plus the 40-column Watchlist cannot fit horizontally, use the existing safe vertical Top30/Watchlist fallback.

At 200 columns the allocation is `42 | 78 | 80`. At 125 columns it is `30 | 55 | 40`.

## 7. Narrow-terminal degradation

Inside the breadth panel:

1. the bar width shrinks first;
2. percentage is omitted below 38 panel columns;
3. the eight-column label field and five-column count field remain reserved;
4. at the 30-column minimum, a nontrivial bucket has visible bar capacity and label/count remain present.

Below the 30-column breadth minimum, breadth is omitted rather than displacing Top30. Tiny overall widths use the established vertical Top30/Watchlist fallback. Small heights clip rows in stable model order through Ratatui without panic; no breadth scrolling or navigation semantics were added.

## 8. Local update-time handling

The title remains driven by `MarketBreadthWorkflow.received_at_label`, which is populated by the shared LocalDisplayTime formatter. The title is now compact enough for the side panel:

```text
Market Breadth · HH:MM:SS
```

It does not append `UTC`, `market time`, or `Market updated`. Loading, refreshing, warning, stale, and error suffix behavior is preserved.

## 9. Deterministic render-buffer evidence

`render_buffer_contains_vertical_rows_local_title_and_exact_bar_lengths` renders a 42-column `TestBackend` with counts `50, 25, 25`, total `100`, and asserts:

- title `Market Breadth · 10:14:43`;
- no UTC or market-time label;
- one vertical row for each bucket;
- a 50% row has exactly 10 blocks in the 20-column bar field;
- a 25% row has exactly 5 blocks;
- exact counts and one-decimal percentages are present.

Additional tests assert stable order, zero-count empty bars, semantic gain/neutral/loss colors, percentage hiding, minimum-width label/count retention, and small-height safety.

## 10. Live-update before/after evidence

`newer_snapshot_replaces_old_counts_bars_and_percentages` renders the same workflow twice:

- before: first bucket count `42`, percentage `13.9%`, title time `10:14:43`;
- after: first bucket count `1`, total `262`, percentage `0.4%`, title time `10:14:48`.

The second buffer contains the new values and time and no longer contains the old `13.9%` value. This verifies refresh replacement at the renderer boundary without changing the daemon/model update path.

## 11. Complete test mapping

| Requirement | Deterministic evidence |
|---|---|
| Breadth left of Top30 | `wide_layout_puts_breadth_left_top30_middle_watchlist_right` |
| No lower duplicate | lower breadth allocation removed from `render_main_content`; layout test has one breadth rectangle |
| One row per bucket | `vertical_rows_one_per_bucket` |
| Stable model order | `bucket_order_is_stable` |
| Total-population scale | `bar_length_uses_share_of_total` |
| 100% fills | `bar_length_100_percent_fills_all` |
| 50% half-fills | `bar_length_50_percent_fills_half` |
| Zero count empty | `zero_count_bucket_has_empty_bar` |
| Zero total safe | `bar_length_zero_total_no_panic` plus existing zero-total percentage test |
| Accurate count | `count_displayed_accurately` and render-buffer test |
| Accurate percentage/model total | render-buffer test and existing `percentages_use_snapshot_total` |
| Semantic styles | `negative_zero_positive_colors_correct` |
| Local title semantics | render-buffer test and Phase 373–375 tests |
| Bar shrinks / percentage hides | `percentage_hidden_when_narrow` |
| Label/count retained | `percentage_hidden_when_narrow` |
| Tiny width safe | `tiny_layout_stacks_top30_and_watchlist_without_panicking` |
| Small height safe | `small_height_clips_deterministically_without_panicking` |
| Top30/Watchlist intact | panel layout tests and Phase 376–377 surrounding-panel tests |
| Detail reachable/functional | Phase 376 and Phase 377 suites |
| Focus/navigation unchanged | breadth has no focus enum/action changes; full suite |
| Model/IPC unchanged | no model or IPC production changes; Phase 374/375 schema tests |
| Repeated updates replace old values | `newer_snapshot_replaces_old_counts_bars_and_percentages` |
| Status/integrity intact | existing full suite |

The Phase 377 selection-reset test was made boundary-independent by moving toward the opposite valid row when the fixture starts on its final row; its asserted scrolling behavior is unchanged.

## 12. Quality gates

- `cargo fmt --check` — passed
- `cargo check --all-targets --all-features` — passed
- `cargo test --all-targets --all-features -- --test-threads=1` — passed
- `cargo clippy --all-targets --all-features -- -D warnings` — passed
- `git diff --check` — passed
- `cargo test --test governance_line_count_tests` — passed
- Production breadth renderer: 174 lines; tests split into the test-only `render_market_breadth_tests.rs`

## 13. Remaining limitations

- Breadth is intentionally omitted when the terminal cannot support the 30-column breadth minimum in addition to the preserved Top30 and Watchlist minima.
- Small heights clip later buckets; no breadth scrolling was introduced.
- Counts wider than four digits can consume adjacent bar padding, but remain numerically accurate and do not panic.
- This phase provides deterministic update evidence rather than a new external OpenD capture; the data request and live refresh mechanism are unchanged.

## 14. Acceptance checklist

- [x] Market breadth is rendered vertically.
- [x] Each bucket has a horizontal proportional bar.
- [x] Bar scale uses total market population.
- [x] Counts remain visible at the breadth minimum.
- [x] Percentages are shown when width permits.
- [x] Breadth is directly left of Top30.
- [x] The lower duplicate location is removed.
- [x] Bucket order is stable.
- [x] Local update-time semantics remain correct.
- [x] Top30 and Watchlist/right-side rendering remain intact.
- [x] Narrow and small terminal layouts are safe.
- [x] No daemon, OpenD, model, or IPC schema change was introduced.
- [x] Quality gates pass.
- [x] Final Phase 378 commit recorded and working tree clean.
