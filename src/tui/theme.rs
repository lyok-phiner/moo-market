use ratatui::style::{Color, Modifier, Style};

pub const SYMBOL: Color = Color::Yellow;
pub const POSITIVE: Color = Color::Green;
pub const NEGATIVE: Color = Color::LightRed;
pub const NEUTRAL: Color = Color::White;
pub const PRIMARY_TEXT: Color = Color::White;
pub const SECONDARY_TEXT: Color = Color::Gray;
pub const PENDING: Color = Color::Gray;
pub const BORDER: Color = Color::Gray;
pub const TITLE: Color = Color::LightCyan;
pub const SELECTED_FG: Color = Color::White;
pub const SELECTED_BG: Color = Color::Blue;
pub const WARNING: Color = Color::Yellow;
pub const ERROR: Color = Color::LightRed;
pub const LIVE: Color = Color::Green;
pub const MEMBERSHIP: Color = Color::Cyan;
pub const DETAIL_OWNER: Color = Color::Cyan;
pub const NEW_ITEM: Color = Color::Cyan;

pub fn symbol_style() -> Style {
    Style::default().fg(SYMBOL).add_modifier(Modifier::BOLD)
}

pub fn primary_text_style() -> Style {
    Style::default().fg(PRIMARY_TEXT)
}

pub fn secondary_text_style() -> Style {
    Style::default().fg(SECONDARY_TEXT)
}

pub fn pending_style() -> Style {
    Style::default().fg(PENDING)
}

pub fn border_style() -> Style {
    Style::default().fg(BORDER)
}

pub fn title_style() -> Style {
    Style::default().fg(TITLE).add_modifier(Modifier::BOLD)
}

pub fn selection_style() -> Style {
    Style::default().fg(SELECTED_FG).bg(SELECTED_BG)
}

pub fn warning_style() -> Style {
    Style::default().fg(WARNING)
}

pub fn error_style() -> Style {
    Style::default().fg(ERROR).add_modifier(Modifier::BOLD)
}

pub fn live_style() -> Style {
    Style::default().fg(LIVE).add_modifier(Modifier::BOLD)
}

pub fn membership_style() -> Style {
    Style::default().fg(MEMBERSHIP).add_modifier(Modifier::BOLD)
}

pub fn detail_owner_style() -> Style {
    Style::default()
        .fg(DETAIL_OWNER)
        .add_modifier(Modifier::BOLD)
}

pub fn new_item_style() -> Style {
    Style::default().fg(NEW_ITEM).add_modifier(Modifier::BOLD)
}

pub fn change_style(value: Option<f64>) -> Style {
    match value {
        Some(value) if value.is_finite() && value > 0.0 => Style::default().fg(POSITIVE),
        Some(value) if value.is_finite() && value < 0.0 => Style::default().fg(NEGATIVE),
        Some(value) if value.is_finite() => Style::default().fg(NEUTRAL),
        _ => pending_style(),
    }
}

pub fn change_style_from_text(value: &str) -> Style {
    change_style(value.trim_end_matches('%').parse::<f64>().ok())
}

pub fn selected(style: Style, is_selected: bool) -> Style {
    if is_selected {
        style.bg(SELECTED_BG).add_modifier(Modifier::BOLD)
    } else {
        style
    }
}
