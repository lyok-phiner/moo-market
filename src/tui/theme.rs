use ratatui::style::{Color, Modifier, Style};

use crate::tui::{market_breadth::BreadthIntensity, price_flash::PriceFlashDirection};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceRole {
    Application,
    Panel,
    Popup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRole {
    Primary,
    Secondary,
    Muted,
    Header,
    Title,
    Symbol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusRole {
    Positive,
    Negative,
    Pending,
    Warning,
    Error,
    Live,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionRole {
    Row,
    AccentRow,
    Marker,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderRole {
    Normal,
    Focused,
}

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
    // Surface layer: terminal, panel, and popup backgrounds.
    pub fn surface_style(&self, role: SurfaceRole) -> Style {
        match role {
            SurfaceRole::Application => Style::default().fg(self.primary_text).bg(self.background),
            SurfaceRole::Panel => Style::default().fg(self.primary_text).bg(self.surface),
            SurfaceRole::Popup => Style::default()
                .fg(self.primary_text)
                .bg(self.popup_background),
        }
    }

    // Text layer: ordinary content and typographic emphasis.
    pub fn text_style(&self, role: TextRole) -> Style {
        let (color, bold) = match role {
            TextRole::Primary => (self.primary_text, false),
            TextRole::Secondary => (self.secondary_text, false),
            TextRole::Muted => (self.muted_text, false),
            TextRole::Header => (self.header, true),
            TextRole::Title => (self.title, true),
            TextRole::Symbol => (self.primary_text, true),
        };
        let style = self.foreground_style(color);
        if bold {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        }
    }

    // Status layer: market direction and operational state.
    pub fn status_style(&self, role: StatusRole) -> Style {
        let (color, bold) = match role {
            StatusRole::Positive => (self.positive, false),
            StatusRole::Negative => (self.negative, false),
            StatusRole::Pending | StatusRole::Warning => (self.warning, false),
            StatusRole::Error => (self.negative, true),
            StatusRole::Live => (self.positive, true),
        };
        let style = self.foreground_style(color);
        if bold {
            style.add_modifier(Modifier::BOLD)
        } else {
            style
        }
    }

    // Selection layer: selected rows and navigation markers.
    pub fn selection_style(&self, role: SelectionRole) -> Style {
        match role {
            SelectionRole::Row => Style::default()
                .fg(self.primary_text)
                .bg(self.selection)
                .add_modifier(Modifier::BOLD),
            SelectionRole::AccentRow => Style::default()
                .fg(self.accent)
                .bg(self.selection)
                .add_modifier(Modifier::BOLD),
            SelectionRole::Marker => self
                .foreground_style(self.accent)
                .add_modifier(Modifier::BOLD),
        }
    }

    // Border layer: normal and focused panel boundaries.
    pub fn border_style(&self, role: BorderRole) -> Style {
        match role {
            BorderRole::Normal => self.foreground_style(self.border),
            BorderRole::Focused => self.foreground_style(self.accent),
        }
    }

    pub fn breadth_style(&self, intensity: BreadthIntensity, is_positive: bool) -> Style {
        let color = match intensity {
            BreadthIntensity::Level1 => self.level_color(0, is_positive),
            BreadthIntensity::Level2 => self.level_color(1, is_positive),
            BreadthIntensity::Level3 => self.level_color(2, is_positive),
            BreadthIntensity::Level4 => self.level_color(3, is_positive),
            BreadthIntensity::Neutral => self.muted_text,
            BreadthIntensity::Unknown => self.border,
        };
        let style = self.foreground_style(color);
        if intensity == BreadthIntensity::Unknown {
            style.add_modifier(Modifier::ITALIC)
        } else {
            style
        }
    }

    pub fn price_flash_style(&self, value: &str, flash: Option<PriceFlashDirection>) -> Style {
        let style = self.change_style_from_text(value);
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

    pub fn change_style(&self, value: Option<f64>) -> Style {
        match value {
            Some(value) if value.is_finite() && value > 0.0 => {
                self.status_style(StatusRole::Positive)
            }
            Some(value) if value.is_finite() && value < 0.0 => {
                self.status_style(StatusRole::Negative)
            }
            Some(value) if value.is_finite() => self.text_style(TextRole::Secondary),
            _ => self.status_style(StatusRole::Pending),
        }
    }

    pub fn change_style_from_text(&self, value: &str) -> Style {
        self.change_style(value.trim().trim_end_matches('%').parse::<f64>().ok())
    }

    fn foreground_style(&self, color: Color) -> Style {
        Style::default().fg(color).bg(self.surface)
    }

    fn level_color(&self, index: usize, is_positive: bool) -> Color {
        if is_positive {
            self.positive_levels[index]
        } else {
            self.negative_levels[index]
        }
    }
}
