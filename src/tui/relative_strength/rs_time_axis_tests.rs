use super::*;

fn texts(model: &RsTimeAxisModel) -> Vec<&str> {
    model
        .labels
        .iter()
        .map(|label| label.text.as_str())
        .collect()
}

#[test]
fn very_narrow_width_uses_start_and_end() {
    let model = build_time_axis(300, 329, 29);
    assert_eq!(texts(&model), vec!["14:30", "14:59"]);
}

#[test]
fn medium_width_uses_start_mid_end() {
    let model = build_time_axis(200, 259, 60);
    assert_eq!(model.labels.len(), 3);
    assert_eq!(texts(&model), vec!["12:50", "13:19", "13:49"]);
}

#[test]
fn wide_width_uses_five_anchors() {
    let model = build_time_axis(100, 199, 100);
    assert_eq!(model.labels.len(), 5);
    assert_eq!(
        texts(&model),
        vec!["11:10", "11:34", "11:59", "12:24", "12:49"]
    );
}

#[test]
fn full_session_uses_semantic_time_anchors() {
    let model = build_time_axis(0, 389, 390);
    assert_eq!(texts(&model), vec!["09:30", "11:30", "13:30", "15:59"]);
}

#[test]
fn labels_stay_in_bounds_and_do_not_overlap() {
    for width in 6..120 {
        let model = build_time_axis(270, 389, width);
        for label in &model.labels {
            assert!(label.x + label.text.len() <= width);
        }
        for pair in model.labels.windows(2) {
            assert!(pair[0].x + pair[0].text.len() <= pair[1].x);
        }
    }
}

#[test]
fn start_end_and_midpoint_have_priority_over_quarters() {
    let model = build_time_axis(0, 100, 31);
    let labels = texts(&model);
    assert!(labels.contains(&"09:30"));
    assert!(labels.contains(&"10:20"));
    assert!(labels.contains(&"11:10"));
}

#[test]
fn end_label_is_current() {
    let model = build_time_axis(300, 389, 100);
    assert_eq!(model.labels.last().unwrap().role, RsTimeLabelRole::Current);
}

#[test]
fn time_conversion_boundaries_and_invalid() {
    assert_eq!(regular_session_minute_to_time(0), Some((9, 30)));
    assert_eq!(regular_session_minute_to_time(389), Some((15, 59)));
    assert_eq!(regular_session_minute_to_time(390), None);
}
