use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
    Frame,
};

use super::{
    app::{App, ScreenState},
    model::SelectedSymbolDetail,
};

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let header_height = if app.picker_open() { 5 } else { 3 };
    let mut constraints = vec![
        Constraint::Length(header_height),
        Constraint::Min(8),
        Constraint::Length(1),
    ];
    if app.show_status() {
        constraints.insert(1, Constraint::Length(3));
    }

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(frame.area());

    let mut header_text = format!(
        "moo-tui  socket={}  group={}  q quit  r reload  s status  g group picker  ↑/↓ select",
        app.socket_path(),
        app.current_group_label(),
    );
    if app.picker_open() {
        if let Some(picker) = app.picker_state() {
            header_text.push_str("\n\nGroup picker:\n");
            if let Some(err) = &picker.last_error {
                header_text.push_str(&format!("Group list unavailable: {err}\n"));
            }
            for (i, item) in picker.items.iter().enumerate() {
                let prefix = if i == picker.selected_index {
                    "> "
                } else {
                    "  "
                };
                header_text.push_str(&format!("{}{}\n", prefix, item.label));
            }
            header_text.push_str("Enter apply  Esc cancel  ↑/↓ navigate");
        }
    } else if let Some(picker) = app.picker_state() {
        if let Some(err) = &picker.last_error {
            header_text.push_str(&format!(" | groups: {err}"));
        }
    }
    let header = Paragraph::new(header_text)
        .wrap(Wrap { trim: true })
        .block(Block::default().title("Header").borders(Borders::ALL));
    frame.render_widget(header, chunks[0]);

    let mut content_index = 1;
    if app.show_status() {
        let status_text = match app.state() {
            ScreenState::Loaded { model, last_error } => {
                let mut text = format!(
                    "{} | group={} | subscriptions={} | subscribers={} | startup={} | last_refresh={} | socket={}",
                    model.status.connection,
                    app.current_group_label(),
                    model.status.subscription_count,
                    model.status.subscriber_count,
                    model.status.startup_feed,
                    model.status.last_refresh,
                    app.socket_path(),
                );
                if let Some(error) = last_error {
                    text.push_str(&format!(" | reload_error={error}"));
                }
                if let Some(picker) = app.picker_state() {
                    if let Some(err) = &picker.last_error {
                        text.push_str(&format!(" | groups_error={err}"));
                    }
                }
                text
            }
            ScreenState::Loading => "Loading daemon status...".to_string(),
            ScreenState::Error { message } => format!("Disconnected | {message}"),
        };
        let status = Paragraph::new(status_text)
            .block(Block::default().title("Status").borders(Borders::ALL));
        frame.render_widget(status, chunks[1]);
        content_index = 2;
    }

    match app.state() {
        ScreenState::Loading => {
            let loading = Paragraph::new("Loading watchlist data...")
                .block(Block::default().title("Watchlist").borders(Borders::ALL));
            frame.render_widget(loading, chunks[content_index]);
        }
        ScreenState::Error { message } => {
            let error = Paragraph::new(format!(
                "Unable to load daemon IPC data.\n\n{message}\n\nPress r to retry or q to quit."
            ))
            .block(
                Block::default()
                    .title("Offline / Error")
                    .borders(Borders::ALL),
            )
            .style(Style::default().fg(Color::Red));
            frame.render_widget(error, chunks[content_index]);
        }
        ScreenState::Loaded { model, .. } => {
            let detail_chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([Constraint::Min(8), Constraint::Length(12)])
                .split(chunks[content_index]);

            if let Some(message) = &model.empty_message {
                let empty = Paragraph::new(message.as_str()).block(
                    Block::default()
                        .title(format!("Watchlist ({})", app.current_group_label()))
                        .borders(Borders::ALL),
                );
                frame.render_widget(empty, detail_chunks[0]);
            } else {
                let header = Row::new(vec![
                    Cell::from("Symbol"),
                    Cell::from("Last"),
                    Cell::from("Change"),
                    Cell::from("Change%"),
                    Cell::from("Source"),
                    Cell::from("3m"),
                    Cell::from("15m"),
                    Cell::from("1h"),
                    Cell::from("Errors"),
                ])
                .style(Style::default().add_modifier(Modifier::BOLD));

                let rows = model.rows.iter().enumerate().map(|(index, row)| {
                    let style = if index == app.selected() {
                        Style::default()
                            .fg(Color::Black)
                            .bg(Color::Cyan)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default()
                    };
                    Row::new(vec![
                        Cell::from(row.symbol.clone()),
                        Cell::from(row.last.clone()),
                        Cell::from(row.change.clone()),
                        Cell::from(row.change_rate.clone()),
                        Cell::from(row.snapshot_source.clone()),
                        Cell::from(row.min3.clone()),
                        Cell::from(row.min15.clone()),
                        Cell::from(row.min60.clone()),
                        Cell::from(row.errors.clone()),
                    ])
                    .style(style)
                });

                let table = Table::new(
                    rows,
                    [
                        Constraint::Length(12),
                        Constraint::Length(10),
                        Constraint::Length(10),
                        Constraint::Length(10),
                        Constraint::Length(10),
                        Constraint::Length(8),
                        Constraint::Length(5),
                        Constraint::Length(5),
                        Constraint::Min(20),
                    ],
                )
                .header(header)
                .block(
                    Block::default()
                        .title(format!("Watchlist ({})", app.current_group_label()))
                        .borders(Borders::ALL),
                );
                frame.render_widget(table, detail_chunks[0]);
            }

            let detail_text = render_detail_text(model.selected_detail(app.selected()));
            let detail = Paragraph::new(detail_text)
                .block(
                    Block::default()
                        .title("Selected Symbol Detail")
                        .borders(Borders::ALL),
                )
                .wrap(Wrap { trim: true });
            frame.render_widget(detail, detail_chunks[1]);
        }
    }

    let footer =
        Paragraph::new("Read-only daemon IPC client. No auto-refresh, no subscription mutation.");
    frame.render_widget(footer, chunks[chunks.len() - 1]);
}

fn render_detail_text(detail: Option<&SelectedSymbolDetail>) -> String {
    let Some(detail) = detail else {
        return "No symbol selected.\n\nSelected: -\nQuote: snapshot: -\nCandles: -\nErrors: -"
            .to_string();
    };

    let candles = if detail.candles.is_empty() {
        "-".to_string()
    } else {
        detail
            .candles
            .iter()
            .map(|candle| {
                format!(
                    "{} bars={} status={} latest={} error={}",
                    candle.period, candle.bars, candle.status, candle.latest_time, candle.error
                )
            })
            .collect::<Vec<_>>()
            .join(" | ")
    };

    let errors = if detail.errors.is_empty() {
        "-".to_string()
    } else {
        detail.errors.join(" | ")
    };

    format!(
        "Selected: symbol={} name={} snapshot={} source={}\nQuote: last={} change={} change%={} open={} high={} low={} prev_close={} volume={} turnover={} turnover_rate={} amplitude={} updated={}\nCandles: {}\nErrors: {}",
        detail.symbol,
        detail.name,
        detail.snapshot,
        detail.snapshot_source,
        detail.last,
        detail.change,
        detail.change_rate,
        detail.open,
        detail.high,
        detail.low,
        detail.prev_close,
        detail.volume,
        detail.turnover,
        detail.turnover_rate,
        detail.amplitude,
        detail.updated_at,
        candles,
        errors,
    )
}
