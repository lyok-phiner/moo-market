use ratatui::{
    layout::Constraint,
    widgets::{Cell, Row, Table},
    Frame,
};

use crate::tui::model::MainPanelFocus;
use crate::tui::presentation::list_row::MarketListRow;
use crate::tui::presentation::selection::MARKER_WIDTH;
use crate::tui::theme::{BorderRole, StatusRole, TextRole};
use crate::tui::{
    app::App,
    components::{panel_block, table_header},
    formatter::format_signed_percent,
};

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
            "Loading ETF group"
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
        let message = "No ETF quote data";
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
        let row_style = ratatui::style::Style::default();
        let line = MarketListRow {
            selected: selected == Some(index),
            focused,
            symbol: entry.symbol.as_str(),
            last_price: None,
            change_text: Some(Box::leak(change_percent.into_boxed_str())),
            flash_direction: None,
        }
        .line(app.theme());
        Row::new(vec![Cell::from(line)]).style(row_style)
    });
    let header = table_header(app.theme(), ["", "Sym", "Chg%"]);
    frame.render_widget(
        Table::new(table_rows, [Constraint::Min(MARKER_WIDTH as u16 + 10)]).header(header),
        inner,
    );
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
        assert!(!source.contains("active_rank_movement_for"));

        assert!(!source.contains("Unchanged"));
        assert!(!source.contains("movement.indicator"));
    }
}
