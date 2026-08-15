//! RS1m Phase 000O.8 — Visual regression tests for the shared pixel renderer.
//!
//! Deterministic pixel-buffer assertions for the RS1m chart: zero-axis
//! position across terminal heights, long-running raster stability, multi-size
//! determinism, and sub-rect clipping. No production rendering logic lives
//! here — only tests (file suffix `_tests.rs` keeps governance line counts
//! clean).

use super::*;
use crate::tui::presentation::timeline::{
    NumericRange, ReferenceLineSpec, RenderPoint, RenderSegment, RenderStatus,
};
use std::time::Instant;

fn rs_model(points: &[(f64, f64)], width: u16, height: u16) -> TimelineRenderModel {
    TimelineRenderModel {
        exact_key: None,
        generation: Some(1),
        revision: Some(1),
        plot_width: width,
        plot_height: height,
        session_minutes: 390,
        first_index: Some(0),
        last_index: Some((points.len().saturating_sub(1)) as u16),
        future_slots_blank: true,
        y_domain: Some(NumericRange {
            min: -0.0044,
            max: 0.0044,
        }),
        segments: vec![RenderSegment {
            points: points
                .iter()
                .map(|(x, y)| RenderPoint { x: *x, y: *y })
                .collect(),
        }],
        average_segments: Vec::new(),
        reference_line: Some(ReferenceLineSpec { value: 0.0 }),
        status: RenderStatus::None,
    }
}

fn full_session_model(width: u16, height: u16) -> TimelineRenderModel {
    let points: Vec<(f64, f64)> = (0..390)
        .map(|minute| {
            let x = minute as f64;
            let y = 0.5 + 0.5 * ((minute as f64) / 8.0).sin(); // 0..1 within the plot
            (x, y)
        })
        .collect();
    rs_model(&points, width, height)
}

fn count_color(rgba: &[u8], color: [u8; 4]) -> usize {
    rgba.chunks_exact(4)
        .filter(|pixel| pixel[..4] == color)
        .count()
}

/// Zero axis stays centered at round((height−1)/2) across terminal heights.
#[test]
fn zero_axis_centered_at_multiple_heights() {
    for height in [8u16, 12, 20, 30, 40] {
        let model = rs_model(&[], 40, height);
        let (rgba, _) = rasterize_timeline(&model, 40, height.into());
        let expected_row = ((height - 1) as f64 * 0.5).round() as u16;
        let reference = [110, 120, 135, 120];
        // Full-width reference line on the expected row.
        assert_eq!(
            count_color(&rgba, reference),
            40usize,
            "zero line must span the full width at height {height}"
        );
        // Locate the reference row and assert it is centered.
        let mut found_row: Option<u16> = None;
        for row in 0..height {
            let start = usize::from(row) * 40 * 4;
            let row_pixels = &rgba[start..start + 40 * 4];
            if count_color(row_pixels, reference) > 0 {
                assert_eq!(
                    found_row, None,
                    "zero line must be a single row at height {height}"
                );
                found_row = Some(row);
            }
        }
        assert_eq!(
            found_row,
            Some(expected_row),
            "zero line must sit at round((h-1)/2) at height {height}"
        );
    }
}

/// Long-running stability: 200 rasterizations of a full 390-minute session
/// produce byte-identical frames.
#[test]
fn full_session_raster_is_stable_over_repeated_runs() {
    let model = full_session_model(120, 20);
    let (first, identity) = rasterize_timeline(&model, 120, 20);
    for _ in 0..200 {
        let (next, next_identity) = rasterize_timeline(&model, 120, 20);
        assert_eq!(next, first);
        assert_eq!(next_identity.digest, identity.digest);
    }
}

/// Multi-size determinism: each terminal size yields a stable, distinct raster.
#[test]
fn multi_size_rasters_are_deterministic_and_distinct() {
    let sizes = [(40u16, 6u16), (80, 10), (120, 20), (200, 30)];
    let mut digests = Vec::new();
    for (width, height) in sizes {
        let model = full_session_model(width, height);
        let (a, ia) = rasterize_timeline(&model, width.into(), height.into());
        let (b, _ib) = rasterize_timeline(&model, width.into(), height.into());
        assert_eq!(a, b, "raster must be deterministic at {width}x{height}");
        digests.push(ia.digest);
    }
    // All four sizes produce different frames (resize re-renders).
    let unique: std::collections::BTreeSet<_> = digests.iter().copied().collect();
    assert_eq!(unique.len(), sizes.len(), "each size must re-rasterize");
}

/// Sub-rect clipping: a tiny RS pixel area rasterizes exactly to its bounds
/// and never writes outside the image.
#[test]
fn tiny_rs_pixel_rect_clips_cleanly() {
    // A 47×3 cell rect (typical compact RS column).
    let model = full_session_model(47, 3);
    let (rgba, identity) = rasterize_timeline(&model, 47, 3);
    assert_eq!(identity.width, 47);
    assert_eq!(identity.height, 3);
    assert_eq!(rgba.len(), 47 * 3 * 4, "exact pixel-buffer size, no spill");
}

/// Representative P008 performance guard: a 390-point chart must remain
/// comfortably below the multi-second P007 raster cost.
#[test]
fn representative_390_point_raster_is_fast_and_scan_free() {
    reset_full_image_scan_count();
    let model = full_session_model(390, 40);
    let started = Instant::now();
    // Approximate the captured Kitty pixel area (roughly 1000x240) while
    // retaining the 390-minute model domain.
    let (rgba, identity) = rasterize_timeline(&model, 1_000, 240);
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;
    eprintln!(
        "P008_RASTER_BENCH points=390 width=1000 height=240 elapsed_ms={elapsed_ms:.3} digest={:016x} full_image_scans={}",
        identity.digest,
        full_image_scan_count()
    );
    assert_eq!(full_image_scan_count(), 0);
    assert!(!rgba.is_empty());
    assert!(
        elapsed_ms < 2_000.0,
        "raster regression: {elapsed_ms:.3} ms"
    );
}

/// Pixel-buffer sanity: full session has curve pixels and a zero line, and no
/// NaN artifacts (transparent background elsewhere).
#[test]
fn full_session_frame_has_no_artifacts() {
    let model = full_session_model(120, 20);
    let (rgba, identity) = rasterize_timeline(&model, 120, 20);
    assert!(identity.non_background_pixels > 0);
    let curve = [80, 210, 170, 255];
    assert!(count_color(&rgba, curve) > 0, "curve pixels must exist");
    assert!(
        count_color(&rgba, [110, 120, 135, 120]) >= 120,
        "zero line must span the chart width"
    );
    // No opaque pixels outside the two known colors (no garbage channels).
    for pixel in rgba.chunks_exact(4) {
        if pixel[3] == 0 {
            continue;
        }
        let known = pixel[..4] == curve || pixel[..4] == [110, 120, 135, 120];
        assert!(known, "unexpected opaque pixel {:?}", pixel);
    }
}

/// First completed minute produces a visible curve pixel (1-point model).
#[test]
fn first_completed_minute_produces_visible_curve() {
    let model = rs_model(&[(0.0, 9.0)], 40, 20);
    let (rgba, identity) = rasterize_timeline(&model, 40, 20);
    assert!(
        identity.non_background_pixels >= 2,
        "one point + the zero line must be visible"
    );
    let curve = [80, 210, 170, 255];
    assert_eq!(
        count_color(&rgba, curve),
        1,
        "exactly one curve pixel (the point)"
    );
}

/// Production screenshot evidence: when MOO_L4_ARTIFACT_DIR is set, writes
/// deterministic RS frames (first-minute and full-session). Inert otherwise.
#[test]
fn evidence_frames_written_when_dir_set() {
    let Ok(dir) = std::env::var("MOO_L4_ARTIFACT_DIR") else {
        return; // evidence capture is opt-in via the environment
    };
    let dir = std::path::Path::new(&dir).join("000O.9");
    std::fs::create_dir_all(&dir).unwrap();

    let first = rs_model(&[(0.0, 9.0)], 47, 5);
    let (rgba, _) = rasterize_timeline(&first, 47, 5);
    let img = image::RgbaImage::from_raw(47, 5, rgba).unwrap();
    img.save(dir.join("rs-first-minute.png")).unwrap();

    let full = full_session_model(47, 5);
    let (rgba, _) = rasterize_timeline(&full, 47, 5);
    let img = image::RgbaImage::from_raw(47, 5, rgba).unwrap();
    img.save(dir.join("rs-full-session.png")).unwrap();

    assert!(dir.join("rs-first-minute.png").exists());
    assert!(dir.join("rs-full-session.png").exists());
}
