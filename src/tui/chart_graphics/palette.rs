//! Chart color palette derived from the TUI theme.

use image::Rgba;

/// Color theme for chart rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChartTheme {
    pub background: Rgba<u8>,
    pub grid_line: Rgba<u8>,
    pub curve: Rgba<u8>,
    pub previous_close: Rgba<u8>,
    pub text: Rgba<u8>,
    pub marker: Rgba<u8>,
}

impl ChartTheme {
    /// Default dark theme matching the Fable palette.
    pub fn dark() -> Self {
        Self {
            background: Rgba([15, 15, 26, 255]),      // Very dark blue-black
            grid_line: Rgba([40, 40, 55, 255]),       // Subtle grid
            curve: Rgba([0, 180, 255, 255]),          // Bright cyan-blue line
            previous_close: Rgba([255, 180, 0, 200]), // Amber reference line
            text: Rgba([180, 180, 200, 255]),         // Muted light text
            marker: Rgba([255, 255, 255, 255]),       // White marker
        }
    }
}

impl Default for ChartTheme {
    fn default() -> Self {
        Self::dark()
    }
}
