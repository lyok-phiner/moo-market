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
    pub selection_marker: Color,
    pub warning: Color,
    pub error: Color,
    pub live: Color,
    pub membership: Color,
    pub detail_owner: Color,
    pub new_item: Color,
    pub heat_negative: Color,
    pub heat_negative_strong: Color,
    pub heat_positive: Color,
    pub heat_positive_strong: Color,
    pub heat_gap: Color,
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
    selection_marker: Color::Cyan,
    warning: Color::Yellow,
    error: Color::LightRed,
    live: Color::Green,
    membership: Color::Cyan,
    detail_owner: Color::Cyan,
    new_item: Color::Cyan,
    heat_negative: Color::Red,
    heat_negative_strong: Color::LightRed,
    heat_positive: Color::Green,
    heat_positive_strong: Color::LightGreen,
    heat_gap: Color::DarkGray,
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
    selection_marker: Color::Cyan,
    warning: Color::Yellow,
    error: Color::LightRed,
    live: Color::Green,
    membership: Color::Cyan,
    detail_owner: Color::Cyan,
    new_item: Color::Cyan,
    heat_negative: Color::Red,
    heat_negative_strong: Color::LightRed,
    heat_positive: Color::Green,
    heat_positive_strong: Color::LightGreen,
    heat_gap: Color::DarkGray,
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
    selection_marker: Color::LightCyan,
    warning: Color::Yellow,
    error: Color::LightRed,
    live: Color::LightCyan,
    membership: Color::Yellow,
    detail_owner: Color::Cyan,
    new_item: Color::LightCyan,
    heat_negative: Color::Magenta,
    heat_negative_strong: Color::LightMagenta,
    heat_positive: Color::Cyan,
    heat_positive_strong: Color::LightCyan,
    heat_gap: Color::DarkGray,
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

    pub fn selection_marker_style(&self) -> Style {
        Style::default()
            .fg(self.selection_marker)
            .add_modifier(Modifier::BOLD)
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

    pub fn relative_strength_heat_style(
        &self,
        level: Option<crate::tui::relative_strength::HeatLevel>,
        quality: crate::tui::relative_strength::CellQuality,
    ) -> Style {
        use crate::tui::relative_strength::{CellQuality, HeatLevel};
        if quality != CellQuality::Complete {
            return Style::default().fg(self.heat_gap);
        }
        match level {
            Some(HeatLevel::Neg5 | HeatLevel::Neg4) => Style::default()
                .fg(self.heat_negative_strong)
                .add_modifier(Modifier::BOLD),
            Some(HeatLevel::Neg3 | HeatLevel::Neg2 | HeatLevel::Neg1) => {
                Style::default().fg(self.heat_negative)
            }
            Some(HeatLevel::Pos5 | HeatLevel::Pos4) => Style::default()
                .fg(self.heat_positive_strong)
                .add_modifier(Modifier::BOLD),
            Some(HeatLevel::Pos3 | HeatLevel::Pos2 | HeatLevel::Pos1) => {
                Style::default().fg(self.heat_positive)
            }
            Some(HeatLevel::Neutral) => Style::default().fg(self.neutral),
            None => Style::default().fg(self.heat_gap),
        }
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
}
