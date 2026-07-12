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
fn roles_for_minute(model: &RsAreaChartModel, column: usize) -> Vec<RsAreaSemanticRole> {
    model.rows.iter().map(|row| row[column].role).collect()
}

#[test]
fn one_minute_maps_to_one_braille_character() {
    let model = build_chart(&series(&[(0, Some(1.0))]), 1, 3, 1.0);
    assert_eq!(model.rows[0].len(), 1);
    assert!(model.rows.iter().any(|row| row[0].braille != '⠀'));
}

#[test]
fn two_minutes_map_to_two_braille_characters() {
    let model = build_chart(&series(&[(0, Some(1.0)), (1, Some(-1.0))]), 2, 4, 1.0);
    assert!(model.rows.iter().all(|row| row.len() == 2));
    assert_eq!(model.rows[0][0].minute_index, 0);
    assert_eq!(model.rows[0][1].minute_index, 1);
}

#[test]
fn alternating_sign_sequence_has_no_style_conflict() {
    let model = build_chart(
        &series(&[
            (0, Some(1.0)),
            (1, Some(-1.0)),
            (2, Some(0.5)),
            (3, Some(-0.5)),
        ]),
        4,
        4,
        1.0,
    );
    for column in [0, 2] {
        assert!(roles_for_minute(&model, column).contains(&RsAreaSemanticRole::Positive));
        assert!(!roles_for_minute(&model, column).contains(&RsAreaSemanticRole::Negative));
    }
    for column in [1, 3] {
        assert!(roles_for_minute(&model, column).contains(&RsAreaSemanticRole::Negative));
        assert!(!roles_for_minute(&model, column).contains(&RsAreaSemanticRole::Positive));
    }
}

#[test]
fn missing_minute_preserves_axis_geometry() {
    let model = build_chart(&series(&[(0, Some(1.0)), (2, Some(1.0))]), 3, 3, 1.0);
    assert_eq!(
        model.rows[model.zero_axis_row][1].role,
        RsAreaSemanticRole::AxisOnly
    );
    assert!(model.rows[model.zero_axis_row][1].has_zero_axis);
}

#[test]
fn width_equals_visible_minute_capacity() {
    let model = build_chart(&series(&[(0, Some(1.0)), (10, Some(-1.0))]), 4, 3, 1.0);
    assert_eq!(model.visible_start_minute, Some(7));
    assert_eq!(model.visible_end_minute, Some(10));
    assert!(model.rows.iter().all(|row| row.len() == 4));
}

#[test]
fn common_widths_keep_exact_latest_windows() {
    let data = series(&[(0, Some(1.0)), (389, Some(-1.0))]);
    assert_eq!(
        build_chart(&data, 100, 3, 1.0).visible_start_minute,
        Some(290)
    );
    assert_eq!(
        build_chart(&data, 195, 3, 1.0).visible_start_minute,
        Some(195)
    );
    assert_eq!(
        build_chart(&data, 390, 3, 1.0).visible_start_minute,
        Some(0)
    );
}

#[test]
fn zero_axis_is_visible_for_zero_positive_and_negative_cells() {
    let model = build_chart(
        &series(&[(0, Some(0.0)), (1, Some(1.0)), (2, Some(-1.0))]),
        3,
        4,
        1.0,
    );
    assert!(model.rows[model.zero_axis_row]
        .iter()
        .all(|cell| cell.has_zero_axis && cell.braille != '⠀'));
    assert_eq!(
        model.rows[model.zero_axis_row][0].role,
        RsAreaSemanticRole::AxisOnly
    );
    assert_eq!(
        model.rows[model.zero_axis_row][1].role,
        RsAreaSemanticRole::Positive
    );
    assert_eq!(
        model.rows[model.zero_axis_row][2].role,
        RsAreaSemanticRole::Negative
    );
}

#[test]
fn invalid_values_do_not_render_area() {
    let model = build_chart(
        &series(&[(0, Some(f64::NAN)), (1, Some(f64::INFINITY))]),
        2,
        3,
        1.0,
    );
    assert!(model
        .rows
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != model.zero_axis_row)
        .all(|(_, row)| row.iter().all(|cell| cell.braille == '⠀')));
}

#[test]
fn overflow_flags_both_directions() {
    assert!(build_chart(&series(&[(0, Some(2.0))]), 1, 3, 1.0).overflow_positive);
    assert!(build_chart(&series(&[(0, Some(-2.0))]), 1, 3, 1.0).overflow_negative);
}
