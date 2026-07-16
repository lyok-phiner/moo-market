use ratatui::{
    layout::{Constraint, Layout},
    style::{Modifier, Style},
    widgets::{Block, Borders, Cell, Row, Table},
    Frame,
};

use crate::tui::app::App;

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
            .title("ETF Gainers/Losers (loading...)")
            .borders(Borders::ALL)
            .border_style(app.theme().border_style());
        frame.render_widget(
            ratatui::widgets::Paragraph::new("Loading ETF group...")
                .style(app.theme().pending_style())
                .block(block),
            area,
        );
        return;
    }
    let title = format!("ETF Gainers/Losers ({total_etf})");
    let block = Block::default()
        .title(ratatui::text::Line::from(title).style(app.theme().title_style()))
        .borders(Borders::ALL)
        .border_style(app.theme().border_style());
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let gainers = state.gainers();
    let losers = state.losers();

    if gainers.is_empty() && losers.is_empty() {
        frame.render_widget(
            ratatui::widgets::Paragraph::new("No ETF data available")
                .style(app.theme().secondary_text_style()),
            inner,
        );
        return;
    }

    let section_rows = inner.height.saturating_sub(1) as usize;
    let half = (section_rows / 2).max(2);

    if !gainers.is_empty() && !losers.is_empty() {
        let gh = half.min(gainers.len().max(1));
        let lh = half.min(losers.len().max(1));
        let chunks = Layout::default()
            .direction(ratatui::layout::Direction::Vertical)
            .constraints([Constraint::Length(gh as u16), Constraint::Length(lh as u16)])
            .split(inner);
        render_etf_rows(frame, app, chunks[0], &gainers, "ETF Gainers");
        render_etf_rows(frame, app, chunks[1], &losers, "ETF Losers");
    } else if !gainers.is_empty() {
        render_etf_rows(frame, app, inner, &gainers, "ETF Gainers");
    } else {
        render_etf_rows(frame, app, inner, &losers, "ETF Losers");
    }
}

fn render_etf_rows(
    frame: &mut Frame<'_>,
    app: &App,
    area: ratatui::layout::Rect,
    rows: &[crate::tui::etf_market::EtfMarketRow],
    _title: &str,
) {
    let visible = area.height.saturating_sub(1) as usize;
    let table_rows = rows.iter().take(visible).map(|entry| {
        Row::new(vec![
            Cell::from(entry.symbol.as_str()).style(app.theme().symbol_style()),
            Cell::from(entry.name.as_str()).style(app.theme().primary_text_style()),
            Cell::from(entry.last_price.as_str()).style(app.theme().primary_text_style()),
            Cell::from(entry.change_rate.as_str())
                .style(app.theme().change_style(Some(entry.change_rate_f64))),
        ])
    });
    let header = Row::new(vec!["Sym", "Name", "Last", "Chg%"])
        .style(Style::default().add_modifier(Modifier::BOLD));
    frame.render_widget(
        Table::new(
            table_rows,
            [
                Constraint::Length(10),
                Constraint::Min(5),
                Constraint::Length(10),
                Constraint::Length(10),
            ],
        )
        .header(header),
        area,
    );
}
