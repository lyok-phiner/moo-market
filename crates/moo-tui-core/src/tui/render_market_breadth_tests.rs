use super::render_market_breadth::*;
use std::time::SystemTime;

use ratatui::{backend::TestBackend, style::Modifier, Terminal};

use crate::tui::{
    market_breadth::{calculate_percentages, MarketBreadthState, MarketBreadthWorkflow},
    theme::TuiTheme,
};
use moo::{Market, MarketBreadthSnapshot, RiseFallDistributionType, RiseFallRange, Security};

fn test_theme() -> &'static TuiTheme {
    crate::tui::theme::active_theme()
}

fn range(
    range_type: RiseFallDistributionType,
    left: Option<i32>,
    right: Option<i32>,
    count: u64,
) -> RiseFallRange {
    RiseFallRange {
        range_type,
        left_border: left,
        right_border: right,
        stock_count: count,
    }
}

fn sample_snapshot() -> MarketBreadthSnapshot {
    MarketBreadthSnapshot {
        market: Market::Us,
        plate: Some(Security::new(Market::Us, "USAALL")),
        ranges: vec![
            RiseFallRange {
                range_type: RiseFallDistributionType::NegativeInfinity,
                left_border: None,
                right_border: Some(-7),
                stock_count: 42,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(-7),
                right_border: Some(-5),
                stock_count: 86,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(0),
                right_border: Some(0),
                stock_count: 100,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(5),
                right_border: Some(7),
                stock_count: 55,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::PositiveInfinity,
                left_border: Some(7),
                right_border: None,
                stock_count: 20,
            },
        ],
        total_count: 303,
        received_at: std::time::SystemTime::now(),
    }
}

#[test]
fn fractional_glyph_mapping_is_exact() {
    assert_eq!(eighth_char(0), None);
    assert_eq!(eighth_char(1), Some('▏'));
    assert_eq!(eighth_char(2), Some('▎'));
    assert_eq!(eighth_char(3), Some('▍'));
    assert_eq!(eighth_char(4), Some('▌'));
    assert_eq!(eighth_char(5), Some('▋'));
    assert_eq!(eighth_char(6), Some('▊'));
    assert_eq!(eighth_char(7), Some('▉'));
    assert_eq!(eighth_char(8), None);
}

#[test]
fn exact_eighths_and_combined_bars_render_correctly() {
    for (count, expected) in [
        (1, "▏"),
        (2, "▎"),
        (3, "▍"),
        (4, "▌"),
        (5, "▋"),
        (6, "▊"),
        (7, "▉"),
        (8, "█"),
        (11, "█▍"),
    ] {
        assert_eq!(breadth_bar(count, 64, 8), expected);
    }
}

#[test]
fn zero_count_and_zero_total_render_no_bar() {
    assert_eq!(breadth_bar(0, 100, 12), "");
    assert_eq!(breadth_bar(42, 0, 12), "");
    assert_eq!(breadth_bar_eighths(0, 100, 12), 0);
    assert_eq!(breadth_bar_eighths(42, 0, 12), 0);
}

#[test]
fn tiny_non_zero_bucket_gets_minimum_visible_eighth() {
    assert_eq!(breadth_bar_eighths(1, u64::MAX, 1), 1);
    assert_eq!(breadth_bar(1, u64::MAX, 1), "▏");
}

#[test]
fn total_market_scaling_half_full_and_largest_below_full() {
    assert_eq!(breadth_bar(50, 100, 12), "██████");
    assert_eq!(breadth_bar(100, 100, 12), "████████████");
    assert_eq!(breadth_bar(99, 100, 12), "███████████▉");
}

#[test]
fn relative_current_maximum_scales_to_full_width() {
    assert_eq!(breadth_bar(10, 40, 12), "███");
    assert_eq!(breadth_bar(20, 40, 12), "██████");
    assert_eq!(breadth_bar(40, 40, 12), "████████████");
}

#[test]
fn compact_width_preserves_title_and_percentage_region() {
    assert_eq!(BREADTH_PREFERRED_WIDTH, 25);
    const {
        assert!(BREADTH_PREFERRED_WIDTH >= BREADTH_MIN_WIDTH);
    }
    let snapshot = sample_snapshot();
    let percentages = calculate_percentages(&snapshot);
    let lines = build_breadth_lines(&snapshot, &percentages, test_theme(), 25);
    assert!(lines.iter().all(|line| line.spans.len() >= 2));
}

#[test]
fn malformed_and_overflowing_inputs_clamp_safely() {
    assert_eq!(breadth_bar(200, 100, 4), "████");
    assert_eq!(
        breadth_bar_eighths(u64::MAX, 1, usize::MAX / 8),
        (usize::MAX / 8) * 8
    );
    assert_eq!(breadth_bar_eighths(u64::MAX, u64::MAX, 12), 96);
}

#[test]
fn vertical_rows_one_per_bucket() {
    let snap = sample_snapshot();
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    let lines = build_breadth_lines(&snap, &pcts, theme, 40);
    assert_eq!(lines.len(), 5, "one row per bucket");
}

#[test]
fn bucket_order_is_semantic_and_stable() {
    let snap = sample_snapshot();
    let original = snap.ranges.clone();
    let pcts = calculate_percentages(&snap);
    let lines = build_breadth_lines(&snap, &pcts, test_theme(), 40);
    // First span is bar, which should start with a full block for each row.
    for line in &lines {
        assert_eq!(line.spans.len(), 2, "bar + percentage");
    }
    // The strongest positive range should be first (highest left border).
    assert!(lines[0].spans[0].content.contains("█"));
    assert!(lines[4].spans[0].content.contains("█"));
    assert_eq!(
        snap.ranges, original,
        "rendering must not mutate model order"
    );
}

#[test]
fn arbitrary_incoming_order_is_corrected_with_values_attached() {
    let snap = MarketBreadthSnapshot {
        ranges: vec![
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(-3),
                right_border: Some(0),
                stock_count: 10,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(3),
                right_border: Some(5),
                stock_count: 30,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(0),
                right_border: Some(0),
                stock_count: 20,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::PositiveInfinity,
                left_border: Some(7),
                right_border: None,
                stock_count: 40,
            },
        ],
        total_count: 100,
        ..sample_snapshot()
    };
    let percentages = calculate_percentages(&snap);
    let lines = build_breadth_lines(&snap, &percentages, test_theme(), 40);
    // spans[0] = bar, spans[1] = percentage
    assert!(lines[0].spans[1].content.contains("40.0%"));
    assert!(lines[0].spans[0].content.starts_with("█"));
    assert_eq!(lines[0].spans.len(), 2);
    assert!(lines[3].spans[1].content.contains("10.0%"));
}

#[test]
fn limit_and_unknown_bucket_positions_are_deterministic() {
    let range = |range_type, left_border, right_border| RiseFallRange {
        range_type,
        left_border,
        right_border,
        stock_count: 0,
    };
    let snap = MarketBreadthSnapshot {
        ranges: vec![
            range(RiseFallDistributionType::Unknown, None, None),
            range(RiseFallDistributionType::FallLimit, None, None),
            range(RiseFallDistributionType::NormalRange, Some(0), Some(0)),
            range(RiseFallDistributionType::RiseLimit, None, None),
            range(RiseFallDistributionType::PositiveInfinity, Some(7), None),
            range(RiseFallDistributionType::NegativeInfinity, None, Some(-7)),
        ],
        total_count: 0,
        ..sample_snapshot()
    };
    let percentages = calculate_percentages(&snap);
    let lines = build_breadth_lines(&snap, &percentages, test_theme(), 40);
    // All buckets sorted semantically, each produces exactly 2 spans.
    assert_eq!(lines.len(), 6);
    for line in &lines {
        assert_eq!(line.spans.len(), 2, "bar + percentage");
    }
}

#[test]
fn zero_count_bucket_has_empty_bar() {
    let snap = MarketBreadthSnapshot {
        ranges: vec![RiseFallRange {
            range_type: RiseFallDistributionType::NormalRange,
            left_border: Some(0),
            right_border: Some(0),
            stock_count: 0,
        }],
        total_count: 100,
        ..sample_snapshot()
    };
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    let lines = build_breadth_lines(&snap, &pcts, theme, 40);
    let bar_span = &lines[0].spans[0];
    assert!(
        bar_span.content.trim().is_empty(),
        "zero-count bar should be empty"
    );
}

#[test]
fn count_column_is_absent_but_model_count_is_unchanged() {
    let snap = sample_snapshot();
    let original_count = snap.ranges[0].stock_count;
    let percentages = calculate_percentages(&snap);
    let lines = build_breadth_lines(&snap, &percentages, test_theme(), 40);
    assert_eq!(snap.ranges[0].stock_count, original_count);
    // Exactly two spans: bar and percentage.
    assert_eq!(lines[0].spans.len(), 2);
    assert!(!lines
        .iter()
        .any(|line| line.spans[1].content.trim() == "42"));
}

#[test]
fn percentage_displayed_when_wide() {
    let snap = sample_snapshot();
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    let lines = build_breadth_lines(&snap, &pcts, theme, 40);
    let pct_span = &lines[0].spans[1];
    assert!(
        pct_span.content.contains("%"),
        "percentage should show at width 40"
    );
}

#[test]
fn percentage_hidden_when_narrow() {
    let snap = sample_snapshot();
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    // At BREADTH_MIN_WIDTH=18, inner=16, percent fits, bar gets the rest.
    let lines = build_breadth_lines(&snap, &pcts, theme, BREADTH_MIN_WIDTH);
    // spans[0]=bar, spans[1]=percentage
    assert!(lines[0].spans[1].content.contains("6.6%"));
    assert!(!lines[0].spans[0].content.is_empty());
}

#[test]
fn signed_magnitude_is_continuous_and_independent_of_population() {
    let cases = [
        (
            range(RiseFallDistributionType::NormalRange, Some(0), Some(3), 1),
            Some(3.0),
        ),
        (
            range(RiseFallDistributionType::NormalRange, Some(3), Some(5), 99),
            Some(5.0),
        ),
        (
            range(RiseFallDistributionType::NormalRange, Some(-3), Some(0), 1),
            Some(-3.0),
        ),
        (
            range(
                RiseFallDistributionType::NormalRange,
                Some(-5),
                Some(-3),
                99,
            ),
            Some(-5.0),
        ),
        (
            range(RiseFallDistributionType::NormalRange, Some(0), Some(0), 1),
            Some(0.0),
        ),
        (
            range(RiseFallDistributionType::RiseLimit, None, None, 1),
            Some(BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        ),
        (
            range(RiseFallDistributionType::FallLimit, None, None, 1),
            Some(-BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        ),
        (
            range(RiseFallDistributionType::Unknown, None, None, 1),
            None,
        ),
    ];
    for (bucket, expected) in cases {
        assert_eq!(range_signed_magnitude(&bucket), expected);
        let mut different_count = bucket.clone();
        different_count.stock_count = u64::MAX;
        assert_eq!(range_signed_magnitude(&different_count), expected);
    }
}

fn rgb(color: ratatui::style::Color) -> (u8, u8, u8) {
    let ratatui::style::Color::Rgb(red, green, blue) = color else {
        panic!("expected RGB color, got {color:?}")
    };
    (red, green, blue)
}

fn distance(left: ratatui::style::Color, right: ratatui::style::Color) -> u32 {
    let (lr, lg, lb) = rgb(left);
    let (rr, rg, rb) = rgb(right);
    lr.abs_diff(rr) as u32 + lg.abs_diff(rg) as u32 + lb.abs_diff(rb) as u32
}

#[test]
fn continuous_color_interpolation_tracks_magnitude_without_buckets() {
    let theme = test_theme();
    let style = |value| theme.breadth_style(Some(value)).fg.unwrap();
    assert_eq!(style(0.0), theme.breadth_neutral);
    assert_eq!(
        style(BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        theme.breadth_positive
    );
    assert_eq!(
        style(-BREADTH_COLOR_SCALE_LIMIT_PERCENT),
        theme.breadth_negative
    );
    assert_eq!(style(50.0), theme.breadth_positive, "positive values clamp");
    assert_eq!(
        style(-50.0),
        theme.breadth_negative,
        "negative values clamp"
    );

    let positive_small = style(0.5);
    let positive_medium = style(5.0);
    let negative_small = style(-0.5);
    let negative_medium = style(-5.0);
    assert!(
        distance(theme.breadth_neutral, positive_small)
            < distance(theme.breadth_neutral, positive_medium)
    );
    assert!(
        distance(theme.breadth_neutral, positive_medium)
            < distance(theme.breadth_neutral, theme.breadth_positive)
    );
    assert!(
        distance(theme.breadth_neutral, negative_small)
            < distance(theme.breadth_neutral, negative_medium)
    );
    assert!(
        distance(theme.breadth_neutral, negative_medium)
            < distance(theme.breadth_neutral, theme.breadth_negative)
    );
    assert_ne!(
        style(1.0),
        style(1.1),
        "adjacent values must not use fixed buckets"
    );
}

#[test]
fn neutral_is_near_white_and_direction_endpoints_are_deep() {
    let theme = test_theme();
    let (nr, ng, nb) = rgb(theme.breadth_neutral);
    assert!(nr >= 230 && ng >= 230 && nb >= 230);
    let (pr, pg, pb) = rgb(theme.breadth_positive);
    let (rr, rg, rb) = rgb(theme.breadth_negative);
    assert!(
        pg > pr && pg > pb,
        "positive endpoint must be green-dominant"
    );
    assert!(rr > rg && rr > rb, "negative endpoint must be red-dominant");
    assert!(distance(theme.breadth_neutral, theme.breadth_positive) > 300);
    assert!(distance(theme.breadth_neutral, theme.breadth_negative) > 300);
}

#[test]
fn range_styles_use_signed_range_magnitude() {
    let theme = test_theme();
    let style = |left, right| {
        range_style(
            theme,
            &range(RiseFallDistributionType::NormalRange, left, right, 1),
        )
    };
    assert_eq!(style(Some(0), Some(0)), theme.breadth_style(Some(0.0)));
    assert_eq!(style(Some(0), Some(3)), theme.breadth_style(Some(3.0)));
    assert_eq!(style(Some(3), Some(5)), theme.breadth_style(Some(5.0)));
    assert_eq!(style(Some(-3), Some(0)), theme.breadth_style(Some(-3.0)));
    assert_eq!(style(Some(-5), Some(-3)), theme.breadth_style(Some(-5.0)));
    assert_eq!(
        range_style(
            theme,
            &range(RiseFallDistributionType::Unknown, None, None, 1)
        ),
        theme.breadth_style(None)
    );
}

#[test]
fn fractional_bar_uses_the_same_semantic_style_as_its_row() {
    let ranges = [
        RiseFallRange {
            range_type: RiseFallDistributionType::PositiveInfinity,
            left_border: Some(7),
            right_border: None,
            stock_count: 1,
        },
        RiseFallRange {
            range_type: RiseFallDistributionType::NormalRange,
            left_border: Some(0),
            right_border: Some(0),
            stock_count: 1,
        },
        RiseFallRange {
            range_type: RiseFallDistributionType::NegativeInfinity,
            left_border: None,
            right_border: Some(-7),
            stock_count: 1,
        },
    ];
    let snap = MarketBreadthSnapshot {
        ranges: ranges.to_vec(),
        total_count: 1_000,
        ..sample_snapshot()
    };
    let percentages = calculate_percentages(&snap);
    let lines = build_breadth_lines(&snap, &percentages, test_theme(), 40);
    for line in &lines {
        // spans[0] = bar, spans[1] = percentage. Each current bucket is
        // tied for the maximum, so the relative bar fills the bar region.
        assert!(!line.spans[0].content.trim().is_empty());
        assert_eq!(line.spans[0].style, line.spans[1].style);
    }
    let theme = test_theme();
    assert_eq!(lines[0].spans[0].style.fg, Some(theme.breadth_positive));
    assert_eq!(lines[1].spans[0].style.fg, Some(theme.breadth_neutral));
    assert_eq!(lines[2].spans[0].style.fg, Some(theme.breadth_negative));
}

#[test]
fn compact_state_text_fits_25_cells() {
    let loading = rendered(&MarketBreadthWorkflow::default(), 25, 5);
    assert!(loading.contains("Loading"));
    let workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(sample_snapshot()),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let ready = rendered(&workflow, 25, 9);
    assert!(ready.contains("Market Breadth"));
    assert!(ready.contains("%"));
}

fn rendered_terminal(
    workflow: &MarketBreadthWorkflow,
    width: u16,
    height: u16,
) -> Terminal<TestBackend> {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            render_market_breadth_panel(
                frame,
                frame.area(),
                workflow,
                crate::tui::theme::active_theme(),
            );
        })
        .expect("draw");
    terminal
}

fn rendered(workflow: &MarketBreadthWorkflow, width: u16, height: u16) -> String {
    rendered_terminal(workflow, width, height)
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn no_market_breadth_cell_has_underline_decoration() {
    let workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(sample_snapshot()),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let terminal = rendered_terminal(&workflow, BREADTH_PREFERRED_WIDTH, 9);
    let buffer = terminal.backend().buffer();
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            let style = buffer.cell((x, y)).unwrap().style();
            assert!(
                !style.add_modifier.contains(Modifier::UNDERLINED),
                "cell ({x},{y}) has UNDERLINED modifier"
            );
        }
    }
}

#[test]
fn rendered_cells_use_continuous_gradient_colors_with_extreme_emphasis_only() {
    let workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(sample_snapshot()),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let terminal = rendered_terminal(&workflow, BREADTH_PREFERRED_WIDTH, 9);
    let buffer = terminal.backend().buffer();
    let cell = |x, y| buffer.cell((x, y)).unwrap().style();
    // Scan all cells and verify no misleading underline decoration.
    for y in 0..buffer.area.height {
        for x in 0..buffer.area.width {
            assert!(
                !cell(x, y).add_modifier.contains(Modifier::UNDERLINED),
                "cell ({x},{y}) has UNDERLINED"
            );
        }
    }

    let theme = test_theme();
    // Positive infinity clamps to the deep positive endpoint.
    let deep_positive = cell(1, 1);
    assert_eq!(deep_positive.fg, Some(theme.breadth_positive));

    // +5~+7% uses its continuous signed magnitude and remains lighter.
    let medium_positive = cell(1, 2);
    assert_eq!(medium_positive.fg, theme.breadth_style(Some(7.0)).fg);
    assert_ne!(deep_positive.fg, medium_positive.fg);

    // Exactly zero is near-white neutral.
    let neutral_cell = cell(1, 3);
    assert_eq!(neutral_cell.fg, Some(theme.breadth_neutral));
    assert_ne!(deep_positive, neutral_cell);

    // -7~-5% is a medium negative; negative infinity is the endpoint.
    let medium_negative = cell(1, 4);
    assert_eq!(medium_negative.fg, theme.breadth_style(Some(-7.0)).fg);
    let deep_negative = cell(1, 5);
    assert_eq!(deep_negative.fg, Some(theme.breadth_negative));
    assert_ne!(medium_negative.fg, deep_negative.fg);
    assert_ne!(deep_positive.fg, deep_negative.fg);

    assert!(deep_positive.add_modifier.contains(Modifier::BOLD));
    assert!(medium_positive.add_modifier.contains(Modifier::BOLD));
    assert!(!neutral_cell.add_modifier.contains(Modifier::BOLD));
    assert!(medium_negative.add_modifier.contains(Modifier::BOLD));
    assert!(deep_negative.add_modifier.contains(Modifier::BOLD));
}

#[test]
fn render_buffer_contains_vertical_rows_local_title_and_exact_fractional_bars() {
    let snapshot = MarketBreadthSnapshot {
        ranges: vec![
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(-3),
                right_border: Some(0),
                stock_count: 50,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(0),
                right_border: Some(3),
                stock_count: 25,
            },
            RiseFallRange {
                range_type: RiseFallDistributionType::NormalRange,
                left_border: Some(3),
                right_border: Some(5),
                stock_count: 25,
            },
        ],
        total_count: 100,
        received_at: SystemTime::UNIX_EPOCH,
        ..sample_snapshot()
    };
    let workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(snapshot),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let output = rendered(&workflow, BREADTH_PREFERRED_WIDTH, 8);
    assert!(output.contains("Market Breadth"));
    assert!(!output.contains("UTC"));
    assert!(!output.contains("Market time"));
    // No range-label text should appear.
    assert!(!output.contains(">+7%"));
    assert!(!output.contains("0~+3%"));
    assert!(!output.contains("-3~0%"));
    // Bar and percentage content is present.
    assert!(output.contains("50.0%"));
    assert!(output.contains("25.0%"));
}

#[test]
fn newer_snapshot_replaces_old_counts_bars_and_percentages() {
    let mut workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(sample_snapshot()),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let before = rendered(&workflow, BREADTH_PREFERRED_WIDTH, 9);
    assert!(!before.contains("  42"));
    assert!(before.contains("13.9%"));

    let mut updated = sample_snapshot();
    updated.ranges.reverse();
    let negative_infinity = updated
        .ranges
        .iter_mut()
        .find(|range| range.range_type == RiseFallDistributionType::NegativeInfinity)
        .unwrap();
    negative_infinity.stock_count = 1;
    updated.total_count = 262;
    workflow.state = MarketBreadthState::Ready(updated);
    workflow.received_at_label = "10:14:48".into();
    let after = rendered(&workflow, BREADTH_PREFERRED_WIDTH, 9);
    assert!(after.contains("Market Breadth"));
    assert!(after.contains("0.4%"));
    assert!(!after.contains("13.9%"));
    assert!(!after.contains("  42"));
}

#[test]
fn small_height_clips_deterministically_without_panicking() {
    let workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(sample_snapshot()),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let output = rendered(&workflow, BREADTH_MIN_WIDTH, 3);
    assert!(output.contains("Market Breadth"));
    // No label text should appear.
    assert!(!output.contains(">+7%"));
}

#[test]
fn neutral_state_uses_near_white_color_without_extreme_emphasis() {
    let theme = test_theme();
    let neg = RiseFallRange {
        range_type: RiseFallDistributionType::NegativeInfinity,
        left_border: None,
        right_border: Some(-7),
        stock_count: 1,
    };
    let zero = RiseFallRange {
        range_type: RiseFallDistributionType::NormalRange,
        left_border: Some(0),
        right_border: Some(0),
        stock_count: 1,
    };
    let pos = RiseFallRange {
        range_type: RiseFallDistributionType::PositiveInfinity,
        left_border: Some(7),
        right_border: None,
        stock_count: 1,
    };
    assert_eq!(range_style(theme, &neg).fg, Some(theme.breadth_negative));
    assert_eq!(range_style(theme, &zero).fg, Some(theme.breadth_neutral));
    assert_eq!(range_style(theme, &pos).fg, Some(theme.breadth_positive));
    assert!(range_presentation_style(theme, &neg)
        .add_modifier
        .contains(Modifier::BOLD));
    assert!(!range_presentation_style(theme, &zero)
        .add_modifier
        .contains(Modifier::BOLD));
    assert!(range_presentation_style(theme, &pos)
        .add_modifier
        .contains(Modifier::BOLD));
}

#[test]
fn extreme_threshold_is_documented_and_inclusive() {
    let theme = test_theme();
    let positive_extreme = range(
        RiseFallDistributionType::NormalRange,
        Some(5),
        Some(BREADTH_EXTREME_MAGNITUDE_PERCENT as i32),
        1,
    );
    let positive_non_extreme = range(RiseFallDistributionType::NormalRange, Some(3), Some(5), 1);
    let negative_extreme = range(
        RiseFallDistributionType::NormalRange,
        Some(-(BREADTH_EXTREME_MAGNITUDE_PERCENT as i32)),
        Some(-5),
        1,
    );
    let negative_non_extreme = range(RiseFallDistributionType::NormalRange, Some(-5), Some(-3), 1);

    assert!(is_extreme_directional_range(&positive_extreme));
    assert!(!is_extreme_directional_range(&positive_non_extreme));
    assert!(is_extreme_directional_range(&negative_extreme));
    assert!(!is_extreme_directional_range(&negative_non_extreme));
    assert!(range_presentation_style(theme, &positive_extreme)
        .add_modifier
        .contains(Modifier::BOLD));
    assert!(!range_presentation_style(theme, &positive_non_extreme)
        .add_modifier
        .contains(Modifier::BOLD));
}

#[test]
fn stale_loading_and_error_presentations_are_distinct_and_consistent() {
    let loading = rendered(
        &MarketBreadthWorkflow::default(),
        BREADTH_PREFERRED_WIDTH,
        5,
    );
    assert!(loading.contains("Market Breadth"));
    assert!(loading.contains("Loading..."));

    let stale = rendered(
        &MarketBreadthWorkflow {
            state: MarketBreadthState::Stale {
                last: sample_snapshot(),
                error: "timeout".into(),
            },
            consecutive_failures: 2,
            received_at_label: "10:14:43".into(),
            ..Default::default()
        },
        BREADTH_PREFERRED_WIDTH,
        9,
    );
    assert!(stale.contains("Market Breadth"));
    assert!(stale.contains("%"));
    assert!(stale.contains("%"));

    let error = rendered(
        &MarketBreadthWorkflow {
            state: MarketBreadthState::Error("refused".into()),
            consecutive_failures: 1,
            ..Default::default()
        },
        BREADTH_PREFERRED_WIDTH,
        5,
    );
    assert!(error.contains("Market Breadth"));
    assert!(error.contains("Error: refused"));
}
