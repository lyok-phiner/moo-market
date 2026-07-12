use super::{rs_braille::BrailleCell, CellQuality, RelativeStrengthCell};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsChartRole {
    Positive,
    Negative,
    Axis,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RsBrailleRenderCell {
    pub ch: char,
    pub role: RsChartRole,
}

#[derive(Debug, Clone)]
pub struct RsAreaChartModel {
    pub rows: Vec<Vec<RsBrailleRenderCell>>,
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
    let dot_columns = width_chars.saturating_mul(2);
    let highest = cells
        .iter()
        .enumerate()
        .rev()
        .find_map(|(i, c)| c.as_ref().map(|_| i));
    let end = highest.unwrap_or(0);
    let start = end.saturating_add(1).saturating_sub(dot_columns);
    let total_dot_rows = height_chars.saturating_mul(4).max(8);
    let half = total_dot_rows / 2;
    let zero_dot = half;
    let mut roles = vec![vec![None; dot_columns]; total_dot_rows];
    #[allow(clippy::needless_range_loop)]
    for column in 0..dot_columns {
        roles[zero_dot][column] = Some(RsChartRole::Axis);
        let minute = start + column;
        let Some(cell) = cells.get(minute).and_then(Option::as_ref) else {
            continue;
        };
        if cell.quality != CellQuality::Complete {
            continue;
        }
        let Some(value) = cell.value_pp.filter(|v| v.is_finite()) else {
            continue;
        };
        let dots = ((value.abs().min(scale_pp) / scale_pp) * (half.saturating_sub(1)) as f64)
            .round() as usize;
        if value > 0.0 {
            for offset in 1..=dots {
                roles[zero_dot - offset][column] = Some(RsChartRole::Positive);
            }
        } else if value < 0.0 {
            for offset in 1..=dots {
                roles[zero_dot + offset][column] = Some(RsChartRole::Negative);
            }
        }
    }
    let rows = (0..height_chars)
        .map(|char_row| {
            (0..width_chars)
                .map(|char_col| encode_cell(&roles, char_row, char_col))
                .collect()
        })
        .collect();
    let latest_value_pp = highest.and_then(|i| cells[i].as_ref()?.value_pp);
    RsAreaChartModel {
        rows,
        scale_pp,
        zero_axis_row: zero_dot / 4,
        latest_value_pp,
        visible_start_minute: highest.map(|_| start as u16),
        visible_end_minute: highest.map(|_| end as u16),
        overflow_positive: latest_value_pp.is_some_and(|v| v > scale_pp),
        overflow_negative: latest_value_pp.is_some_and(|v| v < -scale_pp),
    }
}

fn encode_cell(
    roles: &[Vec<Option<RsChartRole>>],
    char_row: usize,
    char_col: usize,
) -> RsBrailleRenderCell {
    let mut cell = BrailleCell::default();
    let mut role = RsChartRole::Axis;
    for dot_row in 0..4 {
        for right in [false, true] {
            let row = char_row * 4 + dot_row;
            let col = char_col * 2 + usize::from(right);
            if let Some(value) = roles[row][col] {
                cell.set(right, dot_row);
                if value != RsChartRole::Axis {
                    role = value;
                }
            }
        }
    }
    RsBrailleRenderCell {
        ch: cell.to_char(),
        role,
    }
}

#[cfg(test)]
#[path = "rs_chart_tests.rs"]
mod tests;
