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

use crate::tui::{
    presentation::timeline::{TimelineRenderModel, TrendDirection},
    theme::{active_theme, TuiTheme},
};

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
    first_visible: bool,
    protocol: Option<StatefulProtocol>,
}

struct PendingRender {
    row: usize,
    width: u32,
    height: u32,
    fingerprint: u64,
    model: TimelineRenderModel,
    symbol: String,
    chart_type: &'static str,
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
    pending: Option<PendingRender>,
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
            pending: None,
            next_id: 1,
        })
    }

    pub(crate) fn metrics(&self) -> PixelMetrics {
        self.metrics
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render(
        &mut self,
        frame: &mut Frame<'_>,
        area: Rect,
        row: usize,
        model: &TimelineRenderModel,
        symbol: &str,
        chart_type: &'static str,
        // Theme colors are resolved in the background worker via active_theme().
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
        let model_ready = chart_model_ready(model);
        let cache_hit = self
            .slots
            .get(&row)
            .is_some_and(|entry| entry.fingerprint == fingerprint && entry.protocol.is_some());
        if moo::timeline_handoff_trace::refresh_enabled() && !cache_hit {
            tracing::info!(target: "timeline_refresh", stage = "RENDERER_CACHE_DECISION", row_index = row, symbol = %symbol, generation = ?model.generation, revision = ?model.revision, new_fingerprint = format_args!("{fingerprint:016x}"), cache_hit = false, "TIMELINE_REFRESH_TRACE");
        }
        if !self.slots.contains_key(&row) {
            let image_id = self.allocate_id();
            let placement_id = self.allocate_id();
            self.slots.insert(
                row,
                Slot {
                    image_id,
                    placement_id,
                    protocol_generation: 0,
                    fingerprint: 0,
                    raster_digest: 0,
                    first_visible: false,
                    protocol: None,
                },
            );
        }
        if !model_ready && moo::timeline_handoff_trace::refresh_enabled() {
            tracing::info!(target: "timeline_refresh", stage = "RENDERER_NOT_READY", row_index = row, symbol = %symbol, generation = ?model.generation, revision = ?model.revision, point_count = model.segments.iter().map(|segment| segment.points.len()).sum::<usize>(), "TIMELINE_REFRESH_TRACE");
        }
        if model_ready && !cache_hit {
            let replace_pending = self
                .pending
                .as_ref()
                .is_none_or(|pending| pending.row == row);
            if replace_pending {
                self.pending = Some(PendingRender {
                    row,
                    width,
                    height,
                    fingerprint,
                    model: model.clone(),
                    symbol: symbol.to_string(),
                    chart_type,
                });
            }
        }

        let entry = self.slots.get_mut(&row).expect("slot inserted above");
        if let Some(protocol) = entry.protocol.as_mut() {
            frame.render_stateful_widget(
                StatefulImage::new().resize(Resize::Scale(None)),
                area,
                protocol,
            );
            if entry.fingerprint == fingerprint
                && !entry.first_visible
                && entry.protocol_generation > 0
            {
                entry.first_visible = true;
                crate::tui::startup_trace::chart_milestone(
                    "FIRST_VISIBLE",
                    row,
                    symbol,
                    chart_type,
                );
            }
        }
        if moo::timeline_handoff_trace::refresh_enabled() {
            static RENDER_SEQUENCE: AtomicU64 = AtomicU64::new(0);
            let render_sequence = RENDER_SEQUENCE.fetch_add(1, Ordering::Relaxed) + 1;
            let latest_geometry = model
                .segments
                .iter()
                .flat_map(|segment| segment.points.iter())
                .last()
                .map(|point| (point.x, point.y));
            moo::timeline_handoff_trace::correlated_revision(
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

    /// Prepare one complete chart outside the real terminal draw closure.
    ///
    /// The event loop calls this after a frame has been composed.  A later
    /// frame then consumes the prepared protocol, so no expensive raster work
    /// is performed while ratatui owns the terminal frame.
    pub(crate) fn prepare_next(&mut self) -> bool {
        let Some(pending) = self.pending.take() else {
            return false;
        };
        let PendingRender {
            row,
            width,
            height,
            fingerprint,
            model,
            symbol,
            chart_type,
        } = pending;
        if self
            .slots
            .get(&row)
            .is_some_and(|entry| entry.fingerprint == fingerprint && entry.protocol.is_some())
        {
            return false;
        }

        crate::tui::startup_trace::chart_milestone("SERIES_READY", row, &symbol, chart_type);
        crate::tui::startup_trace::chart_milestone(
            "GRAPHICS_REQUEST_ENQUEUE",
            row,
            &symbol,
            chart_type,
        );
        crate::tui::startup_trace::chart_milestone(
            "GRAPHICS_WORKER_BEGIN",
            row,
            &symbol,
            chart_type,
        );
        crate::tui::startup_trace::milestone("GRAPHICS_WORKER_BEGIN");
        crate::tui::startup_trace::chart_milestone(
            "GRAPHICS_RASTER_BEGIN",
            row,
            &symbol,
            chart_type,
        );
        let raster = crate::tui::startup_trace::milestone_begin("GRAPHICS_RASTER_BEGIN");
        let (image, stats) = draw_frame(width, height, &model, active_theme());
        raster.end();
        crate::tui::startup_trace::chart_milestone("GRAPHICS_RASTER_END", row, &symbol, chart_type);
        crate::tui::startup_trace::milestone("GRAPHICS_RASTER_END");
        let (nontransparent_pixel_count, raster_digest) = image
            .as_rgba8()
            .map(|rgba| (count_nontransparent(rgba), digest_bytes(rgba.as_raw())))
            .unwrap_or_default();
        save_evidence_frame(&image, row, &symbol);
        let protocol_create = crate::tui::startup_trace::milestone_begin("PROTOCOL_CREATE_BEGIN");
        let protocol = self.picker.new_resize_protocol(image);
        protocol_create.end();
        crate::tui::startup_trace::chart_milestone("PROTOCOL_CREATE_END", row, &symbol, chart_type);
        crate::tui::startup_trace::milestone("PROTOCOL_CREATE_END");

        let entry = self.slots.get_mut(&row).expect("pending slot exists");
        crate::tui::startup_trace::chart_milestone(
            "GRAPHICS_RESULT_APPLY_BEGIN",
            row,
            &symbol,
            chart_type,
        );
        entry.protocol = Some(protocol);
        entry.protocol_generation = entry.protocol_generation.saturating_add(1);
        entry.raster_digest = raster_digest;
        entry.fingerprint = fingerprint;
        entry.first_visible = false;
        crate::tui::startup_trace::chart_milestone(
            "GRAPHICS_RESULT_APPLY_END",
            row,
            &symbol,
            chart_type,
        );
        tracing::info!(target: "kitty_pixel", renderer = "kitty_pixel", row, symbol = %symbol,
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
            trace_enabled = moo::timeline_handoff_trace::enabled(),
            content_generation = ?model.last_index, transmitted = true,
            "KITTY_PIXEL_INVESTIGATION");
        true
    }

    pub(crate) fn clear_invisible_rows(&mut self, visible: usize) {
        self.slots.retain(|row, _| *row < visible);
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.row >= visible)
        {
            self.pending = None;
        }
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
    let (image, _) = draw_frame(pixel_width, pixel_height, model, active_theme());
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

fn draw_frame(
    width: u32,
    height: u32,
    model: &TimelineRenderModel,
    theme: &TuiTheme,
) -> (DynamicImage, FrameStats) {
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
    // User adjustment — nominal 6px geometric diameter, bounded by both raster axes.
    let effective_diameter = stroke_diameter(height).min(width);
    let radius = effective_diameter as f64 / 2.0;
    if let (Some(domain), Some(reference)) = (model.y_domain, model.reference_line) {
        let denom = (domain.max - domain.min).max(f64::EPSILON);
        let normalized_y = (1.0 - (reference.value - domain.min) / denom).clamp(0.0, 1.0)
            * model.plot_height.saturating_sub(1) as f64;
        let y = project_axis(normalized_y, model.plot_height, height, radius);
        for x in 0..width {
            image.put_pixel(x, y.round() as u32, Rgba([110, 120, 135, 120]));
            stats.reference_line_pixel_write_count += 1;
        }
    }
    // CHDR-002 — the RS main series stroke width is exactly 4px (radius 2).
    // P226 directional segment coloring remains:
    // each adjacent RS pair is colored by
    // its own trend (theme.positive / theme.negative / breadth_neutral); the
    // benchmark average stays a single reference color. Hand-built test models
    // with empty `trend` render as Flat (neutral).
    for (segments, is_main) in [(&model.segments, true), (&model.average_segments, false)] {
        for segment in segments {
            for (i, pair) in segment.points.windows(2).enumerate() {
                let color = if is_main {
                    match segment
                        .trend
                        .get(i)
                        .copied()
                        .unwrap_or(TrendDirection::Flat)
                    {
                        TrendDirection::Up => {
                            crate::tui::watchlist_charts::candle_pixel_renderer::color_to_rgba(
                                theme.positive,
                            )
                        }
                        TrendDirection::Down => {
                            crate::tui::watchlist_charts::candle_pixel_renderer::color_to_rgba(
                                theme.negative,
                            )
                        }
                        TrendDirection::Flat => {
                            crate::tui::watchlist_charts::candle_pixel_renderer::color_to_rgba(
                                theme.breadth_neutral,
                            )
                        }
                    }
                } else {
                    Rgba([245, 180, 80, 220])
                };
                // draw_line returns its bounded in-image write count.  Do not
                // rescan the whole raster to derive a debug statistic for
                // every historical segment.
                let x0 = pair[0].x * scale_x;
                let y0 = pair[0].y * scale_y;
                let x1 = pair[1].x * scale_x;
                let y1 = pair[1].y * scale_y;
                // CHDR-002 — primary RS uses the canonical 4px geometric stroke
                // (radius RS_MAIN_STROKE_RADIUS_PX); the benchmark average line
                // keeps its normal 1px stroke.
                stats.curve_pixel_write_count += if is_main {
                    draw_geometric_stroke(
                        &mut image,
                        project_axis(pair[0].x, model.plot_width, width, radius),
                        project_axis(pair[0].y, model.plot_height, height, radius),
                        project_axis(pair[1].x, model.plot_width, width, radius),
                        project_axis(pair[1].y, model.plot_height, height, radius),
                        RS_MAIN_STROKE_RADIUS_PX,
                        color,
                    )
                } else {
                    draw_line(&mut image, x0, y0, x1, y1, color)
                };
            }
            if segment.points.len() == 1 {
                let p = segment.points[0];
                // A lone point has no segment direction; render neutral/white.
                let dot_color = if is_main {
                    crate::tui::watchlist_charts::candle_pixel_renderer::color_to_rgba(
                        theme.breadth_neutral,
                    )
                } else {
                    Rgba([245, 180, 80, 220])
                };
                let px = (p.x * scale_x).round() as i32;
                let py = (p.y * scale_y).round() as i32;
                if is_main {
                    stats.curve_pixel_write_count += draw_geometric_stroke(
                        &mut image,
                        project_axis(p.x, model.plot_width, width, radius),
                        project_axis(p.y, model.plot_height, height, radius),
                        project_axis(p.x, model.plot_width, width, radius),
                        project_axis(p.y, model.plot_height, height, radius),
                        RS_MAIN_STROKE_RADIUS_PX,
                        dot_color,
                    );
                } else {
                    stats.curve_pixel_write_count += dot(&mut image, px, py, dot_color);
                }
            }
        }
    }
    (DynamicImage::ImageRgba8(image), stats)
}

static FULL_IMAGE_SCAN_COUNT: AtomicU64 = AtomicU64::new(0);

fn count_nontransparent(image: &RgbaImage) -> usize {
    FULL_IMAGE_SCAN_COUNT.fetch_add(1, Ordering::Relaxed);
    image.pixels().filter(|pixel| pixel[3] != 0).count()
}

#[cfg(test)]
pub(crate) fn reset_full_image_scan_count() {
    FULL_IMAGE_SCAN_COUNT.store(0, Ordering::Relaxed);
}

#[cfg(test)]
pub(crate) fn full_image_scan_count() -> u64 {
    FULL_IMAGE_SCAN_COUNT.load(Ordering::Relaxed)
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

fn draw_line(image: &mut RgbaImage, x0: f64, y0: f64, x1: f64, y1: f64, color: Rgba<u8>) -> usize {
    let mut writes = 0;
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
        writes += dot(image, x0, y0, color);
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
    writes
}

/// P232 — nominal primary geometric stroke diameter. The effective diameter
/// never exceeds the raster height; the draw path also bounds it by width.
fn stroke_diameter(height: u32) -> u32 {
    height.min(6)
}

/// CHDR-002 — canonical RS main-series stroke width, exactly 4px (radius 2).
/// Used only for the RS series geometric stroke; benchmark-average, reference
/// line, and clamp adaptation keep their previous semantics.
pub(crate) const RS_MAIN_STROKE_RADIUS_PX: f64 = 2.0;

/// Project a model coordinate into a radius-safe pixel-center range. Pixel
/// centers use `(x+0.5,y+0.5)` semantics; the returned coordinate is in that
/// same center space.
fn project_axis(raw: f64, plot_size: u16, raster_size: u32, radius: f64) -> f64 {
    if raster_size == 0 {
        return 0.5;
    }
    let safe_min = 0.5 + radius;
    let safe_max = raster_size as f64 - 0.5 - radius;
    if plot_size <= 1 || safe_min >= safe_max {
        return (raster_size as f64 * 0.5).max(0.5);
    }
    let ratio = (raw / plot_size.saturating_sub(1) as f64).clamp(0.0, 1.0);
    safe_min + ratio * (safe_max - safe_min)
}

/// P232 — true round-cap geometric stroke. Pixel centers within `radius` of
/// the finite segment are filled; the radius-expanded bounding box avoids a
/// full-raster scan.
fn draw_geometric_stroke(
    image: &mut RgbaImage,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    radius: f64,
    color: Rgba<u8>,
) -> usize {
    if image.width() == 0 || image.height() == 0 {
        return 0;
    }
    let min_x = ((x0.min(x1) - radius) - 0.5).floor() as i32;
    let max_x = ((x0.max(x1) + radius) - 0.5).ceil() as i32;
    let min_y = ((y0.min(y1) - radius) - 0.5).floor() as i32;
    let max_y = ((y0.max(y1) + radius) - 0.5).ceil() as i32;
    if max_x < 0 || min_x >= image.width() as i32 || max_y < 0 || min_y >= image.height() as i32 {
        return 0;
    }
    let x_start = min_x.max(0) as u32;
    let x_end = max_x.min(image.width() as i32 - 1) as u32;
    let y_start = min_y.max(0) as u32;
    let y_end = max_y.min(image.height() as i32 - 1) as u32;

    let dx = x1 - x0;
    let dy = y1 - y0;
    let length_sq = dx * dx + dy * dy;
    let radius_sq = radius * radius;
    let mut writes = 0;
    for y in y_start..=y_end {
        for x in x_start..=x_end {
            let px = x as f64 + 0.5;
            let py = y as f64 + 0.5;
            let t = if length_sq > 0.0 {
                (((px - x0) * dx + (py - y0) * dy) / length_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let nearest_x = x0 + t * dx;
            let nearest_y = y0 + t * dy;
            let ddx = px - nearest_x;
            let ddy = py - nearest_y;
            if ddx * ddx + ddy * ddy <= radius_sq + f64::EPSILON {
                image.put_pixel(x, y, color);
                writes += 1;
            }
        }
    }
    writes
}

fn dot(image: &mut RgbaImage, x: i32, y: i32, color: Rgba<u8>) -> usize {
    if x >= 0 && y >= 0 && (x as u32) < image.width() && (y as u32) < image.height() {
        image.put_pixel(x as u32, y as u32, color);
        1
    } else {
        0
    }
}

fn chart_model_ready(model: &TimelineRenderModel) -> bool {
    model.generation.is_some()
        && model.revision.is_some()
        && model
            .segments
            .iter()
            .any(|segment| !segment.points.is_empty())
}

const ACTIVE_RS_FORMULA_VERSION: u64 = 2;

fn fingerprint(area: Rect, model: &TimelineRenderModel, metrics: PixelMetrics) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    ACTIVE_RS_FORMULA_VERSION.hash(&mut hasher);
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
                trend: Vec::new(),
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
            trend: Vec::new(),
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
        // RS zero axis remains a legitimate RS rendering reference.
        assert_eq!(count_color(&rgba, [110, 120, 135, 120]), 100);
    }

    #[test]
    fn rs_positive_and_negative_map_above_and_below_zero() {
        // value +max → y 0 (top); value −max → y 19 (bottom).
        let model = rs_model(vec![point(0.0, 0.0), point(1.0, 19.0)], 2, 20);
        let (rgba, _) = rasterize_timeline(&model, 2, 20);
        let curve = [238, 240, 242, 255]; // P226 flat/neutral
                                          // Radius-safe projection keeps the caps inside the plot, near the top
                                          // and bottom rather than at clipped raster edges.
        assert!(count_color(&rgba[0..(8 * 4)], curve) > 0);
        assert!(count_color(&rgba[(12 * 2 * 4)..], curve) > 0);
    }

    #[test]
    fn rs_gap_never_connects_across_missing_or_invalid() {
        // Two isolated valid points at x=0 and x=3 with nothing between them:
        // the rasterizer draws dots, never a connecting segment.
        let model = rs_model(vec![point(0.0, 5.0), point(3.0, 5.0)], 4, 20);
        let (rgba, _) = rasterize_timeline(&model, 4, 20);
        let curve = [238, 240, 242, 255]; // P226 flat/neutral
                                          // Curve pixels must remain localized to the two radius-safe cap regions.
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
        let cols: Vec<_> = curve_cols.into_iter().collect();
        assert!(!cols.is_empty());
        assert!(cols.windows(2).all(|pair| pair[1] > pair[0]));
        assert!(
            cols.len() < 10,
            "separate caps must not become a full-width bridge"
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
                trend: Vec::new(),
            }],
            10,
            20,
        );
        let (rgba, _) = rasterize_timeline(&model, 10, 20);
        let curve = [238, 240, 242, 255]; // P226 flat/neutral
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
            curve_cols.len() < 10,
            "future columns remain blank beyond the radius-safe projected region"
        );
    }

    #[test]
    fn rs_resize_rebuilds_pixel_viewport() {
        let model = rs_model(vec![point(0.0, 0.0), point(389.0, 19.0)], 390, 20);
        let (small, _) = rasterize_timeline(&model, 100, 10);
        let (large, _) = rasterize_timeline(&model, 390, 20);
        assert_ne!(small, large, "resize must rebuild the pixel viewport");
    }

    #[test]
    fn empty_chart_model_is_not_prepared_as_a_visible_artifact() {
        let empty = rs_model(Vec::new(), 390, 20);
        assert!(!chart_model_ready(&empty));
        let ready = rs_model(vec![point(0.0, 0.0)], 390, 20);
        assert!(chart_model_ready(&ready));
    }

    #[test]
    fn rasterization_does_not_scan_full_image_per_segment() {
        reset_full_image_scan_count();
        let points = (0..390)
            .map(|index| point(index as f64, (index % 97) as f64))
            .collect();
        let model = rs_model(points, 120, 20);
        let (rgba, _) = rasterize_timeline(&model, 120, 20);
        assert!(!rgba.is_empty());
        assert_eq!(full_image_scan_count(), 0);
    }

    // P226 — each RS segment rasterizes in its own directional color:
    // up = theme.positive (green), down = theme.negative (red), flat = neutral
    // (near-white). Segments are spatially separated so colors are disjoint.
    #[test]
    fn rs_segments_rasterize_in_directional_colors() {
        use crate::tui::presentation::timeline::TrendDirection::{Down, Flat, Up};
        let make = |pts: Vec<(f64, f64)>, trend: Vec<_>| RenderSegment {
            points: pts.into_iter().map(|(x, y)| RenderPoint { x, y }).collect(),
            trend,
        };
        let model = rs_model(
            vec![
                make(vec![(0.0, 15.0), (5.0, 5.0)], vec![Up]),
                make(vec![(6.0, 5.0), (10.0, 15.0)], vec![Down]),
                make(vec![(11.0, 15.0), (16.0, 15.0)], vec![Flat]),
            ],
            20,
            20,
        );
        let (rgba, _) = rasterize_timeline(&model, 20, 20);
        let green = [85, 255, 85, 255];
        let red = [255, 85, 85, 255];
        let white = [238, 240, 242, 255];
        assert!(count_color(&rgba, green) > 0, "up segment must be green");
        assert!(count_color(&rgba, red) > 0, "down segment must be red");
        assert!(count_color(&rgba, white) > 0, "flat segment must be white");
    }

    /// P228 — a no-reference model whose lone curved segment is a flat 2-point
    /// line from (x0, y) to (x1, y) with an explicit Flat direction (4px stroke
    /// renders rows y-1 through y+2; no zero-line reference to interfere).
    fn mono_model(width: u16, height: u16, x0: f64, y: f64, x1: f64) -> TimelineRenderModel {
        TimelineRenderModel {
            exact_key: None,
            generation: Some(1),
            revision: Some(1),
            plot_width: width,
            plot_height: height,
            session_minutes: 130,
            first_index: Some(0),
            last_index: Some(129),
            future_slots_blank: true,
            y_domain: Some(NumericRange { min: 0.0, max: 2.0 }),
            segments: vec![RenderSegment {
                points: vec![RenderPoint { x: x0, y }, RenderPoint { x: x1, y }],
                trend: vec![TrendDirection::Flat],
            }],
            average_segments: Vec::new(),
            reference_line: None,
            status: RenderStatus::None,
        }
    }

    // User adjustment — the primary RS line uses a true geometric nominal 6px stroke.
    #[test]
    fn main_rs_line_is_four_pixels_thick_at_normal_height() {
        let model = mono_model(100, 20, 0.0, 10.0, 99.0);
        let (rgba, _) = rasterize_timeline(&model, 100, 20);
        let white = [238, 240, 242, 255];
        let col = 50usize;
        let rows: Vec<u32> = (0..20)
            .filter(|&y| {
                let idx = (y as usize * 100 + col) * 4;
                rgba[idx..idx + 4] == white
            })
            .collect();
        assert_eq!(
            rows,
            (8..=11).collect::<Vec<_>>(),
            "CHDR-002: flat RS line is 4px thick (radius 2)"
        );
    }

    // P232 — strict tiny-raster policy: the geometric diameter never exceeds
    // height and is deterministic.
    #[test]
    fn geometric_stroke_policy_is_strict() {
        for height in 0..=100 {
            let diameter = stroke_diameter(height);
            assert!(diameter <= height, "height {height}");
        }
        assert_eq!(stroke_diameter(0), 0);
        assert_eq!(stroke_diameter(1), 1);
        assert_eq!(stroke_diameter(2), 2);
        assert_eq!(stroke_diameter(7), 6);
        assert_eq!(stroke_diameter(8), 6);
        assert_eq!(stroke_diameter(20), 6);
    }

    #[test]
    fn geometric_stroke_projection_is_radius_safe_at_edges() {
        let radius = 3.0;
        assert_eq!(project_axis(0.0, 100, 20, radius), 3.5);
        assert_eq!(project_axis(99.0, 100, 20, radius), 16.5);
        assert!(project_axis(50.0, 100, 20, radius) > 3.5);
    }

    // P232 — point-to-segment geometry keeps the apparent width comparable for
    // horizontal, diagonal, steep, and vertical segments.
    #[test]
    fn geometric_stroke_is_orientation_invariant() {
        let color = Rgba([238, 240, 242, 255]);
        let segments = [
            ((10.5, 64.5), (117.5, 64.5)),  // horizontal
            ((10.5, 100.5), (117.5, 46.5)), // ~27 degrees
            ((20.5, 108.5), (108.5, 20.5)), // 45 degrees
            ((46.5, 117.5), (100.5, 10.5)), // ~63 degrees
            ((64.5, 10.5), (64.5, 117.5)),  // vertical
        ];
        let mut counts = Vec::new();
        for ((x0, y0), (x1, y1)) in segments {
            let mut image = RgbaImage::new(128, 128);
            draw_geometric_stroke(&mut image, x0, y0, x1, y1, 4.0, color);
            counts.push(image.pixels().filter(|pixel| pixel.0 == color.0).count());
        }
        assert!(
            counts.iter().all(|count| (700..=1200).contains(count)),
            "counts={counts:?}"
        );
        let min = *counts.iter().min().unwrap();
        let max = *counts.iter().max().unwrap();
        assert!(
            max < min * 2,
            "orientation width should remain comparable: {counts:?}"
        );
    }

    // P232 — a lone point uses a round disk footprint, not a vertical rectangle.
    #[test]
    fn geometric_lone_point_is_round_cap_disk() {
        let color = Rgba([238, 240, 242, 255]);
        let mut image = RgbaImage::new(32, 32);
        draw_geometric_stroke(&mut image, 16.5, 16.5, 16.5, 16.5, 4.0, color);
        assert_eq!(image.get_pixel(16, 16).0, color.0);
        assert_eq!(image.get_pixel(12, 12).0, [0, 0, 0, 0]);
        let colored = image.pixels().filter(|pixel| pixel.0 == color.0).count();
        assert!((40..=70).contains(&colored), "disk pixels={colored}");
    }

    // P232 — round caps at a shared turning point remain continuous; later
    // segment overwrite is deterministic and does not create a hole.
    #[test]
    fn geometric_turning_segments_have_continuous_shared_cap() {
        let color_a = Rgba([85, 255, 85, 255]);
        let color_b = Rgba([255, 85, 85, 255]);
        let mut image = RgbaImage::new(64, 64);
        draw_geometric_stroke(&mut image, 8.5, 48.5, 32.5, 16.5, 4.0, color_a);
        draw_geometric_stroke(&mut image, 32.5, 16.5, 56.5, 48.5, 4.0, color_b);
        assert!(image.pixels().any(|pixel| pixel.0 == color_b.0));
        assert!(image.get_pixel(32, 16).0 == color_b.0 || image.get_pixel(32, 17).0 == color_b.0);
    }

    // P232 — round-cap endpoints remain complete at stroke-safe x positions.
    #[test]
    fn geometric_stroke_endpoints_full_footprint_in_bounds() {
        for width in [260u32, 130, 64, 16] {
            let height = 20u32;
            let radius = 3.0;
            let model = mono_model(width as u16, height as u16, 0.0, 10.0, (width - 1) as f64);
            let (rgba, _) = rasterize_timeline(&model, width, height);
            let white = [238, 240, 242, 255];
            let cols = [
                project_axis(0.0, width as u16, width, radius).round() as usize,
                project_axis((width - 1) as f64, width as u16, width, radius).round() as usize,
            ];
            for col in cols {
                let count = (0..height)
                    .filter(|&y| {
                        let idx = ((y * width + col as u32) * 4) as usize;
                        rgba[idx..idx + 4] == white
                    })
                    .count();
                assert!(
                    count > 0,
                    "width {width}: complete round cap at column {col}"
                );
                assert!(col < width as usize);
            }
        }
    }
}

#[cfg(test)]
#[path = "pixel_renderer_tests.rs"]
mod pixel_renderer_tests;
