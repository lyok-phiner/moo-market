//! RS1m Phase 000O.7 — Pixel-Rendered Left Panel Integration.
//!
//! Integrates the RS1m intraday chart into the reserved left panel using the
//! SAME pixel rendering technology as the price intraday chart (Kitty pixel
//! renderer + shared `TimelineRenderModel`), with no second renderer and no
//! UnicodeRenderer as the RS production path.
//!
//! Failing-first: `rs_chart_uses_same_pixel_renderer` and
//! `rs_chart_does_not_use_unicode_renderer` fail on the pre-change tree
//! (the RS rect was still rendered via the legacy Unicode curve renderer).

use moo_tui_core::tui::watchlist_charts::layout::{
    compute_chart_panel_layout, RowDisplayMode, SEPARATOR_WIDTH,
};
use ratatui::layout::Rect;

fn panel_source() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join("crates/moo-tui-core/src/tui/watchlist_charts/panel.rs"))
        .unwrap()
}

fn panel_prod() -> String {
    let source = panel_source();
    source
        .split("#[cfg(test)]")
        .next()
        .unwrap_or(&source)
        .to_string()
}

// ──────────────────────────────────────────────
// Path assertions (complemented by crate-level unit tests)
// ──────────────────────────────────────────────

#[test]
fn price_chart_still_uses_pixel_renderer() {
    let src = panel_prod();
    // The price intraday chart keeps the shared pixel renderer and fallback.
    assert!(
        src.contains("kitty_pixel_renderer"),
        "price chart must use the pixel renderer"
    );
    assert!(
        src.contains("renderer.render("),
        "price chart must call the shared renderer"
    );
    assert!(
        src.contains("render_timeline("),
        "price chart must keep the shared fallback"
    );
}

#[test]
fn rs_chart_uses_same_pixel_renderer() {
    let src = panel_prod();
    // The RS chart must route through the shared pixel render model adapter
    // and the same renderer/fallback calls as the price chart.
    assert!(
        src.contains("rs_intraday_render_model("),
        "RS chart must build the shared TimelineRenderModel"
    );
    assert!(
        src.contains("rs_kitty_pixel_renderer"),
        "RS chart must use the shared pixel renderer type"
    );
    assert!(
        src.contains("renderer.render("),
        "RS chart must call the same shared renderer"
    );
}

#[test]
fn rs_chart_does_not_use_unicode_renderer() {
    let src = panel_prod();
    assert!(
        !src.contains("render_chart("),
        "RS chart must not use the legacy Unicode curve renderer"
    );
    assert!(
        !src.contains("UnicodeRenderer"),
        "RS chart must not reference UnicodeRenderer"
    );
    assert!(
        !src.contains("build_rs_series("),
        "legacy RS SeriesView adapter must not be the production RS path"
    );
}

#[test]
fn fallback_matches_price_chart_policy() {
    let src = panel_prod();
    // Same fallback function as the price chart (shared fallback policy).
    let rs_block = src.split("rs_intraday_render_model(").nth(1).unwrap_or("");
    assert!(
        rs_block.contains("render_timeline("),
        "RS fallback must use the same render_timeline as the price chart"
    );
}

#[test]
fn price_chart_visual_baseline_unchanged() {
    let src = panel_prod();
    // The price intraday block still uses select_timeline_widget_for_key +
    // TimelinePresentationPolicy + TimelineGeometryAdapter + the shared
    // renderer on row_rects.intraday_chart.
    // BUGFIX-B06: the panel uses the cache-aware selector (unchanged
    // revisions reuse the memoized widget model instead of re-transforming).
    assert!(src.contains("select_timeline_widget_cached("));
    assert!(src.contains("TimelinePresentationPolicy::default().derive("));
    assert!(src.contains("TimelineGeometryAdapter.layout("));
    assert!(src.contains("row_rects.intraday_chart"));
}

// ──────────────────────────────────────────────
// Geometry: RS rect stays reserved, disjoint, consistent
// ──────────────────────────────────────────────

#[test]
fn rs_panel_does_not_overlap_price_panel() {
    for width in [65u16, 90, 120, 200] {
        let layout = compute_chart_panel_layout(Rect::new(0, 0, width, 20), 24);
        for row in &layout.rows {
            assert!(
                row.rs_chart.x + row.rs_chart.width <= row.intraday_chart.x,
                "RS rect must not overlap the price rect at width {width}"
            );
            assert!(
                row.rs_chart.x + row.rs_chart.width + SEPARATOR_WIDTH == row.intraday_chart.x
                    || row.rs_chart.width == 0,
                "RS and price rects must be separated by the 1-col separator"
            );
        }
    }
}

#[test]
fn rs_panel_clips_to_reserved_rect() {
    let layout = compute_chart_panel_layout(Rect::new(2, 1, 120, 23), 24);
    for row in &layout.rows {
        // RS chart is contained inside the card row (no spill into neighbours).
        assert!(row.rs_chart.x >= 2);
        assert!(row.rs_chart.y >= 4);
        assert!(row.rs_chart.x + row.rs_chart.width <= 2 + 120);
        assert!(row.rs_chart.y + row.rs_chart.height <= 1 + 23);
    }
}

#[test]
fn top4_cards_use_identical_pixel_geometry() {
    let layout = compute_chart_panel_layout(Rect::new(0, 0, 120, 23), 24);
    let w0 = layout.rows[0].rs_chart.width;
    let x0 = layout.rows[0].rs_chart.x;
    for row in &layout.rows {
        assert_eq!(row.rs_chart.width, w0, "all Top4 RS rects share width");
        assert_eq!(row.rs_chart.x, x0, "all Top4 RS rects share x");
    }
}

#[test]
fn compact_mode_degrades_cleanly() {
    // At the Compact threshold the RS rect is still present and disjoint.
    let compact = compute_chart_panel_layout(Rect::new(0, 0, 65, 20), 24);
    assert_eq!(
        RowDisplayMode::from_width(65),
        RowDisplayMode::Compact,
        "65 is the Compact threshold"
    );
    assert!(compact.rows[0].rs_chart.width > 0);
    // Below the minimum the RS rect degrades to zero width without panicking
    // and never overlaps the price rect.
    let tiny = compute_chart_panel_layout(Rect::new(0, 0, 26, 20), 24);
    assert_eq!(tiny.rows[0].rs_chart.width, 0);
    assert_eq!(tiny.rows[0].intraday_chart.width, 0);
}
