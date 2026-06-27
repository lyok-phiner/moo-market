use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table},
    Frame,
};

use super::app::{App, ScreenState};

pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let mut constraints = vec![
        Constraint::Length(3),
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

    let header = Paragraph::new(format!(
        "moo-tui  socket={}  q quit  r reload  s status  ↑/↓ select",
        app.socket_path()
    ))
    .block(Block::default().title("Header").borders(Borders::ALL));
    frame.render_widget(header, chunks[0]);

    let mut table_index = 1;
    if app.show_status() {
        let status_text = match app.state() {
            ScreenState::Loaded { model, last_error } => {
                let mut text = format!(
                    "{} | subscriptions={} | subscribers={} | startup={} | last_refresh={} | socket={}",
                    model.status.connection,
                    model.status.subscription_count,
                    model.status.subscriber_count,
                    model.status.startup_feed,
                    model.status.last_refresh,
                    app.socket_path(),
                );
                if let Some(error) = last_error {
                    text.push_str(&format!(" | reload_error={error}"));
                }
                text
            }
            ScreenState::Loading => "Loading daemon status...".to_string(),
            ScreenState::Error { message } => format!("Disconnected | {message}"),
        };
        let status = Paragraph::new(status_text)
            .block(Block::default().title("Status").borders(Borders::ALL));
        frame.render_widget(status, chunks[1]);
        table_index = 2;
    }

    match app.state() {
        ScreenState::Loading => {
            let loading = Paragraph::new("Loading watchlist data...")
                .block(Block::default().title("Watchlist").borders(Borders::ALL));
            frame.render_widget(loading, chunks[table_index]);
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
            frame.render_widget(error, chunks[table_index]);
        }
        ScreenState::Loaded { model, .. } => {
            if let Some(message) = &model.empty_message {
                let empty = Paragraph::new(message.as_str())
                    .block(Block::default().title("Watchlist").borders(Borders::ALL));
                frame.render_widget(empty, chunks[table_index]);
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
                        Constraint::Length(5),
                        Constraint::Min(20),
                    ],
                )
                .header(header)
                .block(Block::default().title("Watchlist").borders(Borders::ALL));
                frame.render_widget(table, chunks[table_index]);
            }
        }
    }

    let footer =
        Paragraph::new("Read-only daemon IPC client. No auto-refresh, no subscription mutation.");
    frame.render_widget(footer, chunks[chunks.len() - 1]);
}
