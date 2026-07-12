use super::time::{regular_session_minute_to_time, LAST_SESSION_MINUTE_INDEX};

pub const MEDIUM_TIME_AXIS_WIDTH: usize = 30;
pub const WIDE_TIME_AXIS_WIDTH: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsTimeLabelRole {
    Normal,
    Current,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsTimeLabel {
    pub x: usize,
    pub text: String,
    pub role: RsTimeLabelRole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsTimeAxisModel {
    pub labels: Vec<RsTimeLabel>,
    pub width: usize,
}

pub fn build_time_axis(start: u16, end: u16, width: usize) -> RsTimeAxisModel {
    if width == 0 || start > end {
        return RsTimeAxisModel {
            labels: Vec::new(),
            width,
        };
    }
    let candidates = anchor_minutes(start, end, width);
    let mut accepted = Vec::new();
    for minute in priority_order(&candidates) {
        let text = format_minute(minute, width);
        let center = minute_to_x(minute, start, end, width);
        let x = center
            .saturating_sub(text.len() / 2)
            .min(width.saturating_sub(text.len()));
        let role = if minute == end {
            RsTimeLabelRole::Current
        } else {
            RsTimeLabelRole::Normal
        };
        let label = RsTimeLabel { x, text, role };
        if accepted
            .iter()
            .all(|existing: &RsTimeLabel| !overlaps(existing, &label))
        {
            accepted.push(label);
        }
    }
    accepted.sort_by_key(|label| label.x);
    RsTimeAxisModel {
        labels: accepted,
        width,
    }
}

fn anchor_minutes(start: u16, end: u16, width: usize) -> Vec<u16> {
    if start == 0 && end == LAST_SESSION_MINUTE_INDEX && width >= WIDE_TIME_AXIS_WIDTH {
        return vec![0, 120, 240, LAST_SESSION_MINUTE_INDEX];
    }
    let count = if width < MEDIUM_TIME_AXIS_WIDTH {
        2
    } else if width < WIDE_TIME_AXIS_WIDTH {
        3
    } else {
        5
    };
    (0..count)
        .map(|index| start + ((u32::from(end - start) * index as u32) / (count - 1) as u32) as u16)
        .collect()
}

fn priority_order(anchors: &[u16]) -> Vec<u16> {
    if anchors.len() <= 2 {
        return anchors.to_vec();
    }
    let mut result = vec![anchors[0], *anchors.last().unwrap()];
    let middle = anchors.len() / 2;
    result.push(anchors[middle]);
    for (index, anchor) in anchors.iter().enumerate().skip(1).take(anchors.len() - 2) {
        if index != middle {
            result.push(*anchor);
        }
    }
    result
}

fn minute_to_x(minute: u16, start: u16, end: u16, width: usize) -> usize {
    if width <= 1 || start == end {
        return 0;
    }
    ((usize::from(minute - start) * (width - 1)) / usize::from(end - start)).min(width - 1)
}

fn format_minute(index: u16, width: usize) -> String {
    let (hour, minute) = regular_session_minute_to_time(index).unwrap_or((0, 0));
    if width < 12 {
        format!("{hour}:{minute:02}")
    } else {
        format!("{hour:02}:{minute:02}")
    }
}

fn overlaps(a: &RsTimeLabel, b: &RsTimeLabel) -> bool {
    let a_end = a.x + a.text.len();
    let b_end = b.x + b.text.len();
    a.x < b_end && b.x < a_end
}

#[cfg(test)]
#[path = "rs_time_axis_tests.rs"]
mod tests;
