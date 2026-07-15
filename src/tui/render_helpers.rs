use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
};

use crate::tui::status_arbitration::UiMessageSeverity;

use crate::tui::{app::App, price_flash::PriceFlashDirection, theme};

pub(crate) const SELECTION_MARKER_WIDTH: usize = 2;
pub(crate) const SELECTED_PREFIX: &str = "● ";
pub(crate) const UNSELECTED_PREFIX: &str = "  ";

pub(crate) fn format_selection_marker(selected: bool) -> &'static str {
    if selected {
        SELECTED_PREFIX
    } else {
        UNSELECTED_PREFIX
    }
}
pub(super) fn format_change_percent(value: &str) -> String {
    if value == "-" || value == "--" {
        return value.to_string();
    }
    match value.trim_end_matches('%').parse::<f64>() {
        Ok(v) if v.is_finite() && v > 0.0 => format!("+{v:.2}%"),
        Ok(v) if v.is_finite() => format!("{v:.2}%"),
        _ => value.to_string(),
    }
}
pub(super) fn change_color(theme: &theme::TuiTheme, value: &str) -> Color {
    theme
        .change_style_from_text(value)
        .fg
        .unwrap_or(theme.pending)
}
pub(super) fn direction_style(_theme: &theme::TuiTheme, color: Color) -> Style {
    Style::default().fg(color)
}
pub(super) fn price_cell(
    theme: &theme::TuiTheme,
    color: Color,
    value: &str,
    flash: Option<PriceFlashDirection>,
) -> Line<'static> {
    let foreground = direction_style(theme, color);
    let style = match flash {
        Some(PriceFlashDirection::Up) => foreground
            .underline_color(theme.positive)
            .add_modifier(Modifier::UNDERLINED),
        Some(PriceFlashDirection::Down) => foreground
            .underline_color(theme.negative)
            .add_modifier(Modifier::UNDERLINED),
        None => foreground,
    };
    Line::from(Span::styled(value.to_string(), style))
}
pub(super) fn render_picker_text(app: &App) -> String {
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
/// Render the fixed bottom status bar.
/// Always returns a styled line; never `None`.
pub(super) fn render_bottom_status_bar(app: &App) -> Line<'static> {
    let now = std::time::Instant::now();
    let style = app.theme();
    // Priority: theme feedback, arbitrator message, idle.
    if let Some(feedback) = app.theme_feedback() {
        return Line::from(Span::styled(
            feedback.to_string(),
            style.primary_text_style(),
        ));
    }
    if let Some(status) = app.active_status(now) {
        let (prefix, fg) = match status.severity {
            UiMessageSeverity::Info => ("INFO", style.primary_text_style().fg),
            UiMessageSeverity::Success => ("OK", style.positive_style().fg),
            UiMessageSeverity::Warning => ("WARN", style.warning_style().fg),
            UiMessageSeverity::Error => ("ERROR", style.error_style().fg),
        };
        let msg_style = Style::default().fg(fg.unwrap_or(style.primary_text));
        return Line::from(Span::styled(format!("{prefix} {}", status.text), msg_style));
    }
    // Idle state
    Line::from(Span::styled("Ready", style.pending_style()))
}
pub(super) fn render_expanded_diagnostics_text(
    app: &App,
    model: &crate::tui::model::LoadedViewModel,
) -> String {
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
pub(super) fn render_help_text() -> String {
    vec![
        "===== moo-tui Help / Controls =====".to_string(),
        String::new(),
        "q      Dashboard: quit; Industry Detail: back".to_string(),
        "r      reload current group read-only".to_string(),
        "u      refresh configured watchlist membership".to_string(),
        "s      toggle diagnostics (hidden by default)".to_string(),
        "d      Dashboard: toggle selected-symbol detail; Industry Detail: refresh".to_string(),
        "t      cycle theme (session only)".to_string(),
        "g      open group picker".to_string(),
        "/      add symbol manually".to_string(),
        "\u{2191}/\u{2193}    move selection / scroll detail when focused".to_string(),
        "PgUp/PgDn page selection / scroll detail when focused".to_string(),
        "Home/End first/last symbol / detail viewport ends when focused".to_string(),
        "Tab    Dashboard: cycle Watchlist → Industry → Rank; Industry Detail: Top Movers ↔ Constituents".to_string(),
        "w/m    focus Watchlist / US 5m Gainers".to_string(),
        "z      add selected symbol to configured watchlist".to_string(),
        "x      remove selected symbol from configured watchlist".to_string(),
        "a      add selected rank symbol to active custom group".to_string(),
        "Enter  Dashboard Industry: open Detail; picker: apply group; symbol input: submit".to_string(),
        "Esc    cancel picker / close help / cancel symbol input / back from Industry Detail".to_string(),
        "h/?    show/hide help".to_string(),
        String::new(),
        "===== IPC =====".to_string(),
        "GetStatus".to_string(),
        "GetWatchlistGroups".to_string(),
        "GetWatchlistView".to_string(),
        "GetUsFiveMinuteGainers".to_string(),
        "GetIndustryDetail (load/refresh; local detail navigation causes no IPC)".to_string(),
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
