use ratatui::style::{Color, Modifier, Style};

use crate::tui::market_breadth::BreadthIntensity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuiTheme {
    pub name: &'static str,
    pub background: Color,
    pub surface: Color,
    pub border: Color,
    pub primary_text: Color,
    pub secondary_text: Color,
    pub muted_text: Color,
    pub accent: Color,
    pub positive: Color,
    pub negative: Color,
    pub warning: Color,
    pub positive_levels: [Color; 4],
    pub negative_levels: [Color; 4],
}

pub const FABLE: TuiTheme = TuiTheme {
    name: "Fable",
    background: Color::Rgb(11, 19, 32),
    surface: Color::Rgb(17, 28, 44),
    border: Color::Rgb(41, 54, 75),
    primary_text: Color::Rgb(240, 241, 242),
    secondary_text: Color::Rgb(151, 155, 162),
    muted_text: Color::Rgb(110, 120, 135),
    accent: Color::Rgb(90, 159, 232),
    positive: Color::Rgb(56, 201, 148),
    negative: Color::Rgb(240, 107, 117),
    warning: Color::Rgb(215, 181, 109),
    positive_levels: [
        Color::Rgb(79, 129, 113),
        Color::Rgb(70, 153, 123),
        Color::Rgb(63, 177, 136),
        Color::Rgb(56, 201, 148),
    ],
    negative_levels: [
        Color::Rgb(129, 85, 91),
        Color::Rgb(166, 92, 100),
        Color::Rgb(203, 100, 108),
        Color::Rgb(240, 107, 117),
    ],
};

pub const ACTIVE_PALETTE_COUNT: usize = 1;

pub fn active_theme() -> &'static TuiTheme {
    &FABLE
}

impl TuiTheme {
    pub fn breadth_level_color(&self, intensity: BreadthIntensity, is_positive: bool) -> Color {
        let index = match intensity {
            BreadthIntensity::Level1 => 0,
            BreadthIntensity::Level2 => 1,
            BreadthIntensity::Level3 => 2,
            BreadthIntensity::Level4 => 3,
            BreadthIntensity::Neutral => return self.muted_text,
            BreadthIntensity::Unknown => return self.border,
        };
        if is_positive {
            self.positive_levels[index]
        } else {
            self.negative_levels[index]
        }
    }

    pub fn application_style(&self) -> Style {
        Style::default().fg(self.primary_text).bg(self.background)
    }
    pub fn surface_style(&self) -> Style {
        Style::default().fg(self.primary_text).bg(self.surface)
    }
    pub fn selected_style(&self) -> Style {
        self.surface_style().add_modifier(Modifier::BOLD)
    }
    pub fn symbol_style(&self) -> Style {
        Style::default()
            .fg(self.primary_text)
            .add_modifier(Modifier::BOLD)
    }
    pub fn primary_text_style(&self) -> Style {
        Style::default().fg(self.primary_text)
    }
    pub fn secondary_text_style(&self) -> Style {
        Style::default().fg(self.secondary_text)
    }
    pub fn muted_text_style(&self) -> Style {
        Style::default().fg(self.muted_text)
    }
    pub fn positive_style(&self) -> Style {
        Style::default().fg(self.positive)
    }
    pub fn negative_style(&self) -> Style {
        Style::default().fg(self.negative)
    }
    pub fn pending_style(&self) -> Style {
        Style::default().fg(self.warning)
    }
    pub fn border_style(&self) -> Style {
        Style::default().fg(self.border)
    }
    pub fn focused_border_style(&self) -> Style {
        Style::default().fg(self.accent)
    }
    pub fn title_style(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }
    pub fn selection_marker_style(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }
    pub fn warning_style(&self) -> Style {
        Style::default().fg(self.warning)
    }
    pub fn error_style(&self) -> Style {
        Style::default()
            .fg(self.negative)
            .add_modifier(Modifier::BOLD)
    }
    pub fn live_style(&self) -> Style {
        Style::default()
            .fg(self.positive)
            .add_modifier(Modifier::BOLD)
    }
    pub fn new_item_style(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .add_modifier(Modifier::BOLD)
    }
    pub fn change_style(&self, value: Option<f64>) -> Style {
        match value {
            Some(value) if value.is_finite() && value > 0.0 => self.positive_style(),
            Some(value) if value.is_finite() && value < 0.0 => self.negative_style(),
            Some(value) if value.is_finite() => self.secondary_text_style(),
            _ => self.pending_style(),
        }
    }
    pub fn change_style_from_text(&self, value: &str) -> Style {
        self.change_style(value.trim().trim_end_matches('%').parse::<f64>().ok())
    }
}
