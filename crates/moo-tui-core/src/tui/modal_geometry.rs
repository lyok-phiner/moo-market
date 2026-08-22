//! P241 — authoritative modal geometry and image-safe modal placement.
//!
//! P239/P240 established that Kitty image placements do not compose with
//! Ratatui cell overlays, and suppressed overlapping placements. P241 removes
//! suppression from the normal path entirely: popups are placed in a
//! geometry-derived region that never intersects active chart image rects, so
//! opening a modal does not change chart rendering at all.
//!
//! On terminals too small to fit a readable popup outside the image region,
//! placement falls back to an explicit atomic modal-takeover screen (popup
//! owns the whole frame; chart widgets are not rendered in that frame).

use ratatui::layout::Rect;

use super::app::App;
use super::app::ScreenState;
use crate::tui::model::TuiPage;
use crate::tui::render::render_layout;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalKind {
    Group,
    Benchmark,
    ChartSymbol,
}

/// Which modal (if any) is currently active. Priority matches the P238
/// overlay render order; in practice at most one modal can be open because
/// each open modal consumes all keyboard input while active.
pub(crate) fn active_modal_kind(app: &App) -> Option<ModalKind> {
    if app.picker_open() {
        Some(ModalKind::Group)
    } else if app.benchmark_picker_open() {
        Some(ModalKind::Benchmark)
    } else if app.chart_symbol_picker_open() {
        Some(ModalKind::ChartSymbol)
    } else {
        None
    }
}

/// Preferred popup size for one modal kind inside `area`.
///
/// The clamps mirror the sizes the popup renderers have always used; they are
/// defined here once so placement and rendering agree by construction.
fn preferred_size(kind: ModalKind, area: Rect) -> (u16, u16) {
    match kind {
        ModalKind::Group => (area.width.clamp(28, 56), area.height.clamp(8, 22)),
        ModalKind::Benchmark => (area.width.clamp(28, 64), area.height.clamp(10, 20)),
        ModalKind::ChartSymbol => (area.width.clamp(24, 48), area.height.clamp(8, 20)),
    }
}

/// Minimum readable popup size. Below this the popup cannot be rendered
/// readably outside the image region and modal takeover applies.
fn min_readable_size(kind: ModalKind) -> (u16, u16) {
    match kind {
        ModalKind::Group => (28, 8),
        ModalKind::Benchmark => (28, 10),
        ModalKind::ChartSymbol => (24, 8),
    }
}

/// Regions occupied by (or conservatively covering) active Kitty chart image
/// placements.
///
/// Charts are the only image hosts and live inside the workspace's charts
/// area. The horizontal arithmetic reuses exactly the shared layout helpers
/// (`main_panel_rects` / `workspace_rects`) applied by the renderer; the rect
/// is extended vertically over the whole frame, which is strictly
/// conservative (images can never sit left of the charts column).
///
/// Charts exist only on the Dashboard page in a Loaded state with help closed;
/// otherwise there is nothing to exclude and popups may use the full frame.
pub(crate) fn chart_image_exclusion_rects(app: &App, area: Rect) -> Vec<Rect> {
    if !matches!(app.state(), ScreenState::Loaded { .. }) || app.show_help() {
        return Vec::new();
    }
    if app.page != TuiPage::Dashboard {
        return Vec::new();
    }
    let (_, charts) = render_layout::stack_split(area);
    if charts.width == 0 || charts.height == 0 {
        return Vec::new();
    }
    vec![Rect {
        x: charts.x,
        y: area.y,
        width: charts.width,
        height: area.height,
    }]
}

/// Widest vertical strip of `area` that intersects none of `image_rects`.
fn widest_free_strip(area: Rect, image_rects: &[Rect]) -> Rect {
    let mut edges: Vec<u16> = vec![area.left(), area.right()];
    for rect in image_rects {
        if rect.right() > area.left() && rect.left() < area.right() {
            edges.push(rect.left().max(area.left()));
            edges.push(rect.right().min(area.right()));
        }
    }
    edges.sort_unstable();
    edges.dedup();

    let mut best = Rect {
        x: area.x,
        y: area.y,
        width: 0,
        height: area.height,
    };
    for pair in edges.windows(2) {
        let x = pair[0];
        let width = pair[1].saturating_sub(pair[0]);
        if width == 0 {
            continue;
        }
        let overlaps = image_rects
            .iter()
            .any(|rect| rect.left() < x + width && rect.right() > x);
        if !overlaps && width > best.width {
            best = Rect {
                x,
                y: area.y,
                width,
                height: area.height,
            };
        }
    }
    best
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalPlacementMode {
    /// Popup lives in a free region; charts render normally underneath.
    Overlay,
    /// Terminal too small for a readable popup outside the image region:
    /// atomic modal-only screen. Chart widgets are not rendered in this frame,
    /// so their placeholders vanish via the normal buffer diff and the popup
    /// owns the screen cleanly.
    Takeover,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModalPlacement {
    pub(crate) rect: Rect,
    pub(crate) mode: ModalPlacementMode,
}

/// Deterministic image-safe modal placement (P241 §5/§13).
///
/// Pure function of geometry only — stable frame-to-frame for unchanged
/// layout, independent of market data.
pub(crate) fn modal_placement(kind: ModalKind, area: Rect, image_rects: &[Rect]) -> ModalPlacement {
    let (preferred_w, preferred_h) = preferred_size(kind, area);
    let (min_w, min_h) = min_readable_size(kind);
    let strip = widest_free_strip(area, image_rects);

    let fits = strip.width >= min_w && area.height >= min_h && preferred_h <= area.height;
    if !fits {
        return ModalPlacement {
            rect: area,
            mode: ModalPlacementMode::Takeover,
        };
    }
    let width = preferred_w.min(strip.width);
    let height = preferred_h.min(area.height);
    ModalPlacement {
        rect: Rect {
            x: strip.x + (strip.width - width) / 2,
            y: area.y + (area.height - height) / 2,
            width,
            height,
        },
        mode: ModalPlacementMode::Overlay,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u16, y: u16, w: u16, h: u16) -> Rect {
        Rect::new(x, y, w, h)
    }

    #[test]
    fn widest_free_strip_without_images_is_whole_area() {
        let area = rect(0, 0, 100, 30);
        assert_eq!(widest_free_strip(area, &[]), area);
    }

    #[test]
    fn widest_free_strip_left_of_image_region() {
        let area = rect(0, 0, 160, 30);
        let images = vec![rect(50, 0, 110, 30)];
        let strip = widest_free_strip(area, &images);
        assert_eq!(strip, rect(0, 0, 50, 30));
    }

    #[test]
    fn widest_free_strip_handles_multiple_images_and_edges() {
        let area = rect(0, 0, 100, 10);
        let images = vec![rect(10, 0, 20, 10), rect(60, 0, 30, 10)];
        // Free strips: 0..10 (w10), 30..60 (w30), 90..100 (w10).
        let strip = widest_free_strip(area, &images);
        assert_eq!(strip, rect(30, 0, 30, 10));
    }

    #[test]
    fn modal_places_overlay_inside_free_strip_avoiding_images() {
        let area = rect(0, 0, 160, 30);
        let images = vec![rect(50, 0, 110, 30)];
        for kind in [
            ModalKind::Group,
            ModalKind::Benchmark,
            ModalKind::ChartSymbol,
        ] {
            let placement = modal_placement(kind, area, &images);
            assert_eq!(placement.mode, ModalPlacementMode::Overlay, "{kind:?}");
            assert_eq!(
                placement.rect.intersection(images[0]).area(),
                0,
                "{kind:?} popup must not intersect image rects"
            );
            assert!(placement.rect.right() <= 50);
        }
    }

    #[test]
    fn modal_takeover_when_no_readable_free_region_exists() {
        // Narrow terminal: free strip is 26 wide; the benchmark picker needs
        // 28 readable columns.
        let area = rect(0, 0, 46, 20);
        let images = vec![rect(26, 0, 20, 20)];
        let placement = modal_placement(ModalKind::Benchmark, area, &images);
        assert_eq!(placement.mode, ModalPlacementMode::Takeover);
        assert_eq!(placement.rect, area);
    }

    #[test]
    fn modal_takeover_on_undersized_terminal_height() {
        let area = rect(0, 0, 160, 6);
        let placement = modal_placement(ModalKind::ChartSymbol, area, &[]);
        assert_eq!(placement.mode, ModalPlacementMode::Takeover);
    }

    #[test]
    fn placement_is_stable_for_unchanged_geometry() {
        let area = rect(0, 0, 160, 30);
        let images = vec![rect(50, 0, 110, 30)];
        let first = modal_placement(ModalKind::Group, area, &images);
        for _ in 0..5 {
            assert_eq!(modal_placement(ModalKind::Group, area, &images), first);
        }
    }
}
