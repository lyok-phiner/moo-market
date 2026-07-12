use super::{rs_braille::BrailleCell, CellQuality, RelativeStrengthCell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsAreaSemanticRole {
    Positive,
    Negative,
    AxisOnly,
    Empty,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsMinuteRenderCell {
    pub minute_index: u16,
    pub braille: char,
    pub role: RsAreaSemanticRole,
    pub has_zero_axis: bool,
}

#[derive(Debug, Clone)]
pub struct RsAreaChartModel {
    pub rows: Vec<Vec<RsMinuteRenderCell>>,
    pub scale_pp: f64,
    pub zero_axis_row: usize,
    pub latest_value_pp: Option<f64>,
    pub visible_start_minute: Option<u16>,
    pub visible_end_minute: Option<u16>,
    pub overflow_positive: bool,
    pub overflow_negative: bool,
}

pub fn build_chart(
    cells: &[Option<RelativeStrengthCell>; 390],
    width_chars: usize,
    height_chars: usize,
    scale_pp: f64,
) -> RsAreaChartModel {
    let visible_capacity = width_chars;
    let highest = cells.iter().rposition(Option::is_some);
    let end = highest.unwrap_or(0);
    let start = end.saturating_add(1).saturating_sub(visible_capacity);
    let total_dot_rows = height_chars.saturating_mul(4).max(8);
    let half = total_dot_rows / 2;
    let zero_dot = half;
    let mut columns = vec![vec![RsAreaSemanticRole::Empty; total_dot_rows]; visible_capacity];
    for (column, roles) in columns.iter_mut().enumerate() {
        roles[zero_dot] = RsAreaSemanticRole::AxisOnly;
        let minute = start + column;
        let Some(cell) = cells.get(minute).and_then(Option::as_ref) else {
            continue;
        };
        if cell.quality != CellQuality::Complete {
            continue;
        }
        let Some(value) = cell.value_pp.filter(|value| value.is_finite()) else {
            continue;
        };
        let dots = ((value.abs().min(scale_pp) / scale_pp) * (half.saturating_sub(1)) as f64)
            .round() as usize;
        let role = if value > 0.0 {
            RsAreaSemanticRole::Positive
        } else if value < 0.0 {
            RsAreaSemanticRole::Negative
        } else {
            RsAreaSemanticRole::AxisOnly
        };
        if value > 0.0 {
            for offset in 1..=dots {
                roles[zero_dot - offset] = role;
            }
        }
        if value < 0.0 {
            for offset in 1..=dots {
                roles[zero_dot + offset] = role;
            }
        }
        if value != 0.0 {
            roles[zero_dot] = role;
        }
    }
    let rows = (0..height_chars)
        .map(|char_row| {
            columns
                .iter()
                .enumerate()
                .map(|(column, roles)| {
                    encode_minute_cell((start + column) as u16, roles, char_row, zero_dot)
                })
                .collect()
        })
        .collect();
    let latest_value_pp = highest.and_then(|index| cells[index].as_ref()?.value_pp);
    RsAreaChartModel {
        rows,
        scale_pp,
        zero_axis_row: zero_dot / 4,
        latest_value_pp,
        visible_start_minute: highest.map(|_| start as u16),
        visible_end_minute: highest.map(|_| end as u16),
        overflow_positive: latest_value_pp.is_some_and(|value| value > scale_pp),
        overflow_negative: latest_value_pp.is_some_and(|value| value < -scale_pp),
    }
}

fn encode_minute_cell(
    minute_index: u16,
    roles: &[RsAreaSemanticRole],
    char_row: usize,
    zero_dot: usize,
) -> RsMinuteRenderCell {
    let mut braille = BrailleCell::default();
    let mut role = RsAreaSemanticRole::Empty;
    for dot_row in 0..4 {
        let absolute_row = char_row * 4 + dot_row;
        let dot_role = roles[absolute_row];
        if dot_role != RsAreaSemanticRole::Empty {
            braille.set_minute_dot(dot_row);
            if dot_role != RsAreaSemanticRole::AxisOnly {
                role = dot_role;
            } else if role == RsAreaSemanticRole::Empty {
                role = RsAreaSemanticRole::AxisOnly;
            }
        }
    }
    RsMinuteRenderCell {
        minute_index,
        braille: braille.to_char(),
        role,
        has_zero_axis: zero_dot / 4 == char_row,
    }
}

#[cfg(test)]
#[path = "rs_chart_tests.rs"]
mod tests;
