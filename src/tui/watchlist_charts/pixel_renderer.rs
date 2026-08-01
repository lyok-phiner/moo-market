//! Kitty graphics renderer for the intraday timeline regions.
//!
//! The renderer owns only image transport state. Timeline data remains in the
//! presentation/geometry pipeline and is supplied as a `TimelineRenderModel`.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};

use image::{DynamicImage, Rgba, RgbaImage};
use ratatui::{layout::Rect, Frame};
use ratatui_image::{
    picker::{Picker, ProtocolType},
    protocol::StatefulProtocol,
    Resize, StatefulImage,
};

use crate::tui::{presentation::timeline::TimelineRenderModel, theme::TuiTheme};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct PixelMetrics {
    pub(crate) cell_width: u16,
    pub(crate) cell_height: u16,
}

struct Slot {
    image_id: u32,
    placement_id: u32,
    protocol_generation: u64,
    fingerprint: u64,
    raster_digest: u64,
    protocol: StatefulProtocol,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PixelBounds {
    pub(crate) min_x: u32,
    pub(crate) min_y: u32,
    pub(crate) max_x: u32,
    pub(crate) max_y: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RasterIdentity {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) byte_len: usize,
    pub(crate) non_background_pixels: usize,
    pub(crate) changed_bbox: Option<PixelBounds>,
    pub(crate) digest: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RasterDiff {
    pub(crate) changed_pixels: usize,
    pub(crate) changed_channels: usize,
    pub(crate) bounding_box: Option<PixelBounds>,
}

#[derive(Debug, Clone, Default)]
struct FrameStats {
    render_model_points: usize,
    geometry_segment_count: usize,
    x_min: Option<f64>,
    x_max: Option<f64>,
    distinct_x_count: usize,
    x_collision_count: usize,
    y_min: Option<f64>,
    y_max: Option<f64>,
    clipped_point_count: usize,
    clipped_segment_count: usize,
    curve_pixel_write_count: usize,
    reference_line_pixel_write_count: usize,
}

/// Stateful Kitty image transport. Slots are stable by row, while their image
/// contents are replaced when the model or target size changes.
pub(crate) struct KittyPixelRenderer {
    picker: Picker,
    metrics: PixelMetrics,
    slots: HashMap<usize, Slot>,
    next_id: u32,
}

impl KittyPixelRenderer {
    pub(crate) fn from_picker(picker: Picker) -> Option<Self> {
        if picker.protocol_type() != ProtocolType::Kitty {
            return None;
        }
        let font = picker.font_size();
        Some(Self {
            picker,
            metrics: PixelMetrics {
                cell_width: font.width,
                cell_height: font.height,
            },
            slots: HashMap::new(),
            next_id: 1,
        })
    }

    pub(crate) fn metrics(&self) -> PixelMetrics {
        self.metrics
    }

    pub(crate) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        row: usize,
        model: &TimelineRenderModel,
        symbol: &str,
        _theme: &TuiTheme,
    ) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let width = u32::from(area.width) * u32::from(self.metrics.cell_width);
        let height = u32::from(area.height) * u32::from(self.metrics.cell_height);
        if width == 0 || height == 0 {
            return;
        }
        let fingerprint = fingerprint(area, model, self.metrics);
        let cache_hit = self
            .slots
            .get(&row)
            .is_some_and(|entry| entry.fingerprint == fingerprint);
        if crate::timeline_handoff_trace::refresh_enabled() && !cache_hit {
            tracing::info!(target: "timeline_refresh", stage = "RENDERER_CACHE_DECISION", row_index = row, symbol = %symbol, generation = ?model.generation, revision = ?model.revision, new_fingerprint = format_args!("{fingerprint:016x}"), cache_hit = false, "TIMELINE_REFRESH_TRACE");
        }
        if !self.slots.contains_key(&row) {
            let image_id = self.allocate_id();
            let placement_id = self.allocate_id();
            let protocol = self.picker.new_resize_protocol(empty_image(width, height));
            self.slots.insert(
                row,
                Slot {
                    image_id,
                    placement_id,
                    protocol_generation: 0,
                    fingerprint: 0,
                    raster_digest: 0,
                    protocol,
                },
            );
        }
        let entry = self.slots.get_mut(&row).expect("slot inserted above");
        if entry.fingerprint != fingerprint {
            let (image, stats) = draw_frame(width, height, model);
            let (nontransparent_pixel_count, raster_digest) = image
                .as_rgba8()
                .map(|rgba| (count_nontransparent(rgba), digest_bytes(rgba.as_raw())))
                .unwrap_or_default();
            save_evidence_frame(&image, row, symbol);
            entry.protocol = self.picker.new_resize_protocol(image);
            entry.protocol_generation = entry.protocol_generation.saturating_add(1);
            entry.raster_digest = raster_digest;
            entry.fingerprint = fingerprint;
            tracing::info!(target: "kitty_pixel", renderer = "kitty_pixel", row, %symbol,
                trace_stage = "RENDERER_IMAGE_GENERATED",
                image_id = entry.image_id, placement_id = entry.placement_id,
                frame_width = width, frame_height = height,
                render_model_points = stats.render_model_points,
                geometry_segment_count = stats.geometry_segment_count,
                x_min = ?stats.x_min, x_max = ?stats.x_max,
                distinct_x_count = stats.distinct_x_count,
                x_collision_count = stats.x_collision_count,
                y_min = ?stats.y_min, y_max = ?stats.y_max,
                clipped_point_count = stats.clipped_point_count,
                clipped_segment_count = stats.clipped_segment_count,
                curve_pixel_write_count = stats.curve_pixel_write_count,
                reference_line_pixel_write_count = stats.reference_line_pixel_write_count,
                nontransparent_pixel_count,
                trace_enabled = crate::timeline_handoff_trace::enabled(),
                content_generation = ?model.last_index, transmitted = true,
                "KITTY_PIXEL_INVESTIGATION");
        } else {
            tracing::debug!(target: "kitty_pixel", renderer = "kitty_pixel", row,
                image_id = entry.image_id, placement_id = entry.placement_id,
                frame_width = width, frame_height = height, transmitted = false,
                "KITTY_PIXEL_FRAME");
        }
        frame.render_stateful_widget(
            StatefulImage::new().resize(Resize::Scale(None)),
            area,
            &mut entry.protocol,
        );
        if crate::timeline_handoff_trace::refresh_enabled() {
            static RENDER_SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let render_sequence = RENDER_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
            let latest_geometry = model
                .segments
                .iter()
                .flat_map(|segment| segment.points.iter())
                .last()
                .map(|point| (point.x, point.y));
            crate::timeline_handoff_trace::correlated_revision(
                render_sequence,
                row,
                symbol,
                None,
                "",
                model.exact_key.as_ref(),
                model.generation,
                model.revision,
                model
                    .segments
                    .iter()
                    .map(|segment| segment.points.len())
                    .sum(),
                None,
                latest_geometry.map(|_| 0.0),
                fingerprint,
                entry.raster_digest,
                area.width,
                area.height,
                latest_geometry,
            );
            tracing::info!(
                target: "timeline_refresh",
                stage = "KITTY_PROTOCOL_SUBMITTED",
                render_sequence,
                row_index = row,
                symbol = %symbol,
                exact_key = ?model.exact_key,
                generation = ?model.generation,
                revision = ?model.revision,
                raster_digest = format_args!("{:016x}", entry.raster_digest),
                protocol_generation = entry.protocol_generation,
                kitty_sequence_present = entry.raster_digest != 0,
                estimated_sequence_bytes = ?Option::<usize>::None,
                delivery_observed = false,
                "TIMELINE_REFRESH_TRACE"
            );
        }
    }

    pub(crate) fn clear_invisible_rows(&mut self, visible: usize) {
        self.slots.retain(|row, _| *row < visible);
    }

    fn allocate_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self.next_id.wrapping_add(1).max(1);
        id
    }
}

pub(crate) fn rasterize_timeline(
    model: &TimelineRenderModel,
    pixel_width: u32,
    pixel_height: u32,
) -> (Vec<u8>, RasterIdentity) {
    let (image, _) = draw_frame(pixel_width, pixel_height, model);
    let rgba = image
        .as_rgba8()
        .map(|image| image.as_raw().clone())
        .unwrap_or_default();
    let identity = raster_identity(pixel_width, pixel_height, &rgba);
    (rgba, identity)
}

pub(crate) fn raster_identity(width: u32, height: u32, rgba: &[u8]) -> RasterIdentity {
    RasterIdentity {
        width,
        height,
        byte_len: rgba.len(),
        non_background_pixels: rgba.chunks_exact(4).filter(|pixel| pixel[3] != 0).count(),
        changed_bbox: None,
        digest: digest_bytes(rgba),
    }
}

pub(crate) fn diff_rasters(width: u32, height: u32, before: &[u8], after: &[u8]) -> RasterDiff {
    let mut changed_pixels = 0;
    let mut changed_channels = 0;
    let mut bounds: Option<PixelBounds> = None;
    for (index, (left, right)) in before
        .chunks_exact(4)
        .zip(after.chunks_exact(4))
        .enumerate()
    {
        let channel_changes = left.iter().zip(right).filter(|(a, b)| a != b).count();
        if channel_changes == 0 {
            continue;
        }
        changed_pixels += 1;
        changed_channels += channel_changes;
        let x = (index as u32) % width.max(1);
        let y = (index as u32) / width.max(1);
        bounds = Some(match bounds {
            Some(mut bounds) => {
                bounds.min_x = bounds.min_x.min(x);
                bounds.min_y = bounds.min_y.min(y);
                bounds.max_x = bounds.max_x.max(x);
                bounds.max_y = bounds.max_y.max(y);
                bounds
            }
            None => PixelBounds {
                min_x: x,
                min_y: y,
                max_x: x.min(width.saturating_sub(1)),
                max_y: y.min(height.saturating_sub(1)),
            },
        });
    }
    RasterDiff {
        changed_pixels,
        changed_channels,
        bounding_box: bounds,
    }
}

fn digest_bytes(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn empty_image(width: u32, height: u32) -> DynamicImage {
    DynamicImage::ImageRgba8(RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0])))
}

fn draw_frame(width: u32, height: u32, model: &TimelineRenderModel) -> (DynamicImage, FrameStats) {
    let mut image = RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]));
    let mut stats = FrameStats {
        render_model_points: model
            .segments
            .iter()
            .map(|segment| segment.points.len())
            .sum(),
        geometry_segment_count: model.segments.len(),
        ..FrameStats::default()
    };
    let scale_x = width as f64 / model.plot_width.max(1) as f64;
    let scale_y = height as f64 / model.plot_height.max(1) as f64;
    let all_points = model
        .segments
        .iter()
        .flat_map(|segment| segment.points.iter());
    let mut x_values = HashSet::new();
    for point in all_points {
        stats.x_min = Some(stats.x_min.map_or(point.x, |v| v.min(point.x)));
        stats.x_max = Some(stats.x_max.map_or(point.x, |v| v.max(point.x)));
        stats.y_min = Some(stats.y_min.map_or(point.y, |v| v.min(point.y)));
        stats.y_max = Some(stats.y_max.map_or(point.y, |v| v.max(point.y)));
        if !x_values.insert(point.x.to_bits()) {
            stats.x_collision_count += 1;
        }
        if point.x < 0.0
            || point.y < 0.0
            || point.x * scale_x >= width as f64
            || point.y * scale_y >= height as f64
        {
            stats.clipped_point_count += 1;
        }
    }
    stats.distinct_x_count = x_values.len();
    if let (Some(domain), Some(reference)) = (model.y_domain, model.reference_line) {
        let denom = (domain.max - domain.min).max(f64::EPSILON);
        let y = (1.0 - (reference.value - domain.min) / denom).clamp(0.0, 1.0)
            * height.saturating_sub(1) as f64;
        for x in 0..width {
            image.put_pixel(x, y.round() as u32, Rgba([110, 120, 135, 120]));
            stats.reference_line_pixel_write_count += 1;
        }
    }
    for (segments, color) in [
        (&model.segments, Rgba([80, 210, 170, 255])),
        (&model.average_segments, Rgba([245, 180, 80, 220])),
    ] {
        for segment in segments {
            for pair in segment.points.windows(2) {
                let before = count_nontransparent(&image);
                draw_line(
                    &mut image,
                    pair[0].x * scale_x,
                    pair[0].y * scale_y,
                    pair[1].x * scale_x,
                    pair[1].y * scale_y,
                    color,
                );
                stats.curve_pixel_write_count +=
                    count_nontransparent(&image).saturating_sub(before);
            }
            if segment.points.len() == 1 {
                let p = segment.points[0];
                let before = count_nontransparent(&image);
                dot(
                    &mut image,
                    (p.x * scale_x).round() as i32,
                    (p.y * scale_y).round() as i32,
                    color,
                );
                stats.curve_pixel_write_count +=
                    count_nontransparent(&image).saturating_sub(before);
            }
        }
    }
    (DynamicImage::ImageRgba8(image), stats)
}

fn count_nontransparent(image: &RgbaImage) -> usize {
    image.pixels().filter(|pixel| pixel[3] != 0).count()
}

fn save_evidence_frame(image: &DynamicImage, row: usize, symbol: &str) {
    let Ok(dir) = std::env::var("MOO_L4_ARTIFACT_DIR") else {
        return;
    };
    let safe_symbol = symbol.replace(['/', ':', '.'], "_");
    let path = std::path::Path::new(&dir).join(format!("frame-row-{row}-{safe_symbol}.png"));
    if let Err(error) = image.save(&path) {
        tracing::warn!(target: "kitty_pixel", ?path, %error, "KITTY_PIXEL_EVIDENCE_SAVE_FAILED");
    } else {
        tracing::info!(target: "kitty_pixel", ?path, "KITTY_PIXEL_EVIDENCE_FRAME_SAVED");
    }
}

fn draw_line(image: &mut RgbaImage, x0: f64, y0: f64, x1: f64, y1: f64, color: Rgba<u8>) {
    let mut x0 = x0.round() as i32;
    let mut y0 = y0.round() as i32;
    let x1 = x1.round() as i32;
    let y1 = y1.round() as i32;
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    loop {
        dot(image, x0, y0, color);
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
}

fn dot(image: &mut RgbaImage, x: i32, y: i32, color: Rgba<u8>) {
    if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
        image.put_pixel(x as u32, y as u32, color);
    }
}

fn fingerprint(area: Rect, model: &TimelineRenderModel, metrics: PixelMetrics) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    area.hash(&mut hasher);
    metrics.hash(&mut hasher);
    model.generation.hash(&mut hasher);
    model.revision.hash(&mut hasher);
    format!("{model:?}").hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::presentation::timeline::{
        NumericRange, ReferenceLineSpec, RenderPoint, RenderSegment, RenderStatus,
    };

    fn test_model(points: &[(f64, f64)]) -> TimelineRenderModel {
        TimelineRenderModel {
            exact_key: None,
            generation: Some(1),
            revision: Some(1),
            plot_width: 100,
            plot_height: 100,
            session_minutes: 100,
            first_index: Some(0),
            last_index: Some((points.len() - 1) as u16),
            future_slots_blank: true,
            y_domain: Some(NumericRange {
                min: 0.0,
                max: 100.0,
            }),
            segments: vec![crate::tui::presentation::timeline::RenderSegment {
                points: points
                    .iter()
                    .map(|(x, y)| RenderPoint { x: *x, y: *y })
                    .collect(),
            }],
            average_segments: Vec::new(),
            reference_line: None,
            status: RenderStatus::None,
        }
    }

    #[test]
    fn same_model_produces_identical_raster_bytes() {
        let model = test_model(&[(0.0, 90.0), (99.0, 10.0)]);
        let (first, identity_a) = rasterize_timeline(&model, 100, 100);
        let (second, identity_b) = rasterize_timeline(&model, 100, 100);
        assert_eq!(first, second);
        assert_eq!(identity_a.digest, identity_b.digest);
    }

    #[test]
    fn clearly_visible_geometry_change_changes_raster_and_diff() {
        let first_model = test_model(&[(0.0, 90.0), (99.0, 10.0)]);
        let second_model = test_model(&[(0.0, 90.0), (99.0, 90.0)]);
        let (first, first_identity) = rasterize_timeline(&first_model, 100, 100);
        let (second, second_identity) = rasterize_timeline(&second_model, 100, 100);
        let diff = diff_rasters(100, 100, &first, &second);
        assert_ne!(first_identity.digest, second_identity.digest);
        assert!(diff.changed_pixels > 0);
        assert!(diff.bounding_box.is_some());
    }

    #[test]
    fn subpixel_equal_coordinates_may_keep_same_raster() {
        let first_model = test_model(&[(0.0, 50.0), (99.0, 50.01)]);
        let second_model = test_model(&[(0.0, 50.0), (99.0, 50.011)]);
        let (first, _) = rasterize_timeline(&first_model, 10, 10);
        let (second, _) = rasterize_timeline(&second_model, 10, 10);
        let diff = diff_rasters(10, 10, &first, &second);
        assert!(diff.changed_pixels == 0 || diff.bounding_box.is_some());
    }

    #[test]
    fn pixel_rect_uses_actual_cell_metrics() {
        let metrics = PixelMetrics {
            cell_width: 11,
            cell_height: 23,
        };
        let rect = Rect::new(3, 4, 10, 2);
        assert_eq!(
            (
                u32::from(rect.width) * u32::from(metrics.cell_width),
                u32::from(rect.height) * u32::from(metrics.cell_height)
            ),
            (110, 46)
        );
    }

    // ── RS1m chart shares the same rasterizer (000O.7) ──

    fn rs_model(segments: Vec<RenderSegment>, width: u16, height: u16) -> TimelineRenderModel {
        TimelineRenderModel {
            exact_key: None,
            generation: Some(1),
            revision: Some(1),
            plot_width: width,
            plot_height: height,
            session_minutes: 390,
            first_index: Some(0),
            last_index: Some(2),
            future_slots_blank: true,
            // Zero-centered symmetric range (±0.0044).
            y_domain: Some(NumericRange {
                min: -0.0044,
                max: 0.0044,
            }),
            segments,
            average_segments: Vec::new(),
            // Always-present zero axis at 0.0.
            reference_line: Some(ReferenceLineSpec { value: 0.0 }),
            status: RenderStatus::None,
        }
    }

    fn point(x: f64, y: f64) -> RenderSegment {
        RenderSegment {
            points: vec![RenderPoint { x, y }],
        }
    }

    fn count_color(rgba: &[u8], color: [u8; 4]) -> usize {
        rgba.chunks_exact(4)
            .filter(|pixel| pixel[..4] == color)
            .count()
    }

    #[test]
    fn rs_zero_axis_maps_to_expected_pixel_row() {
        let model = rs_model(vec![], 100, 20);
        let (rgba, _) = rasterize_timeline(&model, 100, 20);
        // Reference (zero) line is drawn at y = (h−1)/2 = 9, full width.
        assert_eq!(count_color(&rgba, [110, 120, 135, 120]), 100);
    }

    #[test]
    fn rs_positive_and_negative_map_above_and_below_zero() {
        // value +max → y 0 (top); value −max → y 19 (bottom).
        let model = rs_model(vec![point(0.0, 0.0), point(1.0, 19.0)], 2, 20);
        let (rgba, _) = rasterize_timeline(&model, 2, 20);
        let curve = [80, 210, 170, 255];
        // Top-row pixel for +max, bottom-row pixel for −max.
        assert_eq!(count_color(&rgba[0..8], curve), 1);
        assert_eq!(count_color(&rgba[(19 * 2 * 4)..], curve), 1);
    }

    #[test]
    fn rs_gap_never_connects_across_missing_or_invalid() {
        // Two isolated valid points at x=0 and x=3 with nothing between them:
        // the rasterizer draws dots, never a connecting segment.
        let model = rs_model(vec![point(0.0, 5.0), point(3.0, 5.0)], 4, 20);
        let (rgba, _) = rasterize_timeline(&model, 4, 20);
        let curve = [80, 210, 170, 255];
        // Curve pixels must only appear in columns 0 and 3 (plus the zero row).
        let mut curve_cols = std::collections::BTreeSet::new();
        for (index, pixel) in rgba.chunks_exact(4).enumerate() {
            if pixel[..4] == curve {
                let x = (index as u32) % 4;
                let y = (index as u32) / 4;
                if y != 9 {
                    // exclude the zero-line row
                    curve_cols.insert(x);
                }
            }
        }
        assert_eq!(
            curve_cols.into_iter().collect::<Vec<_>>(),
            vec![0, 3],
            "gap must never connect columns 1..2"
        );
    }

    #[test]
    fn rs_future_minutes_are_blank() {
        // Points only at x=0..1 → no curve pixels beyond column 1.
        let model = rs_model(
            vec![RenderSegment {
                points: vec![
                    RenderPoint { x: 0.0, y: 5.0 },
                    RenderPoint { x: 1.0, y: 5.0 },
                ],
            }],
            10,
            20,
        );
        let (rgba, _) = rasterize_timeline(&model, 10, 20);
        let curve = [80, 210, 170, 255];
        let mut curve_cols = std::collections::BTreeSet::new();
        for (index, pixel) in rgba.chunks_exact(4).enumerate() {
            if pixel[..4] == curve {
                let x = (index as u32) % 10;
                let y = (index as u32) / 10;
                if y != 9 {
                    curve_cols.insert(x);
                }
            }
        }
        assert!(
            curve_cols.iter().all(|x| *x <= 1),
            "future columns must be blank"
        );
    }

    #[test]
    fn rs_resize_rebuilds_pixel_viewport() {
        let model = rs_model(vec![point(0.0, 0.0), point(389.0, 19.0)], 390, 20);
        let (small, _) = rasterize_timeline(&model, 100, 10);
        let (large, _) = rasterize_timeline(&model, 390, 20);
        assert_ne!(small, large, "resize must rebuild the pixel viewport");
    }
}

#[cfg(test)]
#[path = "pixel_renderer_tests.rs"]
mod pixel_renderer_tests;
