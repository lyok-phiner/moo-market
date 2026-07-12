use super::*;
use crate::tui::relative_strength::{SessionMinute, TradingDate};

fn cell(minute: u16, value: Option<f64>) -> RelativeStrengthCell {
    RelativeStrengthCell {
        minute: SessionMinute {
            trading_date: TradingDate {
                year: 2026,
                month: 7,
                day: 12,
            },
            minute_index: minute,
        },
        value_pp: value,
        quality: CellQuality::Complete,
    }
}
fn series(values: &[(u16, Option<f64>)]) -> [Option<RelativeStrengthCell>; 390] {
    let mut cells = std::array::from_fn(|_| None);
    for (minute, value) in values {
        cells[*minute as usize] = Some(cell(*minute, *value));
    }
    cells
}

#[test]
fn two_minutes_share_one_braille_character() {
    let model = build_chart(&series(&[(0, Some(1.0)), (1, Some(1.0))]), 1, 3, 1.0);
    assert_eq!(model.visible_start_minute, Some(0));
    assert_eq!(model.visible_end_minute, Some(1));
    assert!(model.rows.iter().any(|row| row[0].ch != '⠀'));
}

#[test]
fn missing_minute_keeps_empty_dot_column() {
    let model = build_chart(&series(&[(0, Some(1.0)), (2, Some(1.0))]), 2, 3, 1.0);
    assert_eq!(model.visible_end_minute, Some(2));
    // Minute 1 is the right column of the first character and has only the axis dot.
    assert!(model.rows.iter().any(|row| row[0].ch != '⠀'));
}

#[test]
fn narrow_width_keeps_latest_minutes() {
    let model = build_chart(&series(&[(0, Some(1.0)), (10, Some(-1.0))]), 2, 3, 1.0);
    assert_eq!(model.visible_start_minute, Some(7));
    assert_eq!(model.visible_end_minute, Some(10));
}

#[test]
fn zero_axis_is_always_visible_and_zero_has_no_area() {
    let model = build_chart(&series(&[(0, Some(0.0))]), 2, 3, 1.0);
    assert!(model.rows[model.zero_axis_row]
        .iter()
        .all(|cell| cell.ch != '⠀'));
    assert!(model
        .rows
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != model.zero_axis_row)
        .all(|(_, row)| row.iter().all(|cell| cell.ch == '⠀')));
}

#[test]
fn positive_and_negative_fill_opposite_sides() {
    let model = build_chart(&series(&[(0, Some(1.0)), (1, Some(-1.0))]), 1, 4, 1.0);
    assert!(model.rows[..model.zero_axis_row]
        .iter()
        .flatten()
        .any(|c| c.role == RsChartRole::Positive));
    assert!(model.rows[model.zero_axis_row + 1..]
        .iter()
        .flatten()
        .any(|c| c.role == RsChartRole::Negative));
}

#[test]
fn invalid_values_do_not_render_area() {
    let model = build_chart(
        &series(&[(0, Some(f64::NAN)), (1, Some(f64::INFINITY))]),
        1,
        3,
        1.0,
    );
    assert!(model
        .rows
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != model.zero_axis_row)
        .all(|(_, row)| row.iter().all(|cell| cell.ch == '⠀')));
}

#[test]
fn overflow_flags_both_directions() {
    assert!(build_chart(&series(&[(0, Some(2.0))]), 1, 3, 1.0).overflow_positive);
    assert!(build_chart(&series(&[(0, Some(-2.0))]), 1, 3, 1.0).overflow_negative);
}
