//! RS pipeline application layer (GOV-005 extraction from app.rs).
//!
//! Behavior-only sibling `impl App` block: routes live SymbolView events into
//! the authoritative RSPipelineRuntime, applies hydration batches behind
//! generation fences, and exposes diagnostics probes. All canonical state
//! (`rs_runtime`, generations, data_store) remains owned by `App`.

use super::*;

impl App {
    #[cfg(test)]
    pub(crate) fn recompute_live_rs_for_test(&mut self, symbol: moo::Security) {
        self.last_synced_timeline_symbol = Some(symbol);
        let outcome =
            self.recompute_live_rs_from_timeline(&moo::IpcEvent::Heartbeat { unix_ms: 0 });
        self.latest_live_rs_recompute_outcome = Some(outcome);
    }

    #[cfg(test)]
    pub(crate) fn live_rs_support_snapshot_for_test(
        &self,
        symbol: &moo_domain::Symbol,
    ) -> LiveRsSupportSnapshot {
        let health = self.live_event_diagnostics_snapshot().health;
        let envelope = self.rs_runtime.live_rs(symbol);
        let benchmark = self.rs_runtime.tracked_benchmark(symbol);
        let live_tail_present = self
            .data_store
            .timeline_key_for_symbol(&moo::Security::new(
                moo::Market::Us,
                symbol
                    .as_str()
                    .split_once('.')
                    .map_or(symbol.as_str(), |(_, c)| c),
            ))
            .and_then(|key| self.data_store.timeline_snapshot_by_key(&key))
            .and_then(|_| {
                crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                    self, symbol,
                )
            })
            .and_then(|model| model.live_tail)
            .is_some();
        let reason = if health == crate::tui::live_diagnostics::LiveSessionHealth::Reconnecting {
            LiveRsSupportReason::Reconnecting
        } else if self.latest_live_rs_lifecycle_invalidation.is_some() && envelope.is_none() {
            LiveRsSupportReason::LifecycleInvalidated
        } else if envelope.is_some() && live_tail_present {
            LiveRsSupportReason::LiveCurrent
        } else if envelope.is_some() && !live_tail_present {
            LiveRsSupportReason::StaleProvenanceSuppressed
        } else if self
            .latest_live_rs_recompute_outcome
            .is_some_and(|o| matches!(o, LiveRsRecomputeOutcome::ComputeRejected))
        {
            LiveRsSupportReason::ComputeRejected
        } else if benchmark.is_none() {
            LiveRsSupportReason::BenchmarkNotReady
        } else {
            LiveRsSupportReason::WaitingForLiveInputs
        };
        LiveRsSupportSnapshot {
            health,
            reason,
            symbol: Some(symbol.clone()),
            benchmark,
            live_envelope_present: envelope.is_some(),
            live_tail_present,
            recompute_outcome: None,
        }
    }

    #[allow(dead_code)]
    pub(crate) fn reverse_benchmark_dependents_for_test(
        &self,
        benchmark: &moo_domain::Symbol,
    ) -> Vec<moo_domain::Symbol> {
        self.rs_runtime.tracked_symbols_for_benchmark(benchmark)
    }

    pub(crate) fn recompute_live_rs_for_event(
        &mut self,
        event_symbol: moo::Security,
    ) -> Vec<(moo_domain::Symbol, LiveRsRecomputeOutcome)> {
        let Ok(symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&event_symbol))
        else {
            return Vec::new();
        };
        let mut targets = self.rs_runtime.tracked_symbols_for_benchmark(&symbol);
        if self.rs_runtime.tracked_benchmark(&symbol).is_some() {
            targets.push(symbol);
        }
        targets.sort();
        targets.dedup();
        targets
            .into_iter()
            .filter_map(|target| {
                let (_, code) = target.as_str().split_once('.')?;
                Some((
                    target.clone(),
                    self.recompute_live_rs_outcome(
                        moo::app::runtime::rs_hydration_batch::us_security_from_symbol(&target)
                            .unwrap_or_else(|| moo::Security::new(moo::Market::Us, code.clone())),
                    ),
                ))
            })
            .collect()
    }

    #[allow(dead_code)]
    #[allow(dead_code)]
    pub(crate) fn recompute_live_rs_outcome(
        &mut self,
        symbol: moo::Security,
    ) -> LiveRsRecomputeOutcome {
        self.last_synced_timeline_symbol = Some(symbol);
        let outcome =
            self.recompute_live_rs_from_timeline(&moo::IpcEvent::Heartbeat { unix_ms: 0 });
        self.latest_live_rs_recompute_outcome = Some(outcome);
        if outcome == LiveRsRecomputeOutcome::Installed {
            self.latest_live_rs_lifecycle_invalidation = None;
        }
        outcome
    }

    fn recompute_live_rs_from_timeline(
        &mut self,
        _event: &moo::IpcEvent,
    ) -> LiveRsRecomputeOutcome {
        let Some(symbol) = self.last_synced_timeline_symbol.clone() else {
            return LiveRsRecomputeOutcome::TrackedSnapshotMissing;
        };
        let Some(key) = self.data_store.timeline_key_for_symbol(&symbol) else {
            return LiveRsRecomputeOutcome::TrackedSnapshotMissing;
        };
        let Some(tracked) = self.data_store.timeline_snapshot_by_key(&key).cloned() else {
            return LiveRsRecomputeOutcome::TrackedSnapshotMissing;
        };
        let Ok(tracked_symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&symbol))
        else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let Some(forming) = tracked.forming_bar.as_ref() else {
            self.rs_runtime.clear_live_rs(&tracked_symbol);
            return LiveRsRecomputeOutcome::ComputeRejected;
        };

        let Some(benchmark) = self.rs_runtime.tracked_benchmark(&tracked_symbol) else {
            return LiveRsRecomputeOutcome::BenchmarkUnresolved;
        };
        let Some((_, code)) = benchmark.as_str().split_once('.') else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        // GOV-029: canonical US-only conversion boundary.
        let benchmark_security =
            moo::app::runtime::rs_hydration_batch::us_security_from_symbol(&benchmark)
                .unwrap_or_else(|| {
                    moo::Security::new(
                        moo::Market::Us,
                        benchmark
                            .as_str()
                            .rsplit_once('.')
                            .map(|x| x.1.to_string())
                            .unwrap_or_default(),
                    )
                });
        let Some(benchmark_key) = self.data_store.timeline_key_for_symbol(&benchmark_security)
        else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let Some(benchmark_snapshot) = self
            .data_store
            .timeline_snapshot_by_key(&benchmark_key)
            .cloned()
        else {
            return LiveRsRecomputeOutcome::TrackedFormingMissing;
        };
        let Some(benchmark_forming) = benchmark_snapshot.forming_bar.as_ref() else {
            self.rs_runtime.clear_live_rs(&tracked_symbol);
            return LiveRsRecomputeOutcome::BenchmarkFormingMissing;
        };
        if forming.market_session.len() < 10 {
            return LiveRsRecomputeOutcome::ComputeRejected;
        }
        let (Ok(year), Ok(month), Ok(day)) = (
            forming.market_session[0..4].parse(),
            forming.market_session[5..7].parse(),
            forming.market_session[8..10].parse(),
        ) else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let session = moo_domain::SessionId::new(moo_domain::MarketDate::new(year, month, day));
        // GOV-011: alignment semantics defined once by the shared contract.
        if !moo::app::runtime::rs_hydration_batch::live_session_alignment_ok(
            forming,
            benchmark_forming,
        ) {
            return LiveRsRecomputeOutcome::SessionMismatch;
        }
        if !moo::app::runtime::rs_hydration_batch::live_minute_identity_ok(
            forming,
            benchmark_forming,
        ) {
            return LiveRsRecomputeOutcome::FormingMinuteMismatch;
        }
        if tracked.completed_bars.is_empty() {
            return LiveRsRecomputeOutcome::TrackedAnchorMissing;
        }
        if benchmark_snapshot.completed_bars.is_empty() {
            return LiveRsRecomputeOutcome::BenchmarkAnchorMissing;
        }
        let tracked_bars: Vec<moo_domain::OneMinuteBar> = tracked
            .completed_bars
            .iter()
            .filter_map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).ok()
            })
            .collect();
        let benchmark_bars: Vec<moo_domain::OneMinuteBar> = benchmark_snapshot
            .completed_bars
            .iter()
            .filter_map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).ok()
            })
            .collect();
        let Ok((minute, sample)) =
            moo::app::runtime::rs_hydration_batch::compute_live_rs_sample_from_canonical(
                session,
                &tracked_bars,
                &benchmark_bars,
                forming,
                benchmark_forming,
            )
        else {
            return LiveRsRecomputeOutcome::ComputeRejected;
        };
        let envelope = moo::LiveRsEnvelope {
            symbol: tracked_symbol.clone(),
            benchmark: benchmark.clone(),
            sample,
            tracked_completed_revision: tracked.completed_revision,
            tracked_live_revision: tracked.live_revision,
            benchmark_completed_revision: benchmark_snapshot.completed_revision,
            benchmark_live_revision: benchmark_snapshot.live_revision,
            forming_minute: minute.value().to_string(),
            market_session: forming.market_session.clone(),
            calculation_version: "cumulative_session_v2".into(),
        };
        tracing::info!(target: "p093_acceptance", symbol=%tracked_symbol, benchmark=%benchmark, tracked_live_revision=tracked.live_revision, benchmark_live_revision=benchmark_snapshot.live_revision, forming_minute=%forming.minute_identity, "P093_RS_LIVE_OUTPUT");
        self.rs_runtime.install_live_rs(tracked_symbol, envelope);
        LiveRsRecomputeOutcome::Installed
    }

    /// Start or restart the RS pipeline with a new session.
    pub fn rs_start_session(&mut self, session_id: moo_domain::SessionId) {
        self.rs_runtime.start_session(session_id);
    }

    /// Apply an authoritative keyed timeline lifecycle transition before any
    /// later live-RS recomputation. Non-ready lifecycle states invalidate only
    /// derived live envelopes for the affected tracked symbol/dependents; the
    /// completed RS store remains intact.
    pub(crate) fn apply_timeline_lifecycle_transition(
        &mut self,
        key: &moo::TimelineDatasetKey,
        status: crate::tui::data::TimelineStatusInput,
        generation: u64,
        revision: Option<u64>,
    ) -> bool {
        let accepted =
            self.data_store
                .dispatch(crate::tui::data::TuiDataEvent::TimelineKeyStatus {
                    key: key.clone(),
                    status,
                    generation,
                    revision,
                });
        if !accepted {
            return false;
        }
        self.latest_live_rs_lifecycle_invalidation = Some(status);
        let Ok(symbol) =
            moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&key.symbol))
        else {
            return true;
        };
        let mut affected = self.rs_runtime.tracked_symbols_for_benchmark(&symbol);
        if self.rs_runtime.tracked_benchmark(&symbol).is_some() {
            affected.push(symbol);
        }
        affected.sort();
        affected.dedup();
        for tracked in affected {
            self.rs_runtime.clear_live_rs(&tracked);
        }
        true
    }

    /// Feed a SymbolView through the RS pipeline.
    /// Uses the real market timestamp from `view.freshness.last_update_ms`
    /// when available, falling back to the current wall-clock time
    /// truncated to minute alignment.  All events within the same real
    /// minute share the same canonical timestamp, guaranteeing that
    /// tracked and benchmark symbols resolve to identical minute_idx.
    pub fn feed_rs_pipeline(&mut self, view: &moo::SymbolView) {
        if !self.rs_runtime.is_session_active() {
            return;
        }
        let Some(quote) = &view.quote else {
            return;
        };
        let security = moo::api::helpers::format_symbol(&view.symbol);

        // Source the market timestamp: prefer the daemon-provided freshness
        // timestamp, then fall back to the current wall clock truncated to
        // the minute boundary.  Truncation to minute guarantees all symbols
        // in the same clock minute resolve to the same minute_idx.
        let (raw_ms, used_fallback) = match view.freshness.as_ref().and_then(|f| f.last_update_ms) {
            Some(ms) => {
                self.rs_runtime.health.ts_events_with_market_time += 1;
                self.rs_runtime.health.ts_last_market_source = "freshness.last_update_ms".into();
                self.rs_runtime.health.ts_last_market_ms = ms;
                (ms, false)
            }
            None => {
                let fallback = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_millis() as i64;
                self.rs_runtime.health.ts_events_with_fallback_time += 1;
                self.rs_runtime.health.ts_last_fallback_ms = fallback;
                (fallback, true)
            }
        };
        // Truncate to minute boundary so all events in same clock minute
        // share the same canonical timestamp.
        let timestamp_ms = ((raw_ms / 60_000) * 60_000) as u64;
        // Track distinct minutes observed
        if used_fallback {
            // When using fallback, track minute changes relative to first event
            static FIRST_FALLBACK_MINUTE: std::sync::atomic::AtomicI64 =
                std::sync::atomic::AtomicI64::new(-1);
            let this_min = raw_ms / 60_000;
            let prev = FIRST_FALLBACK_MINUTE.swap(this_min, std::sync::atomic::Ordering::Relaxed);
            if prev >= 0 && prev != this_min {
                self.rs_runtime.health.ts_distinct_minutes += 1;
            }
        }

        let event = moo::normalizer::NormalizedMarketEvent {
            security,
            sub_type: "BasicQuote".to_string(),
            timestamp_ms,
            payload: moo::normalizer::NormalizedPayload::QuoteData {
                last_price: quote.last_price.clone(),
                volume: quote.volume,
                change_rate: quote.change_rate.clone(),
            },
        };
        self.rs_runtime.process_normalized_event(&event);
    }

    /// Apply fetched current-session K_1M history to the RS pipeline
    /// (BUGFIX-B05/B08).  The ENTIRE historical RS compute (candle
    /// conversion, benchmark preparation, minute alignment, full-series
    /// calculation) runs on the background startup worker and arrives as one
    /// immutable `MultiSymbolRsBatch`.  The main thread only validates the
    /// generation, re-anchors the live session if the market-data date
    /// differs (000P.4), atomically installs the batch (one store
    /// transaction, one public revision), marks the view dirty once, and
    /// requests exactly one draw.
    pub(super) fn apply_rs_batch(
        &mut self,
        batch: moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch,
    ) -> bool {
        tracing::info!(target: "rs_switch_trace", stage = "RS_BATCH_GATE_CHECK", benchmark = %batch.benchmark, batch_rs_hydration_generation = batch.startup_generation, current_rs_hydration_generation = self.rs_hydration_generation, batch_policy_generation = batch.benchmark_policy_generation, current_policy_generation = self.rs_policy_generation, symbol_count = batch.results.len(), sample_count = batch.results.iter().map(|r| r.samples.len()).sum::<usize>(), "RS batch gate check");
        // Stale startup generations are rejected atomically.
        let gate_ok = batch.startup_generation == self.rs_hydration_generation
            && batch.context_matches(&self.rs_policy, self.rs_policy_generation);
        tracing::info!(target = "rs_switch_trace", stage = "RS_BATCH_GATE", accepted = gate_ok, incoming_generation = batch.startup_generation, current_generation = self.rs_hydration_generation, incoming_symbols = batch.results.len(), current_rows = self.current_model().map(|m| m.rows.len()).unwrap_or(0), benchmark = %batch.benchmark, "RS_BATCH_GATE");
        if !gate_ok {
            let reason = if batch.startup_generation != self.rs_hydration_generation {
                "rs_hydration_generation"
            } else if batch.benchmark_policy_generation != self.rs_policy_generation {
                "policy_generation"
            } else if batch.benchmark != self.rs_policy.default.symbol().clone() {
                "benchmark_mismatch"
            } else {
                "sample_benchmark_mismatch"
            };
            tracing::warn!(
                target: "rs_benchmark_transaction",
                event = "stale_batch_rejected",
                rejection_reason = reason,
                batch_generation = batch.startup_generation,
                current_generation = self.rs_hydration_generation,
                policy_generation = self.rs_policy_generation,
                batch_policy_generation = batch.benchmark_policy_generation,
                batch_benchmark = %batch.benchmark,
                current_benchmark = %self.rs_policy.default.as_str(),
                "stale or mismatched RS hydration batch rejected"
            );
            return false;
        }
        if batch.results.is_empty() {
            return false;
        }
        if !self.rs_runtime.is_session_active() {
            return false;
        }
        // 000P.4 re-anchor: if the batch was computed for a different market
        // date than the live session, start a new session (resets the store)
        // before installing.
        let current_session = self.rs_runtime.session_id();
        let needs_reanchor = current_session != Some(batch.session_id);
        if needs_reanchor {
            rs_trace::trace(
                "hydration_session_reanchored",
                &[
                    ("from", format!("{current_session:?}")),
                    ("to", format!("{:?}", batch.session_id)),
                ],
            );
            self.rs_runtime.start_session(batch.session_id);
        }
        // One atomic install: ingest bars, one store transaction, one public
        // revision, computed minutes marked for the live path.
        let before_samples = self.rs_runtime.health.store_total_samples.get();
        let rs_apply = crate::tui::startup_trace::milestone_begin("RS_BATCH_APPLY_BEGIN");
        tracing::info!(target = "rs_switch_trace", stage = "RS_BATCH_APPLY_BEGIN", generation = batch.startup_generation, benchmark = %batch.benchmark, symbols = batch.results.len(), "RS_BATCH_APPLY_BEGIN");
        let changed = self.rs_runtime.install_rs_batch(&batch);
        if crate::tui::startup::p072_acceptance_trace_enabled() {
            for result in &batch.results {
                let tracked_symbol = result.symbol.clone();
                if let Some(provenance) = self.rs_runtime.rs_provenance(&tracked_symbol) {
                    tracing::info!(target: "p072_acceptance", "P072_RS_PROVENANCE symbol={} trust={:?} tracked_key={:?} tracked_revision={} benchmark={} benchmark_key={:?} benchmark_revision={} market_session={:?} last_completed_minute={:?} calculation_version={}", tracked_symbol, provenance.trust, provenance.tracked_series_key, provenance.tracked_revision.completed_revision, result.benchmark, provenance.benchmark_series_key, provenance.benchmark_revision.completed_revision, provenance.market_session, provenance.last_completed_minute, provenance.calculation_version);
                }
            }
            crate::tui::startup::p072_emit_private_fetch_counts();
            crate::tui::startup::p072_emit_canonical_acquisition_counts();
        }
        rs_apply.end();
        crate::tui::startup_trace::milestone("RS_BATCH_APPLY_END");
        tracing::info!(
            target: "rs_benchmark_transaction",
            event = "batch_activated",
            benchmark = %batch.benchmark,
            policy_generation = self.rs_policy_generation,
            stage = "RS_BATCH_INSTALL",
            symbols = batch.results.len(),
            samples_installed = changed,
            points_computed = self.rs_runtime.health.rs_batch_points_computed,
            commits = self.rs_runtime.health.rs_batch_commits,
            revision_bumps = self.rs_runtime.health.rs_batch_revision_bumps,
            formula_version = "cumulative_session_v2",
            "TIMELINE_REFRESH_TRACE"
        );
        tracing::info!(target: "rs_switch_trace", stage = "RS_STORE_AFTER_APPLY", benchmark = %batch.benchmark, rs_hydration_generation = batch.startup_generation, policy_generation = batch.benchmark_policy_generation, before_samples, after_samples = self.rs_runtime.health.store_total_samples.get(), revision = self.rs_runtime.health.rs_batch_revision_bumps, "RS store state after apply");
        self.rs_numeric_probe(&batch);
        for result in &batch.results {
            tracing::info!(target: "rs_switch_trace", stage = "RS_SNAPSHOT_BUILT", benchmark = %batch.benchmark, symbol = %result.symbol, rs_hydration_generation = batch.startup_generation, policy_generation = batch.benchmark_policy_generation, sample_count = result.samples.len(), "RS snapshot built");
        }

        if changed == 0 {
            return false;
        }
        self.rs_chain_probe("hydration_completed");
        crate::tui::startup_trace::emit(
            "background_hydration_complete",
            Some(self.live_session_generation),
            None,
            None,
        );
        // Exactly one dirty transition for the whole batch -> one draw.
        true
    }

    /// Emit a bounded numeric proof for the active cumulative formula. This
    /// is opt-in with MOO_RS_TRACE=1 and samples only the anchor plus the next
    /// two aligned points per hydrated symbol.
    fn rs_numeric_probe(&self, batch: &moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch) {
        if !rs_trace::enabled() {
            return;
        }
        for result in &batch.results {
            let Some((anchor_minute, anchor_sample)) = result.samples.first() else {
                continue;
            };
            let Some(anchor_tracked) = result
                .tracked_bars
                .iter()
                .find(|bar| bar.minute_ts == anchor_sample.minute_ts)
            else {
                continue;
            };
            let Some(anchor_benchmark) = result
                .benchmark_bars
                .iter()
                .find(|bar| bar.minute_ts == anchor_sample.minute_ts)
            else {
                continue;
            };
            for (minute, sample) in result.samples.iter().take(3) {
                let (Some(tracked), Some(benchmark)) = (
                    result
                        .tracked_bars
                        .iter()
                        .find(|bar| bar.minute_ts == sample.minute_ts),
                    result
                        .benchmark_bars
                        .iter()
                        .find(|bar| bar.minute_ts == sample.minute_ts),
                ) else {
                    continue;
                };
                let Some(stored_rs) = sample.value.map(|value| value.as_decimal()) else {
                    continue;
                };
                let expected_rs = (tracked.close / anchor_tracked.close)
                    / (benchmark.close / anchor_benchmark.close);
                let display_percent = (stored_rs - 1.0) * 100.0;
                rs_trace::trace(
                    "rs_cumulative_numeric_sample",
                    &[
                        ("formula_version", "cumulative_session_v2".to_string()),
                        ("symbol", result.symbol.as_str().to_string()),
                        ("benchmark", batch.benchmark.as_str().to_string()),
                        ("anchor_minute", anchor_minute.value().to_string()),
                        ("minute", minute.value().to_string()),
                        ("stock_anchor_close", anchor_tracked.close.to_string()),
                        ("benchmark_anchor_close", anchor_benchmark.close.to_string()),
                        ("stock_close", tracked.close.to_string()),
                        ("benchmark_close", benchmark.close.to_string()),
                        ("stored_rs", stored_rs.to_string()),
                        ("expected_rs", expected_rs.to_string()),
                        ("display_percent", display_percent.to_string()),
                    ],
                );
            }
        }
    }

    /// Emit a consolidated RS1m chain-probe record (MOO_RS_TRACE=1) covering
    /// every stage from hydration through the current snapshot, so a single
    /// live run identifies the first broken stage. Read-only diagnostics.
    fn rs_chain_probe(&self, reason: &'static str) {
        if !moo::app::runtime::rs_trace::enabled() {
            return;
        }
        let probe_snapshot = self
            .current_model()
            .and_then(|model| model.rows.first().map(|row| row.security.clone()))
            .and_then(|security| {
                moo_domain::Symbol::parse_qualified(moo::api::helpers::format_symbol(&security))
                    .ok()
            })
            .and_then(|sym| self.rs_runtime.snapshot(&sym));
        let snapshot_exists = probe_snapshot.is_some().to_string();
        let snapshot_valid = probe_snapshot
            .as_ref()
            .map(|snap| snap.valid_count.to_string())
            .unwrap_or_else(|| "none".into());
        let snapshot_minutes = probe_snapshot
            .as_ref()
            .and_then(|snap| snap.completed_minute)
            .map(|m| m.value().to_string())
            .unwrap_or_else(|| "none".into());
        let snapshot_revision = probe_snapshot
            .as_ref()
            .map(|snap| snap.revision.to_string())
            .unwrap_or_else(|| "0".into());
        let h = &self.rs_runtime.health;
        moo::app::runtime::rs_trace::trace(
            "rs_chain_probe",
            &[
                ("reason", reason.to_string()),
                ("session_date", h.session_date.clone()),
                ("tracked_events_total", h.tracked_events_total.to_string()),
                (
                    "benchmark_events_total",
                    h.benchmark_events_total.to_string(),
                ),
                (
                    "reconstructed_minutes_total",
                    h.reconstructed_minutes_total.to_string(),
                ),
                ("samples_valid_total", h.samples_valid_total.to_string()),
                ("store_revision", snapshot_revision.clone()),
                ("snapshot_exists", snapshot_exists),
                ("snapshot_valid_count", snapshot_valid),
                ("snapshot_completed_minute", snapshot_minutes),
                ("snapshot_revision", snapshot_revision),
                (
                    "renderer_invocations_total",
                    h.renderer_invocations_total.get().to_string(),
                ),
            ],
        );
    }

    /// Initialize the RS pipeline with current watchlist symbols.
    /// Must be called after the membership/watchlist is loaded.
    /// The session date is derived by the SessionResolver from the current
    /// UTC time — App no longer computes dates directly.
    pub fn init_rs_pipeline(&mut self) {
        // 000P.6: a membership change swaps the symbol set — drop stale render
        // cache entries so the cache stays bounded by the current symbols.
        self.rs_render_cache.borrow_mut().clear();
        // Start a session if not already active
        if !self.rs_runtime.is_session_active() {
            // Use SessionResolver to determine the session date from now.
            let now_ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();
            let ts = moo_domain::UtcMillis::from_unix_millis(now_ms as i64);
            let resolver = moo::app::runtime::session::SessionResolver::for_timestamp(ts);
            self.rs_runtime.start_session(resolver.session_id());
        }

        // Resolve one immutable benchmark policy for both live registration
        // and the background historical worker.
        let securities: Vec<moo::Security> = self
            .current_model()
            .map(|model| model.rows.iter().map(|row| row.security.clone()).collect())
            .unwrap_or_default();

        for security in securities {
            let subject = match moo_domain::Symbol::parse_qualified(
                moo::api::helpers::format_symbol(&security),
            ) {
                Ok(subject) => subject,
                Err(_) => continue,
            };
            let benchmark_id = self.rs_policy.resolve_benchmark_for(&subject);
            let benchmark = benchmark_id.symbol().clone();
            let benchmark_security = benchmark_id.security();
            if !self.rs_benchmark_symbols.contains(&benchmark_security) {
                self.rs_benchmark_symbols.push(benchmark_security);
            }
            let tracked = match moo::api::helpers::canonical_symbol(&security) {
                Ok(tracked) => tracked,
                Err(err) => {
                    tracing::warn!(security = ?security, ?err, "RS1m: security is not canonical");
                    continue;
                }
            };
            if let Err(err) = self
                .rs_runtime
                .add_tracked_symbol(tracked, benchmark.clone())
            {
                tracing::warn!(?err, "RS1m: tracked symbol rejected at canonical boundary");
            }
        }

        // Explicit benchmark subscription verification: required benchmarks must be
        // in the daemon feed set (core_symbols are always subscribed).
        let required = self.rs_runtime.required_benchmark_symbols();
        let missing =
            moo::api::helpers::missing_benchmark_securities(&required, &self.core_symbols);
        self.rs_benchmark_missing = missing.iter().map(|s| s.as_str().to_string()).collect();
        if !self.rs_benchmark_missing.is_empty() {
            tracing::warn!(missing = ?self.rs_benchmark_missing, "RS1m: benchmark symbols not subscribed");
        }
        // BUGFIX-B05: historical K_1M hydration is fetched by the background
        // startup worker and applied via apply_rs_hydration when it arrives;
        // it must not block the first render with synchronous IPC.
    }

    /// Stop the RS pipeline and clear all session data.
    pub fn rs_reset(&mut self) {
        self.rs_runtime.reset();
        self.rs_benchmark_missing.clear();
    }
}
