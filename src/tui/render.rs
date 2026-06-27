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
        "moo-tui  socket={}  group={}  q quit  r reload  s status  g groups  h help  / filter  c clear  ↑/↓ select",
        app.socket_path(),
        app.current_group_label(),
    );
    if app.filter_input_open() {
        let input = app.filter_input_value().unwrap_or("");
        header_text.push_str(&format!(
            "\n\nFilter input: {input}  (Enter apply, Esc cancel)"
        ));
    } else if let Some(q) = app.filter_query() {
        if q.is_empty() {
            header_text.push_str(" | filter=-");
        } else {
            header_text.push_str(&format!(" | filter={q}"));
        }
    }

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
    } else if app.show_help() {
        header_text.push_str(" | help open: h/?/Esc close");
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

    if app.show_help() {
        let help_text = render_help_text();
        let help = Paragraph::new(help_text)
            .block(
                Block::default()
                    .title("Help / Controls")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true });
        frame.render_widget(help, chunks[content_index]);
    } else {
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
    }

    let footer =
        Paragraph::new("Read-only daemon IPC client. No auto-refresh, no subscription mutation.");
    frame.render_widget(footer, chunks[chunks.len() - 1]);
}

fn render_help_text() -> String {
    vec![
        "===== moo-tui Help / Controls =====".to_string(),
        String::new(),
        "q      quit".to_string(),
        "r      reload current group read-only".to_string(),
        "s      toggle status panel".to_string(),
        "g      open group picker".to_string(),
        "/      filter symbols".to_string(),
        "c      clear filter".to_string(),
        "\u{2191}/\u{2193}    move selection".to_string(),
        "Enter  apply selected group when picker is open".to_string(),
        "Esc    cancel picker / close help".to_string(),
        "h/?    show/hide help".to_string(),
        String::new(),
        "===== Read-only IPC =====".to_string(),
        "GetStatus".to_string(),
        "GetWatchlistGroups".to_string(),
        "GetWatchlistMarketDataView".to_string(),
        String::new(),
        "===== Safety Boundary =====".to_string(),
        "Read-only TUI client. No direct OpenD access.".to_string(),
        "No auto refresh. No auto subscribe. No trading.".to_string(),
    ]
    .join("\n")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_text_contains_controls() {
        let text = render_help_text();
        assert!(text.contains("q      quit"));
        assert!(text.contains("r      reload current group read-only"));
        assert!(text.contains("s      toggle status panel"));
        assert!(text.contains("g      open group picker"));
        assert!(text.contains("move selection"));
        assert!(text.contains("Enter  apply"));
        assert!(text.contains("Esc    cancel picker / close help"));
        assert!(text.contains("h/?    show/hide help"));
    }

    #[test]
    fn help_text_contains_read_only_ipc() {
        let text = render_help_text();
        assert!(text.contains("GetStatus"));
        assert!(text.contains("GetWatchlistGroups"));
        assert!(text.contains("GetWatchlistMarketDataView"));
    }

    #[test]
    fn help_text_contains_safety_boundary() {
        let text = render_help_text();
        assert!(text.contains("No direct OpenD access"));
        assert!(text.contains("No auto refresh"));
        assert!(text.contains("No auto subscribe"));
        assert!(text.contains("No trading"));
    }
}
