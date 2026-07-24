use ratatui::{
    layout::Constraint,
    text::{Line, Span},
    widgets::{Cell, Row, Table},
    Frame,
};

use crate::tui::etf_market::RankDirection;
use crate::tui::model::MainPanelFocus;
use crate::tui::theme::{BorderRole, SelectionRole, StatusRole, TextRole};
use crate::tui::{
    app::App,
    components::{panel_block, table_header},
    formatter::format_signed_percent,
};

use super::render_helpers::{format_selection_marker, SELECTION_MARKER_WIDTH};

pub(super) fn render_etf_market_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let state = &app.etf_market;
    let focused = app.main_panel_focus() == MainPanelFocus::EtfBenchmark;
    let total_etf = state.members.len();
    if total_etf == 0 {
        let block = panel_block(
            app.theme(),
            etf_title("ETF Benchmark (loading...)", focused, false),
            if focused {
                BorderRole::Focused
            } else {
                BorderRole::Normal
            },
        );
        let message = if focused {
            "Loading ETF group · Tab→Top30"
        } else {
            "Loading ETF group..."
        };
        frame.render_widget(
            ratatui::widgets::Paragraph::new(message)
                .style(app.theme().status_style(StatusRole::Pending))
                .block(block),
            area,
        );
        return;
    }
    let title = format!("ETF Benchmark ({total_etf})");
    let now = std::time::Instant::now();
    let block = panel_block(
        app.theme(),
        etf_title(title, focused, true),
        if focused {
            BorderRole::Focused
        } else {
            BorderRole::Normal
        },
    );
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = state.unified();
    if rows.is_empty() {
        let message = if focused {
            "No ETF quote data · Tab→Top30"
        } else {
            "No ETF quote data"
        };
        frame.render_widget(
            ratatui::widgets::Paragraph::new(message)
                .style(app.theme().text_style(TextRole::Secondary)),
            inner,
        );
        return;
    }

    let visible = inner.height.saturating_sub(1) as usize;
    let selected = state.selected_index_for_len(rows.len());
    let table_rows = rows.iter().take(visible).enumerate().map(|(index, entry)| {
        let change_percent = format_signed_percent(entry.change_rate_f64);
        let selected_and_focused = focused && selected == Some(index);
        let row_style = ratatui::style::Style::default();
        Row::new(vec![
            Cell::from(format_selection_marker(selected_and_focused))
                .style(app.theme().selection_style(SelectionRole::Marker)),
            Cell::from(etf_symbol_line(
                app,
                entry.symbol.as_str(),
                state.active_rank_movement_for(&entry.security, now),
            ))
            .style(app.theme().text_style(TextRole::Symbol)),
            Cell::from(change_percent).style(app.theme().change_style(Some(entry.change_rate_f64))),
        ])
        .style(row_style)
    });
    let header = table_header(app.theme(), ["", "Sym", "Chg%"]);
    frame.render_widget(
        Table::new(
            table_rows,
            [
                Constraint::Length(SELECTION_MARKER_WIDTH as u16),
                Constraint::Min(10),
                Constraint::Length(10),
            ],
        )
        .header(header),
        inner,
    );
}

fn etf_symbol_line<'a>(
    app: &'a App,
    symbol: &'a str,
    rank_movement: Option<(RankDirection, i32)>,
) -> Line<'a> {
    let mut spans = vec![Span::raw(symbol.to_string())];
    if let Some((direction, movement)) = rank_movement {
        let role = match direction {
            RankDirection::Up => StatusRole::Positive,
            RankDirection::Down => StatusRole::Negative,
        };
        spans.push(Span::raw(" "));
        spans.push(Span::styled(
            format!("{} {:+}", direction.indicator(), movement),
            app.theme().status_style(role),
        ));
    }
    Line::from(spans)
}

fn etf_title(base: impl Into<String>, focused: bool, rows_available: bool) -> String {
    let mut title = base.into();
    if focused && rows_available {
        title.push_str(" · Focus ↑/↓");
    } else if focused {
        title.push_str(" · Focus");
    }
    title
}

#[cfg(test)]
mod tests {
    #[test]
    fn renderer_uses_only_identity_keyed_rank_movement_state() {
        let source = include_str!("render_etf_market.rs")
            .split("#[cfg(test)]")
            .next()
            .unwrap();
        assert!(source.contains("active_rank_movement_for(&entry.security, now)"));
        assert!(!source.contains("period_rank::RankMovement"));
        assert!(!source.contains("Unchanged"));
        assert!(!source.contains("movement.indicator"));
    }
}
