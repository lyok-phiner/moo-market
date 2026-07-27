//! Async graphics runtime: offloads rasterize + protocol creation to a worker thread,
//! keeping the UI thread responsive. Uses generation IDs to discard stale results.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};
use std::thread;
use std::time::{Duration, Instant};

use super::backend::ChartGraphicsBackend;
use super::palette::ChartTheme;
use super::rasterizer::{rasterize_chart, ChartPixelPoint, ChartRasterRequest, RenderedChartImage};
use ratatui_image::{picker::Picker, protocol::Protocol, Resize};

/// Max frames per second for graphics rendering.
const MAX_GRAPHICS_FPS: u64 = 5;
/// Minimum interval between graphics render requests.
const GRAPHICS_MIN_INTERVAL: Duration = Duration::from_millis(1000 / MAX_GRAPHICS_FPS);
/// Debounce interval for resize events (reserved for future use).
#[allow(dead_code)]
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(150);

/// Unique generation ID per slot, incremented on each relevant change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphicsGeneration(pub u64);

/// Render key identifying a unique chart render state.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct GraphicsRenderKey {
    pub slot: usize,
    pub symbol: String,
    pub series_revision: u64,
    pub cell_width: u16,
    pub cell_height: u16,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub session_minutes: u16,
    pub session_date: i64,
    pub theme_revision: u64,
}

/// Request sent to the graphics worker.
pub struct GraphicsRequest {
    pub key: GraphicsRenderKey,
    pub generation: GraphicsGeneration,
    pub points: Vec<ChartPixelPoint>,
    pub previous_close: Option<f64>,
    pub theme: ChartTheme,
}

/// Result from the graphics worker.
pub enum GraphicsResult {
    Ready {
        key: GraphicsRenderKey,
        generation: GraphicsGeneration,
        rgba: RenderedChartImage,
        elapsed_us: u64,
    },
    Failed {
        key: GraphicsRenderKey,
        generation: GraphicsGeneration,
        error: String,
        elapsed_us: u64,
    },
}

/// Slot state tracking for the UI side.
pub struct SlotState {
    pub generation: GraphicsGeneration,
    pub pending_key: Option<GraphicsRenderKey>,
    pub ready_key: Option<GraphicsRenderKey>,
    pub ready_rgba: Option<RenderedChartImage>,
    pub protocol: Option<Protocol>,
    pub protocol_key: Option<GraphicsRenderKey>,
    pub last_backend: ChartGraphicsBackend,
    pub failure_cooldown_until: Option<Instant>,
}

impl SlotState {
    fn new() -> Self {
        Self {
            generation: GraphicsGeneration(0),
            pending_key: None,
            ready_key: None,
            ready_rgba: None,
            protocol: None,
            protocol_key: None,
            last_backend: ChartGraphicsBackend::UnicodeFallback,
            failure_cooldown_until: None,
        }
    }
}

/// The graphics runtime owns the worker thread and slot states.
pub struct GraphicsRuntime {
    request_tx: mpsc::SyncSender<GraphicsRequest>,
    result_rx: mpsc::Receiver<GraphicsResult>,
    stop: Arc<AtomicBool>,
    worker_handle: Option<thread::JoinHandle<()>>,
    slots: Vec<SlotState>,
    last_request_times: Vec<Instant>,
    picker: Option<Picker>,
    theme_revision: u64,
    protocol_create_count: u64,
    protocol_reuse_count: u64,
    requests_dropped: u64,
}

impl GraphicsRuntime {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        let (req_tx, req_rx) = mpsc::sync_channel::<GraphicsRequest>(8);
        let (res_tx, res_rx) = mpsc::sync_channel::<GraphicsResult>(8);
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = Arc::clone(&stop);

        let worker_handle = thread::Builder::new()
            .name("graphics-worker".into())
            .spawn(move || {
                graphics_worker_loop(req_rx, res_tx, worker_stop);
            })
            .ok();

        Self {
            request_tx: req_tx,
            result_rx: res_rx,
            stop,
            worker_handle,
            slots: (0..4).map(|_| SlotState::new()).collect(),
            // Permit the first request for every slot immediately; subsequent
            // requests are rate-limited independently per slot.
            last_request_times: vec![Instant::now() - GRAPHICS_MIN_INTERVAL; 4],
            picker: None,
            theme_revision: 0,
            protocol_create_count: 0,
            protocol_reuse_count: 0,
            requests_dropped: 0,
        }
    }

    /// Increment theme revision to invalidate all caches.
    /// Set the Picker after initialization (called once at startup).
    pub fn set_picker(&mut self, picker: Option<Picker>) {
        self.picker = picker;
    }

    pub fn bump_theme_revision(&mut self) {
        self.theme_revision = self.theme_revision.wrapping_add(1);
    }

    /// Request a graphics render for a slot. Returns true if the request was enqueued.
    #[allow(clippy::too_many_arguments)]
    pub fn request_render(
        &mut self,
        slot: usize,
        symbol: &str,
        series_revision: u64,
        points: &[ChartPixelPoint],
        previous_close: Option<f64>,
        cell_width: u16,
        cell_height: u16,
        pixel_width: u32,
        pixel_height: u32,
        session_minutes: u16,
        session_date: i64,
    ) -> bool {
        if slot >= self.slots.len() {
            return false;
        }

        // Rate limit
        let now = Instant::now();
        if now - self.last_request_times[slot] < GRAPHICS_MIN_INTERVAL {
            tracing::debug!(slot, symbol, "GRAPHICS_DIAG event=slot_rate_limited");
            return false;
        }

        let key = GraphicsRenderKey {
            slot,
            symbol: symbol.to_string(),
            series_revision,
            cell_width,
            cell_height,
            pixel_width,
            pixel_height,
            session_minutes,
            session_date,
            theme_revision: self.theme_revision,
        };

        let state = &mut self.slots[slot];

        // Cache hit: same key already rendered
        if state.ready_key.as_ref() == Some(&key) {
            return false;
        }

        // Same key already pending
        if state.pending_key.as_ref() == Some(&key) {
            return false;
        }

        // Check failure cooldown
        if let Some(cooldown) = state.failure_cooldown_until {
            if now < cooldown {
                return false;
            }
        }

        // Bump generation on relevant changes
        let needs_new_gen = state.pending_key.as_ref().is_none_or(|k| {
            k.symbol != key.symbol
                || k.series_revision != key.series_revision
                || k.pixel_width != key.pixel_width
                || k.pixel_height != key.pixel_height
        });
        if needs_new_gen {
            state.generation = GraphicsGeneration(state.generation.0.wrapping_add(1));
            if state.ready_key.as_ref().is_none_or(|ready| {
                ready.symbol != key.symbol
                    || ready.cell_width != key.cell_width
                    || ready.cell_height != key.cell_height
                    || ready.pixel_width != key.pixel_width
                    || ready.pixel_height != key.pixel_height
            }) {
                state.ready_key = None;
                state.ready_rgba = None;
                state.protocol = None;
                state.protocol_key = None;
            }
        }

        state.pending_key = Some(key.clone());
        self.last_request_times[slot] = now;

        let request = GraphicsRequest {
            key,
            generation: state.generation,
            points: points.to_vec(),
            previous_close,
            theme: ChartTheme::dark(),
        };

        // Non-blocking send; a full queue is reported without blocking the UI.
        match self.request_tx.try_send(request) {
            Ok(()) => {
                tracing::info!(slot, symbol, "GRAPHICS_DIAG stage=request_enqueued");
                true
            }
            Err(mpsc::TrySendError::Full(_)) | Err(mpsc::TrySendError::Disconnected(_)) => {
                state.pending_key = None;
                self.requests_dropped = self.requests_dropped.saturating_add(1);
                tracing::debug!(slot, symbol, "GRAPHICS_CUTOVER event=request_dropped");
                false
            }
        }
    }

    /// Poll completed results and update slot states. Returns number of slots updated.
    pub fn poll_results(&mut self) -> usize {
        let mut updated = 0;
        while let Ok(result) = self.result_rx.try_recv() {
            tracing::info!("GRAPHICS_DIAG stage=result_polled");
            match result {
                GraphicsResult::Ready {
                    key,
                    generation,
                    rgba,
                    ..
                } => {
                    let result_slot = key.slot;
                    if let Some(state) = self.slots.get_mut(result_slot) {
                        if state.generation == generation
                            && state.pending_key.as_ref() == Some(&key)
                        {
                            state.ready_key = Some(key);
                            state.ready_rgba = Some(rgba);
                            state.protocol = None;
                            state.protocol_key = None;
                            state.pending_key = None;
                            state.failure_cooldown_until = None;
                            tracing::info!(
                                slot = result_slot,
                                "GRAPHICS_DIAG stage=result_applied"
                            );
                            updated += 1;
                        }
                    }
                }
                GraphicsResult::Failed {
                    key, generation, ..
                } => {
                    if let Some(state) = self.slots.get_mut(key.slot) {
                        if state.generation == generation {
                            state.pending_key = None;
                            state.failure_cooldown_until =
                                Some(Instant::now() + Duration::from_secs(2));
                            updated += 1;
                        }
                    }
                }
            }
        }
        updated
    }

    /// Create or update the Protocol for a slot from its ready RGBA.
    pub fn update_protocol_for_slot(&mut self, slot: usize) -> bool {
        let Some(state) = self.slots.get_mut(slot) else {
            return false;
        };
        let Some(picker) = &self.picker else {
            return false;
        };
        let Some(cached) = &state.ready_rgba else {
            return false;
        };
        if state.protocol_key.as_ref() == state.ready_key.as_ref() && state.protocol.is_some() {
            self.protocol_reuse_count = self.protocol_reuse_count.saturating_add(1);
            tracing::debug!(slot, "PROTOCOL_DIAG stage=reuse");
            return true;
        }
        let pixel_w = cached.pixel_width.max(1);
        let pixel_h = cached.pixel_height.max(1);
        let dyn_img = image::DynamicImage::ImageRgba8(cached.rgba.clone());
        let size = ratatui_core::layout::Size::new(pixel_w as u16, pixel_h as u16);
        match picker.new_protocol(dyn_img, size, Resize::Fit(None)) {
            Ok(protocol) => {
                state.protocol = Some(protocol);
                state.protocol_key = state.ready_key.clone();
                self.protocol_create_count = self.protocol_create_count.saturating_add(1);
                tracing::info!(slot, "PROTOCOL_DIAG stage=create result=success");
                true
            }
            Err(e) => {
                tracing::warn!(slot, error = %e, "PROTOCOL_DIAG stage=create result=failure");
                false
            }
        }
    }

    /// Get a clone of a ready frame for the UI cache handoff.
    pub fn ready_frame(&self, slot: usize) -> Option<(GraphicsRenderKey, RenderedChartImage)> {
        let state = self.slots.get(slot)?;
        Some((state.ready_key.clone()?, state.ready_rgba.clone()?))
    }

    /// Clear all cached state for one slot, such as after a symbol change.
    pub fn clear_slot(&mut self, slot: usize) {
        if let Some(state) = self.slots.get_mut(slot) {
            state.generation = GraphicsGeneration(state.generation.0.wrapping_add(1));
            state.pending_key = None;
            state.ready_key = None;
            state.ready_rgba = None;
            state.protocol = None;
            state.protocol_key = None;
            state.failure_cooldown_until = None;
        }
    }

    /// Get the protocol for a slot.
    pub fn slot_protocol(&self, slot: usize) -> Option<&Protocol> {
        self.slots.get(slot).and_then(|s| s.protocol.as_ref())
    }

    /// Get the slot state.
    pub fn slot_state(&self, slot: usize) -> Option<&SlotState> {
        self.slots.get(slot)
    }

    /// Return the current generation for one slot.
    pub fn current_generation(&self, slot: usize) -> GraphicsGeneration {
        self.slots
            .get(slot)
            .map_or(GraphicsGeneration(0), |state| state.generation)
    }

    /// Return protocol and queue counters for diagnostics.
    pub fn metrics(&self) -> (u64, u64, u64) {
        (
            self.protocol_create_count,
            self.protocol_reuse_count,
            self.requests_dropped,
        )
    }

    /// Check if a slot has a valid ready frame.
    pub fn is_slot_ready(&self, slot: usize) -> bool {
        self.slots.get(slot).is_some_and(|s| s.ready_rgba.is_some())
    }

    /// Stop the worker thread.
    pub fn shutdown(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.worker_handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for GraphicsRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// Worker loop: receives requests, rasterizes, and sends results back.
fn graphics_worker_loop(
    req_rx: mpsc::Receiver<GraphicsRequest>,
    res_tx: mpsc::SyncSender<GraphicsResult>,
    stop: Arc<AtomicBool>,
) {
    tracing::info!("GRAPHICS_DIAG stage=worker_start");
    while !stop.load(Ordering::Relaxed) {
        let request = match req_rx.recv_timeout(Duration::from_millis(100)) {
            Ok(r) => r,
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };

        let start = Instant::now();
        let key = request.key.clone();
        tracing::info!(slot = key.slot, symbol = %key.symbol, "GRAPHICS_DIAG stage=worker_start_job");
        let gen = request.generation;

        let raster_req = ChartRasterRequest {
            points: &request.points,
            pixel_width: key.pixel_width,
            pixel_height: key.pixel_height,
            session_minutes: key.session_minutes,
            previous_close: request.previous_close,
            theme: &request.theme,
        };

        tracing::info!(slot = key.slot, symbol = %key.symbol, "GRAPHICS_DIAG stage=raster_start");
        let rasterized = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            rasterize_chart(&raster_req)
        }));
        let elapsed = start.elapsed().as_micros() as u64;
        let Ok(result) = rasterized else {
            tracing::error!(
                slot = key.slot,
                symbol = %key.symbol,
                elapsed_us = elapsed,
                "GRAPHICS_DIAG stage=raster_panic"
            );
            let _ = res_tx.try_send(GraphicsResult::Failed {
                key,
                generation: gen,
                error: "rasterizer panic".to_string(),
                elapsed_us: elapsed,
            });
            continue;
        };
        tracing::info!(slot = key.slot, symbol = %key.symbol, "GRAPHICS_DIAG stage=raster_done");

        if std::env::var("MOO_INTRADAY_DIAG_PNG").as_deref() == Ok("1") {
            let safe_symbol = key.symbol.replace(['.', '/', '\\'], "_");
            let path = format!("/tmp/moo-intraday-diag-{safe_symbol}.png");
            if let Err(error) = result.rgba.save(&path) {
                tracing::warn!(?key.symbol, %error, "INTRADAY_DIAG stage=rgba_save result=error");
            } else {
                let non_transparent = result.rgba.pixels().filter(|pixel| pixel[3] > 0).count();
                tracing::info!(
                    ?key.symbol,
                    path = %path,
                    total_pixels = result.rgba.width() * result.rgba.height(),
                    non_transparent_pixels = non_transparent,
                    "INTRADAY_DIAG stage=rgba_ready"
                );
            }
        }

        tracing::info!(
            slot = key.slot,
            ?key.symbol,
            generation = gen.0,
            points = result.point_count,
            elapsed_us = elapsed,
            pixel_width = result.pixel_width,
            pixel_height = result.pixel_height,
            "GRAPHICS_RUNTIME event=raster_complete"
        );

        let result_slot = key.slot;
        let gen_result = GraphicsResult::Ready {
            key,
            generation: gen,
            rgba: result,
            elapsed_us: elapsed,
        };
        match res_tx.try_send(gen_result) {
            Ok(()) => {
                tracing::info!(slot = result_slot, "GRAPHICS_DIAG stage=result_sent");
            }
            Err(mpsc::TrySendError::Full(_)) => {
                tracing::debug!(slot = result_slot, "GRAPHICS_CUTOVER event=result_dropped");
            }
            Err(mpsc::TrySendError::Disconnected(_)) => break,
        }
    }
    tracing::info!("GRAPHICS_RUNTIME event=worker_stop");
}
