use super::render_market_breadth::*;
use std::time::SystemTime;

use ratatui::{backend::TestBackend, Terminal};

use crate::{
    tui::{
        market_breadth::{calculate_percentages, MarketBreadthState, MarketBreadthWorkflow},
        theme::TuiTheme,
    },
    Market, MarketBreadthSnapshot, RiseFallDistributionType, RiseFallRange, Security,
};

fn test_theme() -> &'static TuiTheme {
    &crate::tui::theme::CLASSIC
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
fn bar_length_uses_share_of_total() {
    // 100 / 303 ≈ 33%, width=10 → floor(3.3) = 3
    assert_eq!(bar_length(100, 303, 10), 3);
    // The largest bucket is not normalized to full width.
    assert_eq!(bar_length(100, 303, 20), 6);
    // 303 / 303 = 100%, width=10 → 10
    assert_eq!(bar_length(303, 303, 10), 10);
    // 0 / 303 = 0%, width=10 → 0
    assert_eq!(bar_length(0, 303, 10), 0);
}

#[test]
fn bar_length_zero_total_no_panic() {
    assert_eq!(bar_length(42, 0, 10), 0);
}

#[test]
fn bar_length_50_percent_fills_half() {
    assert_eq!(bar_length(50, 100, 10), 5);
}

#[test]
fn bar_length_100_percent_fills_all() {
    assert_eq!(bar_length(100, 100, 10), 10);
}

#[test]
fn vertical_rows_one_per_bucket() {
    let snap = sample_snapshot();
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    let lines = build_breadth_lines(&snap, &pcts, theme, 40);
    assert_eq!(lines.len(), 5, "one row per bucket");
}

fn line_labels(lines: &[ratatui::text::Line<'_>]) -> Vec<String> {
    lines
        .iter()
        .map(|line| line.spans[0].content.trim().to_string())
        .collect()
}

#[test]
fn bucket_order_is_semantic_and_stable() {
    let snap = sample_snapshot();
    let original = snap.ranges.clone();
    let pcts = calculate_percentages(&snap);
    let lines = build_breadth_lines(&snap, &pcts, test_theme(), 40);
    assert_eq!(
        line_labels(&lines),
        vec![">+7%", "+5~+7%", "0%", "-7~-5%", "<-7%"]
    );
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
    assert_eq!(line_labels(&lines), vec![">+7%", "+3~+5%", "0%", "-3~0%"]);
    assert!(lines[0].spans[2].content.contains("40"));
    assert!(lines[0].spans[3].content.contains("40.0%"));
    assert_eq!(lines[0].spans[1].content.matches(BAR_CHAR).count(), 7);
    assert!(lines[3].spans[2].content.contains("10"));
    assert!(lines[3].spans[3].content.contains("10.0%"));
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
    assert_eq!(
        line_labels(&lines),
        vec!["Limit↑", ">+7%", "0%", "<-7%", "Limit↓", "?"]
    );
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
    // The reserved bar field contains no block characters for a zero count.
    let bar_span = &lines[0].spans[1];
    assert!(
        !bar_span.content.contains(BAR_CHAR),
        "zero-count bar should be empty"
    );
}

#[test]
fn count_displayed_accurately() {
    let snap = sample_snapshot();
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    let lines = build_breadth_lines(&snap, &pcts, theme, 40);
    let negative_infinity = lines
        .iter()
        .find(|line| line.spans[0].content.trim() == "<-7%")
        .unwrap();
    assert!(negative_infinity.spans[2].content.contains("42"));
}

#[test]
fn percentage_displayed_when_wide() {
    let snap = sample_snapshot();
    let pcts = calculate_percentages(&snap);
    let theme = test_theme();
    let lines = build_breadth_lines(&snap, &pcts, theme, 40);
    // Percentage span is index 3
    let pct_span = &lines[0].spans[3];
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
    let lines = build_breadth_lines(&snap, &pcts, theme, BREADTH_MIN_WIDTH);
    let pct_span = &lines[0].spans[3];
    assert!(
        pct_span.content.is_empty(),
        "percentage should hide at minimum width"
    );
    assert_eq!(lines[0].spans[0].content.trim(), ">+7%");
    assert!(lines[0].spans[2].content.contains("20"));
    assert!(!lines[0].spans[1].content.is_empty());
}

fn rendered(workflow: &MarketBreadthWorkflow, width: u16, height: u16) -> String {
    let backend = TestBackend::new(width, height);
    let mut terminal = Terminal::new(backend).expect("terminal");
    terminal
        .draw(|frame| {
            render_market_breadth_panel(frame, frame.area(), workflow, &crate::tui::theme::CLASSIC);
        })
        .expect("draw");
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect()
}

#[test]
fn render_buffer_contains_vertical_rows_local_title_and_exact_bar_lengths() {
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
    assert!(output.contains("Market Breadth · 10:14:43"));
    assert!(!output.contains("UTC"));
    assert!(!output.contains("Market time"));
    assert!(output.contains("-3~0%"));
    assert!(output.contains("0~+3%"));
    assert!(output.contains("██████████             50  50.0%"));
    assert!(output.contains("█████                  25  25.0%"));
    let positive = output.find("+3~+5%").unwrap();
    let neutral_positive = output.find("0~+3%").unwrap();
    let negative = output.find("-3~0%").unwrap();
    assert!(positive < neutral_positive && neutral_positive < negative);
}

#[test]
fn newer_snapshot_replaces_old_counts_bars_and_percentages() {
    let mut workflow = MarketBreadthWorkflow {
        state: MarketBreadthState::Ready(sample_snapshot()),
        received_at_label: "10:14:43".into(),
        ..Default::default()
    };
    let before = rendered(&workflow, BREADTH_PREFERRED_WIDTH, 9);
    assert!(before.contains("42"));
    assert!(before.contains("13.9%"));
    assert!(before.find(">+7%").unwrap() < before.find("<-7%").unwrap());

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
    assert!(after.contains("10:14:48"));
    assert!(after.contains(" 1   0.4%"));
    assert!(!after.contains("13.9%"));
    assert!(after.find(">+7%").unwrap() < after.find("<-7%").unwrap());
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
    assert!(output.contains(">+7%"));
}

#[test]
fn negative_zero_positive_colors_correct() {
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
    assert_eq!(range_color(theme, &neg), theme.negative);
    assert_eq!(range_color(theme, &zero), theme.neutral);
    assert_eq!(range_color(theme, &pos), theme.positive);
}
