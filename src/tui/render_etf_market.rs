use ratatui::{
    layout::Constraint,
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::tui::theme::{BorderRole, StatusRole, TextRole};
use crate::tui::{app::App, formatter::format_signed_percent};

pub(super) fn render_etf_market_panel(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let state = &app.etf_market;
    let total_etf = state.members.len();
    if total_etf == 0 {
        let block = Block::default()
            .title("ETF Benchmark (loading...)")
            .borders(Borders::ALL)
            .border_style(app.theme().border_style(BorderRole::Normal));
        frame.render_widget(
            ratatui::widgets::Paragraph::new("Loading ETF group...")
                .style(app.theme().status_style(StatusRole::Pending))
                .block(block),
            area,
        );
        return;
    }
    let title = format!("ETF Benchmark ({total_etf})");
    let block = Block::default()
        .title(ratatui::text::Line::from(title).style(app.theme().text_style(TextRole::Title)))
        .borders(Borders::ALL)
        .border_style(app.theme().border_style(BorderRole::Normal));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let rows = state.unified();
    if rows.is_empty() {
        frame.render_widget(
            ratatui::widgets::Paragraph::new("No ETF quote data")
                .style(app.theme().text_style(TextRole::Secondary)),
            inner,
        );
        return;
    }

    let visible = inner.height.saturating_sub(1) as usize;
    let table_rows = rows.iter().take(visible).map(|entry| {
        let change_percent = format_signed_percent(entry.change_rate_f64);
        Row::new(vec![
            Cell::from(entry.symbol.as_str()).style(app.theme().text_style(TextRole::Symbol)),
            Cell::from(change_percent).style(app.theme().change_style(Some(entry.change_rate_f64))),
        ])
    });
    let header = Row::new(vec!["Sym", "Chg%"]).style(app.theme().text_style(TextRole::Header));
    frame.render_widget(
        Table::new(table_rows, [Constraint::Length(10), Constraint::Length(10)]).header(header),
        inner,
    );
}
