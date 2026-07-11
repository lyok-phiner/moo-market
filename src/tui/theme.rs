use ratatui::style::{Color, Modifier, Style};

use crate::config::ThemeName;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuiTheme {
    pub name: ThemeName,
    pub symbol: Color,
    pub positive: Color,
    pub negative: Color,
    pub neutral: Color,
    pub primary_text: Color,
    pub secondary_text: Color,
    pub pending: Color,
    pub border: Color,
    pub title: Color,
    pub selected_fg: Color,
    pub selected_bg: Color,
    pub warning: Color,
    pub error: Color,
    pub live: Color,
    pub membership: Color,
    pub detail_owner: Color,
    pub new_item: Color,
}

pub static HIGH_CONTRAST: TuiTheme = TuiTheme {
    name: ThemeName::HighContrast,
    symbol: Color::Yellow,
    positive: Color::Green,
    negative: Color::LightRed,
    neutral: Color::White,
    primary_text: Color::White,
    secondary_text: Color::Gray,
    pending: Color::Gray,
    border: Color::Gray,
    title: Color::LightCyan,
    selected_fg: Color::White,
    selected_bg: Color::Blue,
    warning: Color::Yellow,
    error: Color::LightRed,
    live: Color::Green,
    membership: Color::Cyan,
    detail_owner: Color::Cyan,
    new_item: Color::Cyan,
};

pub static CLASSIC: TuiTheme = TuiTheme {
    name: ThemeName::Classic,
    symbol: Color::Yellow,
    positive: Color::Green,
    negative: Color::LightRed,
    neutral: Color::White,
    primary_text: Color::White,
    secondary_text: Color::DarkGray,
    pending: Color::DarkGray,
    border: Color::DarkGray,
    title: Color::Cyan,
    selected_fg: Color::White,
    selected_bg: Color::DarkGray,
    warning: Color::Yellow,
    error: Color::LightRed,
    live: Color::Green,
    membership: Color::Cyan,
    detail_owner: Color::Cyan,
    new_item: Color::Cyan,
};

pub static COLORBLIND_SAFE: TuiTheme = TuiTheme {
    name: ThemeName::ColorblindSafe,
    symbol: Color::Yellow,
    positive: Color::LightCyan,
    negative: Color::LightMagenta,
    neutral: Color::White,
    primary_text: Color::White,
    secondary_text: Color::Gray,
    pending: Color::Gray,
    border: Color::Gray,
    title: Color::Cyan,
    selected_fg: Color::White,
    selected_bg: Color::Blue,
    warning: Color::Yellow,
    error: Color::LightRed,
    live: Color::LightCyan,
    membership: Color::Yellow,
    detail_owner: Color::Cyan,
    new_item: Color::LightCyan,
};

#[derive(Debug, Clone, Copy)]
pub struct ThemeState {
    pub configured: ThemeName,
    pub active: ThemeName,
    pub theme: &'static TuiTheme,
}

impl ThemeState {
    pub fn new(configured: ThemeName) -> Self {
        Self {
            configured,
            active: configured,
            theme: theme_by_name(configured),
        }
    }

    pub fn cycle(&mut self) {
        self.active = self.active.next();
        self.theme = theme_by_name(self.active);
    }
}

pub fn theme_by_name(name: ThemeName) -> &'static TuiTheme {
    match name {
        ThemeName::HighContrast => &HIGH_CONTRAST,
        ThemeName::Classic => &CLASSIC,
        ThemeName::ColorblindSafe => &COLORBLIND_SAFE,
    }
}

impl TuiTheme {
    pub fn symbol_style(&self) -> Style {
        Style::default()
            .fg(self.symbol)
            .add_modifier(Modifier::BOLD)
    }

    pub fn primary_text_style(&self) -> Style {
        Style::default().fg(self.primary_text)
    }

    pub fn secondary_text_style(&self) -> Style {
        Style::default().fg(self.secondary_text)
    }

    pub fn pending_style(&self) -> Style {
        Style::default().fg(self.pending)
    }

    pub fn border_style(&self) -> Style {
        Style::default().fg(self.border)
    }

    pub fn title_style(&self) -> Style {
        Style::default().fg(self.title).add_modifier(Modifier::BOLD)
    }

    pub fn selection_style(&self) -> Style {
        Style::default().fg(self.selected_fg).bg(self.selected_bg)
    }

    pub fn warning_style(&self) -> Style {
        Style::default().fg(self.warning)
    }

    pub fn error_style(&self) -> Style {
        Style::default().fg(self.error).add_modifier(Modifier::BOLD)
    }

    pub fn live_style(&self) -> Style {
        Style::default().fg(self.live).add_modifier(Modifier::BOLD)
    }

    pub fn membership_style(&self) -> Style {
        Style::default()
            .fg(self.membership)
            .add_modifier(Modifier::BOLD)
    }

    pub fn detail_owner_style(&self) -> Style {
        Style::default()
            .fg(self.detail_owner)
            .add_modifier(Modifier::BOLD)
    }

    pub fn new_item_style(&self) -> Style {
        Style::default()
            .fg(self.new_item)
            .add_modifier(Modifier::BOLD)
    }

    pub fn change_style(&self, value: Option<f64>) -> Style {
        match value {
            Some(value) if value.is_finite() && value > 0.0 => Style::default().fg(self.positive),
            Some(value) if value.is_finite() && value < 0.0 => Style::default().fg(self.negative),
            Some(value) if value.is_finite() => Style::default().fg(self.neutral),
            _ => self.pending_style(),
        }
    }

    pub fn change_style_from_text(&self, value: &str) -> Style {
        self.change_style(value.trim().trim_end_matches('%').parse::<f64>().ok())
    }

    pub fn selected(&self, style: Style, is_selected: bool) -> Style {
        if is_selected {
            style.bg(self.selected_bg).add_modifier(Modifier::BOLD)
        } else {
            style
        }
    }
}
