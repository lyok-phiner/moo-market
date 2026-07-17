use crate::tui::theme::{BorderRole, StatusRole, TextRole};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    text::{Line, Span},
    widgets::{Block, Borders, Paragraph, Wrap},
    Frame,
};

use crate::{
    api::BasicQuote,
    tui::{
        app::App,
        formatter::{format_decimal_2, format_signed_decimal_2, format_signed_percent},
        model::StockDetailLoadState,
    },
};

pub(super) fn render_stock_detail_page(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let Some(state) = app.stock_detail_state() else {
        frame.render_widget(Paragraph::new("Stock Detail unavailable"), area);
        return;
    };
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(4),
            Constraint::Min(3),
            Constraint::Length(1),
        ])
        .split(area);
    render_stock_detail_header(frame, app, chunks[0]);
    match &state.load_state {
        StockDetailLoadState::Loading => frame.render_widget(
            Paragraph::new("Loading stock snapshot...")
                .style(app.theme().status_style(StatusRole::Pending))
                .block(Block::default().borders(Borders::ALL)),
            chunks[1],
        ),
        StockDetailLoadState::Loaded(result) => {
            if let Some(quote) = &result.quote {
                render_stock_detail_quote_summary(frame, app, chunks[1], quote);
            } else {
                frame.render_widget(
                    Paragraph::new("Stock snapshot returned no quote fields")
                        .style(app.theme().status_style(StatusRole::Pending))
                        .block(Block::default().borders(Borders::ALL)),
                    chunks[1],
                );
            }
        }
        StockDetailLoadState::Error(error) => frame.render_widget(
            Paragraph::new(format!("Stock snapshot unavailable: {error}"))
                .style(app.theme().status_style(StatusRole::Error))
                .wrap(Wrap { trim: true })
                .block(Block::default().borders(Borders::ALL)),
            chunks[1],
        ),
    }
    frame.render_widget(
        Paragraph::new("Esc/q Back").style(app.theme().text_style(TextRole::Secondary)),
        chunks[2],
    );
}

fn render_stock_detail_header(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let state = app.stock_detail_state().expect("stock detail state");
    let name = if state.display_name.trim().is_empty() {
        "-"
    } else {
        &state.display_name
    };
    let text = vec![
        Line::from(Span::styled(name, app.theme().text_style(TextRole::Title))),
        Line::from(Span::styled(
            &state.display_symbol,
            app.theme().text_style(TextRole::Symbol),
        )),
    ];
    frame.render_widget(
        Paragraph::new(text).block(
            Block::default()
                .title(Line::from("Stock Detail").style(app.theme().text_style(TextRole::Title)))
                .borders(Borders::ALL)
                .border_style(app.theme().border_style(BorderRole::Focused)),
        ),
        area,
    );
}

fn render_stock_detail_quote_summary(
    frame: &mut Frame<'_>,
    app: &App,
    area: Rect,
    quote: &BasicQuote,
) {
    let change = quote.cur_price - quote.last_close_price;
    let change_pct = (quote.last_close_price > 0.0)
        .then(|| change / quote.last_close_price * 100.0)
        .filter(|value| value.is_finite());
    let price_line = Line::from(vec![
        Span::raw("Last "),
        Span::styled(
            format_decimal_2(quote.cur_price),
            app.theme().change_style(Some(change)),
        ),
        Span::raw("   Change "),
        Span::styled(
            format_signed_decimal_2(change),
            app.theme().change_style(Some(change)),
        ),
        Span::raw("   Change % "),
        Span::styled(
            change_pct.map_or_else(|| "-".into(), format_signed_percent),
            app.theme().change_style(change_pct),
        ),
    ]);
    let stats = render_stock_detail_session_stats(quote);
    frame.render_widget(
        Paragraph::new(vec![price_line, Line::from(stats.0), Line::from(stats.1)])
            .wrap(Wrap { trim: true })
            .block(
                Block::default()
                    .title(Line::from("Snapshot").style(app.theme().text_style(TextRole::Title)))
                    .borders(Borders::ALL)
                    .border_style(app.theme().border_style(BorderRole::Normal)),
            ),
        area,
    );
}

fn render_stock_detail_session_stats(quote: &BasicQuote) -> (String, String) {
    (
        format!(
            "Open {}   High {}   Low {}   Prev Close {}",
            format_decimal_2(quote.open_price),
            format_decimal_2(quote.high_price),
            format_decimal_2(quote.low_price),
            format_decimal_2(quote.last_close_price),
        ),
        format!(
            "Volume {}   Turnover {}   Last Updated {}",
            format_integer(quote.volume),
            format_decimal_2(quote.turnover),
            quote.update_time.as_deref().unwrap_or("-"),
        ),
    )
}

fn format_integer(value: i64) -> String {
    if value >= 0 {
        value.to_string()
    } else {
        "-".into()
    }
}
