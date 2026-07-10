use ratatui::{
    layout::{Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Cell, Paragraph, Row, Table, Wrap},
    Frame,
};
#[path = "render_detail.rs"]
mod render_detail;
#[path = "render_rank.rs"]
mod render_rank;
use super::{
    app::{App, ScreenState},
    price_flash::PriceFlashDirection,
};
const LAST_WIDTH: usize = 10;
const CHANGE_RATE_WIDTH: usize = 10;
pub fn draw(frame: &mut Frame<'_>, app: &App) {
    let mut constraints = Vec::new();
    if app.picker_open() {
        constraints.push(Constraint::Length(5));
    }
    if app.filter_input_open() {
        constraints.push(Constraint::Length(3));
    }
    if app.show_status() {
        constraints.push(Constraint::Length(4));
    }
    constraints.push(Constraint::Min(8));
    let bottom_status = render_bottom_status_bar(app);
    if bottom_status.is_some() {
        constraints.push(Constraint::Length(1));
    }
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(frame.area());
    let mut index = 0;
    if app.picker_open() {
        let picker = Paragraph::new(render_picker_text(app))
            .wrap(Wrap { trim: true })
            .block(Block::default().title("Group Picker").borders(Borders::ALL));
        frame.render_widget(picker, chunks[index]);
        index += 1;
    }
    if app.filter_input_open() {
        let filter = Paragraph::new(format!(
            "Filter input: {}",
            app.filter_input_value().unwrap_or("")
        ))
        .block(Block::default().title("Filter").borders(Borders::ALL));
        frame.render_widget(filter, chunks[index]);
        index += 1;
    }
    if app.show_status() {
        let status_text = match app.state() {
            ScreenState::Loaded { model, last_error } => {
                let mut text = render_expanded_diagnostics_text(app, model);
                if let Some(error) = last_error {
                    text.push_str(&format!(" | reload_error={error}"));
                }
                text
            }
            ScreenState::Loading => "Loading daemon status...".to_string(),
            ScreenState::Error { message } => format!("Disconnected | {message}"),
        };
        let status = Paragraph::new(status_text)
            .block(Block::default().title("Diagnostics").borders(Borders::ALL));
        frame.render_widget(status, chunks[index]);
        index += 1;
    }
    render_main_content(frame, app, chunks[index]);
    if let Some(status) = bottom_status {
        frame.render_widget(Paragraph::new(status), chunks[chunks.len() - 1]);
    }
}
fn render_main_content(frame: &mut Frame<'_>, app: &App, area: ratatui::layout::Rect) {
    if app.show_help() {
        let help = Paragraph::new(render_help_text())
            .block(
                Block::default()
                    .title("Help / Controls")
                    .borders(Borders::ALL),
            )
            .wrap(Wrap { trim: true });
        frame.render_widget(help, area);
        return;
    }
    match app.state() {
        ScreenState::Loading => {
            let loading = Paragraph::new("Loading watchlist data...")
                .block(Block::default().title("Watchlist").borders(Borders::ALL));
            frame.render_widget(loading, area);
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
            frame.render_widget(error, area);
        }
        ScreenState::Loaded { model, .. } => render_loaded_content(frame, app, model, area),
    }
}
fn render_loaded_content(
    frame: &mut Frame<'_>,
    app: &App,
    model: &super::model::LoadedViewModel,
    area: ratatui::layout::Rect,
) {
    let detail_chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(8), Constraint::Length(12)])
        .split(area);
    let upper_chunks = if area.width >= 90 {
        Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(detail_chunks[0])
    } else {
        Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(60), Constraint::Percentage(40)])
            .split(detail_chunks[0])
    };
    if let Some(message) = &model.empty_message {
        let empty = Paragraph::new(message.as_str()).block(
            Block::default()
                .title(format!("Watchlist ({})", app.current_group_label()))
                .borders(Borders::ALL),
        );
        frame.render_widget(empty, upper_chunks[0]);
    } else {
        let header = Row::new(vec![
            Cell::from("Symbol"),
            Cell::from(right("Last", LAST_WIDTH)),
            Cell::from(right("Change%", CHANGE_RATE_WIDTH)),
        ])
        .style(Style::default().add_modifier(Modifier::BOLD));
        let visible_rows = app.visible_rows();
        let now = std::time::Instant::now();
        let rows = visible_rows.iter().enumerate().map(|(index, row)| {
            let selected = index == app.selected();
            let color = change_color(&row.change_rate);
            let row_style = if selected {
                Style::default().bg(Color::DarkGray)
            } else {
                Style::default()
            };
            let symbol_style = if selected {
                Style::default()
                    .fg(Color::White)
                    .bg(Color::DarkGray)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            };
            Row::new(vec![
                Cell::from(row.symbol.clone()).style(symbol_style),
                Cell::from(right(&row.last, LAST_WIDTH)).style(price_style(
                    color,
                    app.price_flash_direction(&row.symbol, now),
                    selected,
                )),
                Cell::from(right(
                    &format_change_percent(&row.change_rate),
                    CHANGE_RATE_WIDTH,
                ))
                .style(direction_style(color, selected)),
            ])
            .style(row_style)
        });
        let table = Table::new(
            rows,
            [
                Constraint::Min(14),
                Constraint::Length(LAST_WIDTH as u16),
                Constraint::Length(CHANGE_RATE_WIDTH as u16),
            ],
        )
        .header(header)
        .block(
            Block::default()
                .title(format!("Watchlist ({})", app.current_group_label()))
                .borders(Borders::ALL),
        );
        frame.render_widget(table, upper_chunks[0]);
    }
    render_rank::render_rank_panel(frame, app, upper_chunks[1]);
    let detail_text = render_detail::render_detail_text(
        model.selected_detail(app.selected()),
        app.secondary_feeds(),
    );
    let detail = Paragraph::new(detail_text)
        .block(
            Block::default()
                .title("Selected Symbol Detail")
                .borders(Borders::ALL),
        )
        .wrap(Wrap { trim: true });
    frame.render_widget(detail, detail_chunks[1]);
}
fn right(value: &str, width: usize) -> String {
    format!("{value:>width$}")
}
fn format_change_percent(value: &str) -> String {
    if value == "-" || value == "--" {
        return value.to_string();
    }
    match value.trim_end_matches('%').parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => format!("+{v:.2}%"),
        Ok(v) if v.is_finite() => format!("{v:.2}%"),
        _ => value.to_string(),
    }
}
fn change_color(value: &str) -> Color {
    match value.trim_end_matches('%').parse::<f64>() {
        Ok(v) if v > 0.0 => Color::Green,
        Ok(v) if v < 0.0 => Color::Red,
        _ => Color::Gray,
    }
}
fn direction_style(color: Color, selected: bool) -> Style {
    let style = Style::default().fg(color);
    if selected {
        style.bg(Color::DarkGray).add_modifier(Modifier::BOLD)
    } else {
        style
    }
}
fn price_style(color: Color, flash: Option<PriceFlashDirection>, selected: bool) -> Style {
    let mut style = direction_style(color, selected);
    style = match flash {
        Some(PriceFlashDirection::Up) => style.add_modifier(Modifier::UNDERLINED),
        Some(PriceFlashDirection::Down) => style.add_modifier(Modifier::ITALIC),
        None => style,
    };
    style
}
fn render_picker_text(app: &App) -> String {
    let mut text = String::new();
    if let Some(picker) = app.picker_state() {
        if let Some(err) = &picker.last_error {
            text.push_str(&format!("Group list unavailable: {err}\n"));
        }
        for (i, item) in picker.items.iter().enumerate() {
            let prefix = if i == picker.selected_index {
                "> "
            } else {
                "  "
            };
            text.push_str(&format!("{}{}\n", prefix, item.label));
        }
    }
    text
}
fn render_bottom_status_bar(app: &App) -> Option<String> {
    match app.state() {
        ScreenState::Loaded { last_error, .. } => {
            let live = app.live_event_diagnostics_snapshot();
            let integrity = app.data_integrity_snapshot();
            if let Some(error) = last_error {
                Some(format!("reload_error={error}"))
            } else if let Some(alarm) = integrity.integrity_alarm {
                Some(format!("INTEGRITY_ALARM={alarm}"))
            } else if live.is_stalled || live.health.as_str() != "healthy" {
                Some(format!("live_health={}", live.health.as_str()))
            } else {
                None
            }
        }
        ScreenState::Loading => Some(format!("Loading | socket={}", app.socket_path())),
        ScreenState::Error { message } => Some(format!("Disconnected | {message}")),
    }
}
fn render_expanded_diagnostics_text(app: &App, model: &super::model::LoadedViewModel) -> String {
    let live = app.live_event_diagnostics_snapshot();
    let last_event_age = live
        .last_event_age_ms
        .map(|value| value.to_string())
        .unwrap_or_else(|| "-".to_string());
    let max_gap = live
        .max_event_gap_ms
        .map(|value| value.to_string())
        .unwrap_or_else(|| "-".to_string());
    let mut text = format!(
        "{} | socket={} | group={} | active daemon feed subs={} | IPC/TUI clients={} | startup={} | refresh={} | rows={} | data={} | live_health={} | live_events={} | live_reconnects={} | live_non_monotonic={} | live_last_age_ms={} | live_max_gap_ms={} | subs=active daemon feed subscriptions | clients=connected IPC/TUI sessions",
        model.status.connection,
        app.socket_path(),
        app.current_group_label(),
        model.status.subscription_count,
        model.status.subscriber_count,
        model.status.startup_feed,
        model.status.last_refresh,
        app.visible_rows_len(),
        model.data_state.as_str(),
        live.health.as_str(),
        live.total_symbol_updates,
        live.reconnect_count,
        live.non_monotonic_updates,
        last_event_age,
        max_gap,
    );
    if live.is_stalled {
        text.push_str(&format!(
            " | LIVE_STALLED={} (threshold={}ms)",
            live.stall_count, live.stall_threshold_ms
        ));
    }
    if live.health.as_str() == "recovering" {
        text.push_str(&format!(
            " | live_recovery_attempts={} (threshold={}ms)",
            live.recovery_attempt_count, live.recovery_threshold_ms
        ));
    }
    if let Some(avg) = live.event_latency_avg_ms {
        text.push_str(&format!(
            " | lat_min={:?} avg={avg} max={:?}ms",
            live.event_latency_min_ms, live.event_latency_max_ms
        ));
    }
    if let Some(alarm) = app.data_integrity_snapshot().integrity_alarm {
        text.push_str(&format!(" | INTEGRITY_ALARM={alarm}"));
    }
    if let Some(message) = live.last_reconnect_message {
        text.push_str(&format!(" | live_reconnecting={message}"));
    }
    if let Some(error) = app.last_error() {
        text.push_str(&format!(" | reload_error={error}"));
    }
    if let Some(picker) = app.picker_state() {
        if let Some(err) = &picker.last_error {
            text.push_str(&format!(" | groups_error={err}"));
        }
    }
    text
}
fn render_help_text() -> String {
    vec![
        "===== moo-tui Help / Controls =====".to_string(),
        String::new(),
        "q      quit".to_string(),
        "r      reload current group read-only".to_string(),
        "d      refresh selected symbol detail feeds".to_string(),
        "s      toggle diagnostics (hidden by default)".to_string(),
        "g      open group picker".to_string(),
        "/      filter symbols".to_string(),
        "c      clear filter".to_string(),
        "\u{2191}/\u{2193}    move selection".to_string(),
        "PgUp/PgDn page selection".to_string(),
        "Home/End first/last symbol".to_string(),
        "Tab    toggle active watchlist focus".to_string(),
        "w/m    focus Watchlist / US 5m Gainers".to_string(),
        "a      add selected rank symbol to active custom group".to_string(),
        "Enter  apply selected group / apply filter".to_string(),
        "Esc    cancel picker / close help / cancel filter".to_string(),
        "h/?    show/hide help".to_string(),
        String::new(),
        "===== IPC =====".to_string(),
        "GetStatus".to_string(),
        "GetWatchlistGroups".to_string(),
        "GetWatchlistView".to_string(),
        "GetUsFiveMinuteGainers".to_string(),
        "AddSymbolsToCustomGroup (rank panel only, explicit a key)".to_string(),
        String::new(),
        "===== Safety Boundary =====".to_string(),
        "No direct OpenD access; only explicit rank add mutates Watchlist.".to_string(),
        "Live refresh uses daemon IPC events and daemon-owned BasicQuote leases.".to_string(),
        "No polling fallback. No trading.".to_string(),
        String::new(),
        "===== Status Labels =====".to_string(),
        "subs     active daemon feed subscriptions".to_string(),
        "clients  connected IPC/TUI client sessions".to_string(),
        "refresh  last manual watchlist refresh".to_string(),
        "data     ok / partial / empty / error".to_string(),
        "partial  rows are valid; some live fields unavailable/not requested".to_string(),
        "live_events / live_last_age_ms / live_max_gap_ms track bounded push diagnostics"
            .to_string(),
        "is_stalled / stall_count / stall_threshold_ms track silent stall detection".to_string(),
        "live_health tracks session state: healthy / reconnecting / stalled / recovering"
            .to_string(),
        "Diagnostics are optional and hidden by default; compact screen shows Watchlist + Detail."
            .to_string(),
    ]
    .join("\n")
}
#[cfg(test)]
#[path = "render_tests.rs"]
mod render_tests;
