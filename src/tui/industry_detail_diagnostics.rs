use std::{fs::OpenOptions, io::Write, time::SystemTime};

use crossterm::event::KeyEvent;

use super::{app::App, input::Action};

fn timestamp() -> f64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0.0, |duration| duration.as_secs_f64())
}

fn append(line: &str) {
    let Ok(path) = std::env::var("MOO_TUI_DIAGNOSTICS_PATH") else {
        return;
    };
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

pub(super) fn record_input(app: &App, key: KeyEvent, action: Option<&Action>) {
    append(&format!(
        "timestamp={:.6} event=input key={:?} modifiers={:?} page={:?} focus={:?} selected_code={} enter_eligible={} action={}",
        timestamp(),
        key.code,
        key.modifiers,
        app.page,
        app.main_panel_focus(),
        app.selected_industry_code.as_deref().unwrap_or("<none>"),
        app.selected_industry_for_detail().is_some(),
        action.map_or_else(|| "<none>".to_string(), |value| format!("{value:?}")),
    ));
}

pub(super) fn record_restore(app: &App) {
    let selected = app.selected_industry_for_detail();
    let generation = app
        .us_industry_state()
        .result()
        .and_then(|result| {
            result
                .fetched_at
                .duration_since(SystemTime::UNIX_EPOCH)
                .ok()
        })
        .map_or(0, |duration| duration.as_nanos());
    append(&format!(
        "timestamp={:.6} event=restore page={:?} focus={:?} selected_code={} selected_index={} industry_scroll_offset=0 movers_generation={} selected_row_code={} enter_eligible={}",
        timestamp(),
        app.page,
        app.main_panel_focus(),
        app.selected_industry_code.as_deref().unwrap_or("<none>"),
        app.industry_selected_index().map_or_else(|| "<none>".to_string(), |value| value.to_string()),
        generation,
        selected.map_or("<none>", |entry| entry.plate.code.as_str()),
        selected.is_some(),
    ));
}

pub(super) struct DiscardEvent<'a> {
    pub reason: &'static str,
    pub event_industry_code: &'a str,
    pub event_generation: u64,
    pub current_industry_code: Option<&'a str>,
    pub current_generation: Option<u64>,
}

pub(super) fn record_discard(app: &App, event: DiscardEvent<'_>) {
    append(&format!(
        "timestamp={:.6} event=event_received discard_reason={} event_industry_code={} event_generation={} current_page={:?} current_industry_code={} current_generation={}",
        timestamp(),
        event.reason,
        event.event_industry_code,
        event.event_generation,
        app.page,
        event.current_industry_code.unwrap_or("<none>"),
        event.current_generation.map_or_else(|| "<none>".to_string(), |value| value.to_string()),
    ));
}
