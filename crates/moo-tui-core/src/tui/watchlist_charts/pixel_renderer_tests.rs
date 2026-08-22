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
            trend: Vec::new(),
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

/// Pixel-buffer sanity: full session has curve pixels and no NaN artifacts.
/// The dedicated zero-axis test below covers thin reference-line visibility;
/// with the 16px primary stroke it may be fully overlapped by the curve.
#[test]
fn full_session_frame_has_no_artifacts() {
    let model = full_session_model(120, 20);
    let (rgba, identity) = rasterize_timeline(&model, 120, 20);
    assert!(identity.non_background_pixels > 0);
    let curve = [238, 240, 242, 255]; // P226 flat/neutral
    assert!(count_color(&rgba, curve) > 0, "curve pixels must exist");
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
    let curve = [238, 240, 242, 255]; // P226 flat/neutral
                                      // CHDR-002 — the main lone point renders a
                                      // 4px geometric disk (radius 2) footprint.
    assert!(
        count_color(&rgba, curve) >= 10,
        "one point renders a disk-like stroke footprint"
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

// ══════════════════════════════════════════════
// P239 — terminal image placement lifecycle
// ══════════════════════════════════════════════

/// P239 root-cause proof: the Kitty transport stuffs a whole-row unicode
/// placeholder escape into the first cell of each image row and marks every
/// remaining cell `CellDiffOption::Skip`. Skip cells are never emitted by the
/// buffer diff, so any later widget (a modal popup) that renders over those
/// cells in the same frame is silently dropped from the terminal output.
#[test]
fn p239_kitty_render_marks_skip_cells() {
    let mut picker = ratatui_image::picker::Picker::halfblocks();
    picker.set_protocol_type(ratatui_image::picker::ProtocolType::Kitty);
    let mut renderer = KittyPixelRenderer::from_picker(picker).expect("kitty renderer");

    let model = rs_model(&[(0.0, 0.001), (100.0, -0.001)], 40, 12);
    let area = ratatui::layout::Rect::new(5, 3, 20, 6);
    let theme = active_theme();

    let backend = ratatui::backend::TestBackend::new(60, 20);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();

    // Frame 1: enqueues the pending raster (no protocol yet).
    terminal
        .draw(|frame| renderer.render(frame, area, 0, &model, "SYM", "rs", theme))
        .unwrap();
    assert!(
        renderer.prepare_next(),
        "first render must enqueue protocol"
    );

    // Frame 2: protocol exists → StatefulImage places the image and marks
    // trailing cells Skip. The completed frame exposes the rendered buffer
    // (the backend never receives Skip cells — that is exactly the problem).
    let completed = terminal
        .draw(|frame| renderer.render(frame, area, 0, &model, "SYM", "rs", theme))
        .unwrap();
    let buf = completed.buffer;

    let mut skip_count = 0;
    for y in area.top()..area.bottom() {
        for x in (area.left() + 1)..area.right() {
            if matches!(
                buf[(x, y)].diff_option,
                ratatui::buffer::CellDiffOption::Skip
            ) {
                skip_count += 1;
            }
        }
    }
    assert!(
        skip_count > 0,
        "kitty placement must mark trailing cells Skip (root cause of modal corruption)"
    );
}

/// P239 §17.11–13: while a modal suppresses the placement, the renderer is not
/// called at all; when the modal closes, the next render with a changed model
/// must regenerate from the LATEST revision, never restore a stale pre-modal
/// raster.
#[test]
fn p239_restore_uses_latest_revision_not_stale_pre_modal_raster() {
    let mut picker = ratatui_image::picker::Picker::halfblocks();
    picker.set_protocol_type(ratatui_image::picker::ProtocolType::Kitty);
    let mut renderer = KittyPixelRenderer::from_picker(picker).expect("kitty renderer");

    let area = ratatui::layout::Rect::new(0, 0, 16, 6);
    let theme = active_theme();
    let backend = ratatui::backend::TestBackend::new(40, 12);
    let mut terminal = ratatui::Terminal::new(backend).unwrap();

    let v1 = rs_model(&[(0.0, 0.001), (100.0, -0.001)], 40, 12);
    terminal
        .draw(|frame| renderer.render(frame, area, 0, &v1, "SYM", "rs", theme))
        .unwrap();
    assert!(renderer.prepare_next());
    terminal
        .draw(|frame| renderer.render(frame, area, 0, &v1, "SYM", "rs", theme))
        .unwrap();
    let placed_fingerprint = renderer.slots[&0].fingerprint;
    let placed_digest = renderer.slots[&0].raster_digest;

    // Modal open: renderer is NOT called while the model advances to v2.
    let v2 = rs_model(&[(0.0, -0.002), (100.0, 0.002)], 40, 12);

    // Modal closed: normal render path resumes with the latest model.
    terminal
        .draw(|frame| renderer.render(frame, area, 0, &v2, "SYM", "rs", theme))
        .unwrap();
    assert!(renderer.prepare_next(), "changed model must re-encode");
    assert_ne!(
        renderer.slots[&0].fingerprint, placed_fingerprint,
        "restored placement must reflect the new model identity"
    );
    assert_ne!(
        renderer.slots[&0].raster_digest, placed_digest,
        "restored placement must carry fresh raster content, not the stale pre-modal raster"
    );
}
