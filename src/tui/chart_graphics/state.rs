//! Kitty chart state management.
//!
//! Owns the rasterized image cache, render key invalidation logic,
//! and the ratatui-image Picker/Protocol for Kitty graphics protocol.

use std::sync::atomic::{AtomicU64, Ordering};

use ratatui_core::layout::Size as TunSize;
use ratatui_image::{picker::Picker, protocol::Protocol, Resize};

use super::backend::ChartGraphicsBackend;
use super::palette::ChartTheme;
use super::rasterizer::{rasterize_chart, ChartPixelPoint, ChartRasterRequest, RenderedChartImage};

static SERIES_REVISION: AtomicU64 = AtomicU64::new(0);

/// Bump the global series revision counter.
pub fn bump_series_revision() {
    SERIES_REVISION.fetch_add(1, Ordering::Relaxed);
}

/// Current series revision for cache invalidation.
pub fn current_series_revision() -> u64 {
    SERIES_REVISION.load(Ordering::Relaxed)
}

/// Key identifying a unique chart render state.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ChartRenderKey {
    pub symbol: String,
    pub series_revision: u64,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub theme_revision: u64,
}

/// Graphics chart state owned by the TUI application.
pub struct GraphicsChartState {
    /// Selected graphics backend.
    pub backend: ChartGraphicsBackend,
    /// ratatui-image Picker for protocol detection and font sizing.
    pub picker: Option<Picker>,
    /// Rendered Protocol (Kitty/Sixel/Halfblock image data).
    pub protocol: Option<Protocol>,
    /// Current render key (None = no valid image).
    render_key: Option<ChartRenderKey>,
    /// Cached rendered image (RGBA source for protocol).
    cached_image: Option<RenderedChartImage>,
    /// Theme revision for invalidation.
    theme_revision: u64,
    /// Last error message.
    pub last_error: Option<String>,
}

impl GraphicsChartState {
    pub fn new() -> Self {
        let backend = super::backend::probe_backend();
        let picker = if backend.is_graphical() && super::backend::is_safe_mode() {
            // Safe mode: skip terminal query, use Halfblocks directly
            tracing::info!(
                "GRAPHICS_TRACE stage=protocol_init backend=halfblocks reason=safe_mode"
            );
            Some(Picker::halfblocks())
        } else if backend.is_graphical() {
            match Picker::from_query_stdio() {
                Ok(p) => {
                    tracing::info!(
                        backend = ?p.protocol_type(),
                        font_size = ?p.font_size(),
                        "GRAPHICS_TRACE stage=protocol_init result=success"
                    );
                    Some(p)
                }
                Err(e) => {
                    tracing::warn!(
                        error = %e,
                        "GRAPHICS_TRACE stage=protocol_init backend=unicode_fallback result=failure"
                    );
                    None
                }
            }
        } else {
            None
        };
        Self {
            backend,
            picker,
            protocol: None,
            render_key: None,
            cached_image: None,
            theme_revision: 0,
            last_error: None,
        }
    }

    /// Get the current render key.
    pub fn render_key(&self) -> Option<&ChartRenderKey> {
        self.render_key.as_ref()
    }

    /// Check if the cache is valid for the given parameters.
    pub fn is_cache_valid(&self, symbol: &str, pixel_width: u32, pixel_height: u32) -> bool {
        match &self.render_key {
            Some(key) => {
                key.symbol == symbol
                    && key.series_revision == current_series_revision()
                    && key.pixel_width == pixel_width
                    && key.pixel_height == pixel_height
                    && key.theme_revision == self.theme_revision
            }
            None => false,
        }
    }

    /// Invalidate the image cache (e.g., on symbol resize, theme change).
    pub fn invalidate(&mut self) {
        self.render_key = None;
        self.cached_image = None;
    }

    /// Render a new chart image, returning the cached result.
    /// If the cache is still valid, returns the existing image without re-rasterizing.
    pub fn render(
        &mut self,
        symbol: &str,
        points: &[ChartPixelPoint],
        pixel_width: u32,
        pixel_height: u32,
        previous_close: Option<f64>,
        theme: &ChartTheme,
    ) -> Option<&RenderedChartImage> {
        if pixel_width == 0 || pixel_height == 0 {
            return None;
        }
        if points.is_empty() {
            self.render_key = None;
            self.cached_image = None;
            return None;
        }

        let new_key = ChartRenderKey {
            symbol: symbol.to_string(),
            series_revision: current_series_revision(),
            pixel_width,
            pixel_height,
            theme_revision: self.theme_revision,
        };

        // Cache hit — check without borrowing
        if self.render_key.as_ref() == Some(&new_key) && self.cached_image.is_some() {
            // Safe: we verified the key matches
        } else {
            // Cache miss — rasterize
            let req = ChartRasterRequest {
                points,
                pixel_width,
                pixel_height,
                session_minutes: 390,
                previous_close,
                theme,
            };
            let result = rasterize_chart(&req);

            tracing::info!(
                ?symbol,
                points = result.point_count,
                pixel_width = result.pixel_width,
                pixel_height = result.pixel_height,
                elapsed_us = result.raster_elapsed_ms,
                series_revision = new_key.series_revision,
                "GRAPHICS_TRACE raster_complete"
            );

            self.render_key = Some(new_key);
            self.cached_image = Some(result);
            self.last_error = None;
        }

        self.cached_image.as_ref()
    }

    /// Update the theme revision, causing cache invalidation on next render.
    pub fn bump_theme_revision(&mut self) {
        self.theme_revision = self.theme_revision.wrapping_add(1);
    }

    /// Get a reference to the cached image, if any.
    pub fn cached_image_ref(&self) -> Option<&RenderedChartImage> {
        self.cached_image.as_ref()
    }

    /// Create or update the ratatui-image Protocol from the cached image.
    /// Returns true if the protocol was successfully created.
    pub fn update_protocol(&mut self, cell_width: u16, cell_height: u16) -> bool {
        let Some(picker) = &self.picker else {
            return false;
        };
        let Some(cached) = &self.cached_image else {
            return false;
        };
        let font_size = picker.font_size();
        let pixel_w = cell_width as u32 * font_size.width as u32;
        let pixel_h = cell_height as u32 * font_size.height as u32;
        if pixel_w == 0 || pixel_h == 0 {
            return false;
        }
        let dyn_img = image::DynamicImage::ImageRgba8(cached.rgba.clone());
        // ratatui-image 11.0.6 uses ratatui_core::layout::Size
        let size = TunSize::new(pixel_w as u16, pixel_h as u16);
        match picker.new_protocol(dyn_img, size, Resize::Fit(None)) {
            Ok(protocol) => {
                tracing::info!(
                    pixel_width = pixel_w,
                    pixel_height = pixel_h,
                    "GRAPHICS_TRACE stage=protocol_update result=success"
                );
                self.protocol = Some(protocol);
                true
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    "GRAPHICS_TRACE stage=protocol_update result=failure fallback=unicode"
                );
                self.last_error = Some(format!("Protocol update failed: {e}"));
                self.backend = ChartGraphicsBackend::UnicodeFallback;
                false
            }
        }
    }

    /// Re-probe the backend (e.g., after terminal reconnect).
    pub fn reprobe_backend(&mut self) {
        self.backend = super::backend::probe_backend();
        self.invalidate();
    }
}

impl Default for GraphicsChartState {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_point(ts: i64, price: f64) -> ChartPixelPoint {
        ChartPixelPoint {
            session_index: (ts / 60_000).clamp(0, 389) as u16,
            price,
        }
    }

    #[test]
    fn cache_hit_returns_same_image() {
        let mut state = GraphicsChartState::new();
        let pts = vec![make_point(1000, 150.0), make_point(2000, 151.0)];
        let theme = ChartTheme::dark();

        assert!(state.render("QQQ", &pts, 100, 50, None, &theme).is_some());
        let w1 = state.cached_image_ref().map(|i| i.pixel_width);
        assert!(state.render("QQQ", &pts, 100, 50, None, &theme).is_some());
        let w2 = state.cached_image_ref().map(|i| i.pixel_width);
        assert_eq!(w1, w2);
    }

    #[test]
    fn symbol_change_invalidates() {
        let mut state = GraphicsChartState::new();
        let pts = vec![make_point(1000, 150.0), make_point(2000, 151.0)];
        let theme = ChartTheme::dark();

        assert!(state.render("QQQ", &pts, 100, 50, None, &theme).is_some());
        assert!(!state.is_cache_valid("SPY", 100, 50));
        assert!(state.render("SPY", &pts, 100, 50, None, &theme).is_some());
    }

    #[test]
    fn resize_invalidates() {
        let mut state = GraphicsChartState::new();
        let pts = vec![make_point(1000, 150.0), make_point(2000, 151.0)];
        let theme = ChartTheme::dark();

        assert!(state.render("QQQ", &pts, 100, 50, None, &theme).is_some());
        assert!(!state.is_cache_valid("QQQ", 200, 100));
        assert!(state.render("QQQ", &pts, 200, 100, None, &theme).is_some());
    }

    #[test]
    fn zero_points_returns_none() {
        let mut state = GraphicsChartState::new();
        let theme = ChartTheme::dark();
        assert!(state.render("QQQ", &[], 100, 50, None, &theme).is_none());
    }

    #[test]
    fn zero_dimensions_returns_none() {
        let mut state = GraphicsChartState::new();
        let pts = vec![make_point(1000, 150.0)];
        let theme = ChartTheme::dark();
        assert!(state.render("QQQ", &pts, 0, 0, None, &theme).is_none());
    }
}
