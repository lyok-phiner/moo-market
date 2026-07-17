use ratatui::style::{Color, Modifier, Style};

use crate::tui::{market_breadth::BreadthIntensity, price_flash::PriceFlashDirection};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TuiTheme {
    pub name: &'static str,
    pub background: Color,
    pub surface: Color,
    pub popup_background: Color,
    pub selection: Color,
    pub border: Color,
    pub header: Color,
    pub title: Color,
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

/// The single active terminal-black palette.
///
/// Background ownership is centralized here: terminal, panel, and popup
/// surfaces are black; selection is dark gray. Feature renderers must not
/// introduce local background colors.
pub const FABLE: TuiTheme = TuiTheme {
    name: "Terminal Black",
    background: Color::Black,
    surface: Color::Black,
    popup_background: Color::Black,
    selection: Color::DarkGray,
    border: Color::DarkGray,
    header: Color::Gray,
    title: Color::White,
    primary_text: Color::Gray,
    secondary_text: Color::Gray,
    muted_text: Color::DarkGray,
    accent: Color::Cyan,
    positive: Color::LightGreen,
    negative: Color::LightRed,
    warning: Color::Yellow,
    positive_levels: [
        Color::Rgb(0, 72, 0),
        Color::DarkGray,
        Color::Green,
        Color::LightGreen,
    ],
    negative_levels: [
        Color::Rgb(72, 0, 0),
        Color::DarkGray,
        Color::Red,
        Color::LightRed,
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

    pub fn breadth_style(&self, intensity: BreadthIntensity, is_positive: bool) -> Style {
        let style = self.foreground_style(self.breadth_level_color(intensity, is_positive));
        if intensity == BreadthIntensity::Unknown {
            style.add_modifier(Modifier::ITALIC)
        } else {
            style
        }
    }

    pub fn foreground_style(&self, color: Color) -> Style {
        Style::default().fg(color).bg(self.surface)
    }

    pub fn price_flash_style(&self, color: Color, flash: Option<PriceFlashDirection>) -> Style {
        let style = self.foreground_style(color);
        match flash {
            Some(PriceFlashDirection::Up) => style
                .underline_color(self.positive)
                .add_modifier(Modifier::UNDERLINED),
            Some(PriceFlashDirection::Down) => style
                .underline_color(self.negative)
                .add_modifier(Modifier::UNDERLINED),
            None => style,
        }
    }

    pub fn application_style(&self) -> Style {
        Style::default().fg(self.primary_text).bg(self.background)
    }
    pub fn surface_style(&self) -> Style {
        Style::default().fg(self.primary_text).bg(self.surface)
    }
    pub fn popup_style(&self) -> Style {
        Style::default()
            .fg(self.primary_text)
            .bg(self.popup_background)
    }
    pub fn selected_style(&self) -> Style {
        Style::default()
            .fg(self.primary_text)
            .bg(self.selection)
            .add_modifier(Modifier::BOLD)
    }
    pub fn header_style(&self) -> Style {
        Style::default()
            .fg(self.header)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }
    pub fn symbol_style(&self) -> Style {
        Style::default()
            .fg(self.primary_text)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }
    pub fn primary_text_style(&self) -> Style {
        Style::default().fg(self.primary_text).bg(self.surface)
    }
    pub fn secondary_text_style(&self) -> Style {
        Style::default().fg(self.secondary_text).bg(self.surface)
    }
    pub fn muted_text_style(&self) -> Style {
        Style::default().fg(self.muted_text).bg(self.surface)
    }
    pub fn positive_style(&self) -> Style {
        Style::default().fg(self.positive).bg(self.surface)
    }
    pub fn negative_style(&self) -> Style {
        Style::default().fg(self.negative).bg(self.surface)
    }
    pub fn pending_style(&self) -> Style {
        Style::default().fg(self.warning).bg(self.surface)
    }
    pub fn border_style(&self) -> Style {
        Style::default().fg(self.border).bg(self.surface)
    }
    pub fn focused_border_style(&self) -> Style {
        Style::default().fg(self.accent).bg(self.surface)
    }
    pub fn title_style(&self) -> Style {
        Style::default()
            .fg(self.title)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }
    pub fn selection_marker_style(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }
    pub fn warning_style(&self) -> Style {
        Style::default().fg(self.warning).bg(self.surface)
    }
    pub fn error_style(&self) -> Style {
        Style::default()
            .fg(self.negative)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }
    pub fn live_style(&self) -> Style {
        Style::default()
            .fg(self.positive)
            .bg(self.surface)
            .add_modifier(Modifier::BOLD)
    }
    pub fn new_item_style(&self) -> Style {
        Style::default()
            .fg(self.accent)
            .bg(self.surface)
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
