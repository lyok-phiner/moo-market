use ratatui::style::{Color, Modifier, Style};

use crate::config::ThemeName;
use crate::tui::market_breadth::BreadthIntensity;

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
    pub new_item: Color,
    pub positive_levels: [Color; 4],
    pub negative_levels: [Color; 4],
    pub breadth_neutral: Color,
    pub breadth_unknown: Color,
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
    new_item: Color::Cyan,
    positive_levels: [
        Color::Rgb(144, 238, 144),
        Color::Rgb(76, 175, 80),
        Color::Rgb(56, 142, 60),
        Color::Rgb(0, 200, 83),
    ],
    negative_levels: [
        Color::Rgb(239, 154, 154),
        Color::Rgb(229, 115, 115),
        Color::Rgb(211, 47, 47),
        Color::Rgb(244, 67, 54),
    ],
    breadth_neutral: Color::Gray,
    breadth_unknown: Color::DarkGray,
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
    new_item: Color::Cyan,
    positive_levels: [
        Color::Rgb(144, 238, 144),
        Color::Rgb(76, 175, 80),
        Color::Rgb(56, 142, 60),
        Color::Rgb(0, 200, 83),
    ],
    negative_levels: [
        Color::Rgb(239, 154, 154),
        Color::Rgb(229, 115, 115),
        Color::Rgb(211, 47, 47),
        Color::Rgb(244, 67, 54),
    ],
    breadth_neutral: Color::DarkGray,
    breadth_unknown: Color::DarkGray,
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
    new_item: Color::LightCyan,
    positive_levels: [
        Color::Rgb(178, 235, 242),
        Color::Rgb(128, 222, 234),
        Color::Rgb(77, 182, 212),
        Color::Rgb(0, 188, 212),
    ],
    negative_levels: [
        Color::Rgb(248, 187, 208),
        Color::Rgb(244, 143, 177),
        Color::Rgb(233, 30, 99),
        Color::Rgb(156, 39, 176),
    ],
    breadth_neutral: Color::Gray,
    breadth_unknown: Color::DarkGray,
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
    /// Return the colour for a breadth bucket at the given intensity and direction.
    pub fn breadth_level_color(&self, intensity: BreadthIntensity, is_positive: bool) -> Color {
        use BreadthIntensity::*;
        let index = match intensity {
            Level1 => 0,
            Level2 => 1,
            Level3 => 2,
            Level4 => 3,
            Neutral => return self.breadth_neutral,
            Unknown => return self.breadth_unknown,
        };
        if is_positive {
            self.positive_levels[index]
        } else {
            self.negative_levels[index]
        }
    }

    pub fn symbol_style(&self) -> Style {
        Style::default()
            .fg(self.symbol)
            .add_modifier(Modifier::BOLD)
    }

    pub fn primary_text_style(&self) -> Style {
        Style::default().fg(self.primary_text)
    }

    pub fn positive_style(&self) -> Style {
        Style::default().fg(self.positive)
    }

    pub fn negative_style(&self) -> Style {
        Style::default().fg(self.negative)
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
}
