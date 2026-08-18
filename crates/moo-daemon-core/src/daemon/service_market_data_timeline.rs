use super::DaemonService;
use chrono::NaiveDate;
use moo::{
    api::{CandleView, GetTimelineResult, KlinePeriod, Security, TimelineView},
    MarketDataFeed,
};
use std::future::Future;

#[allow(dead_code)]
#[derive(Debug, Clone)]
struct TimelineHistoryRequest {
    security: Security,
    date: NaiveDate,
    begin_time: String,
    end_time: String,
    period: KlinePeriod,
}
#[derive(Debug)]
struct TimelineBaselineLoad {
    normalization: Option<moo::timeline_normalization::TimelineNormalizationResult>,
}
#[allow(dead_code)]
#[derive(Debug)]
enum TimelineBaselineLoadError<E> {
    Request {
        date: NaiveDate,
        source: E,
    },
    Normalize {
        date: NaiveDate,
        source: moo::timeline_normalization::TimelineNormalizationError,
    },
}

async fn load_timeline_baseline_with<F, Fut, E>(
    security: &Security,
    selection: moo::timeline_normalization::TimelineDateSelection,
    clock: &impl moo::timeline_normalization::TimelineClock,
    mut request_history: F,
) -> Result<TimelineBaselineLoad, TimelineBaselineLoadError<E>>
where
    F: FnMut(TimelineHistoryRequest) -> Fut,
    Fut: Future<Output = Result<Vec<CandleView>, E>>,
{
    let candidates = moo::timeline_normalization::date_candidates(selection, clock);
    for date in candidates.candidates {
        let session = moo::timeline_normalization::TimelineSessionSpec::for_date(date);
        let request = TimelineHistoryRequest {
            security: security.clone(),
            date,
            begin_time: format!("{date} 09:30:00"),
            end_time: format!("{date} 16:00:00"),
            period: KlinePeriod::Min1,
        };
        let bars = request_history(request)
            .await
            .map_err(|source| TimelineBaselineLoadError::Request { date, source })?;
        if bars.is_empty() {
            if matches!(
                selection,
                moo::timeline_normalization::TimelineDateSelection::Explicit(_)
            ) {
                return Ok(TimelineBaselineLoad {
                    normalization: None,
                });
            }
            continue;
        }
        match moo::timeline_normalization::normalize_timeline_bars(
            &moo::timeline_normalization::TimelineNormalizationRequest {
                symbol: security,
                selected_date: date,
                session: session.clone(),
                bars: &bars,
            },
        ) {
            Ok(normalization) => {
                return Ok(TimelineBaselineLoad {
                    normalization: Some(normalization),
                })
            }
            Err(moo::timeline_normalization::TimelineNormalizationError::NoValidBars)
                if matches!(
                    selection,
                    moo::timeline_normalization::TimelineDateSelection::Latest
                ) =>
            {
                continue
            }
            Err(moo::timeline_normalization::TimelineNormalizationError::NoValidBars) => {
                return Ok(TimelineBaselineLoad {
                    normalization: None,
                })
            }
            Err(source) => return Err(TimelineBaselineLoadError::Normalize { date, source }),
        }
    }
    Ok(TimelineBaselineLoad {
        normalization: None,
    })
}

impl DaemonService {
    /// Inject one protocol-3009 packet through the same decoder and routing
    /// boundary used by the live OpenD fanout listener.
    pub async fn replay_timeline_packet(
        &self,
        packet: moo::transport::codec::OpendPacket,
    ) -> Result<(), moo::MooError> {
        if packet.proto_id != moo::opend::QOT_UPDATE_RT_PROTO_ID {
            return Err(moo::MooError::InvalidConfig(format!(
                "replay packet proto_id must be {}, got {}",
                moo::opend::QOT_UPDATE_RT_PROTO_ID,
                packet.proto_id
            )));
        }
        let result = moo::opend::decode_timeline_push(&packet)?;
        let mut inner = self.inner.lock().await;
        crate::daemon::fanout::FanoutState::route_timeline(&mut *inner, result);
        Ok(())
    }

    pub async fn update_timeline_snapshot(&self, result: GetTimelineResult) {
        let generation = self.inner.lock().await.timeline_generation;
        self.update_timeline_snapshot_for_generation(result, generation)
            .await;
    }
    pub async fn update_timeline_snapshot_for_generation(
        &self,
        result: GetTimelineResult,
        generation: u64,
    ) {
        let mut inner = self.inner.lock().await;
        if generation < inner.timeline_generation {
            return;
        }
        let session = result.session;
        let key = inner
            .timeline_repository
            .key_for_symbol(&result.security)
            .unwrap_or_else(|| Self::timeline_key(&result.security, session.as_ref()));
        let mut service = std::mem::take(&mut inner.timeline_service);
        let _ = service.install_complete(
            &mut inner.timeline_repository,
            key.clone(),
            generation,
            moo::TimelineDatasetSource::CurrentGetRt,
            session,
            result.points,
        );
        inner.timeline_service = service;
        if let Some(dataset) = inner.timeline_repository.get(&key).cloned() {
            super::service_product_cache_mirror::mirror_timeline_if_enabled(
                &mut inner, &dataset, generation,
            );
            inner.market_data.mirror_timeline(&dataset);
        }
    }
    pub async fn recover_timeline_after_generation(&self) {
        let symbols = {
            let mut inner = self.inner.lock().await;
            let mut active = inner
                .timeline_repository
                .iter()
                .filter(|(key, _)| {
                    inner
                        .feed_leases
                        .has_active_lease(&key.symbol, &MarketDataFeed::Timeline)
                })
                .map(|(key, _)| key.symbol.clone())
                .collect::<Vec<_>>();
            // BUGFIX-B04: also recover symbols with an active timeline lease
            // whose baseline was never installed (e.g. the lease was registered
            // while OpenD was unavailable and the cache refresh was skipped).
            // Otherwise the chart would stay empty until a live push or a TUI
            // restart.
            for symbol in inner
                .feed_leases
                .active_symbols_for_feed(&MarketDataFeed::Timeline)
            {
                if !active.contains(&symbol) {
                    active.push(symbol);
                }
            }
            for s in &active {
                let keys = inner
                    .timeline_repository
                    .keys()
                    .filter(|key| &key.symbol == s)
                    .cloned()
                    .collect::<Vec<_>>();
                for key in keys {
                    inner.timeline_repository.remove(&key);
                }
            }
            active
        };
        for security in symbols {
            self.refresh_timeline_cache_for_selection(
                &security,
                moo::timeline_normalization::TimelineDateSelection::Latest,
                true,
            )
            .await;
        }
    }
    pub(super) async fn refresh_timeline_cache_if_missing(&self, security: &Security) -> bool {
        self.refresh_timeline_cache_for_selection(
            security,
            moo::timeline_normalization::TimelineDateSelection::Latest,
            false,
        )
        .await
    }
    async fn refresh_timeline_cache_for_selection(
        &self,
        security: &Security,
        selection: moo::timeline_normalization::TimelineDateSelection,
        allow_compatibility_fallback: bool,
    ) -> bool {
        tracing::info!(
            target: "timeline_evidence",
            symbol = %moo::api::helpers::format_symbol(security),
            selection = ?selection,
            allow_compatibility_fallback,
            "TIMELINE_DAEMON_BASELINE_BEGIN"
        );
        if self
            .inner
            .lock()
            .await
            .timeline_repository
            .iter()
            .any(|(key, _)| &key.symbol == security)
        {
            tracing::info!(
                target: "timeline_evidence",
                symbol = %moo::api::helpers::format_symbol(security),
                "TIMELINE_DAEMON_BASELINE_CACHE_HIT"
            );
            // Already cached: the caller (lease registration) must re-deliver
            // the existing snapshot to the joining client.
            return false;
        }
        let load = load_timeline_baseline_with(
            security,
            selection,
            &moo::timeline_normalization::SystemTimelineClock,
            |request| async move {
                self.client
                    .request_history_kline_all_pages(
                        request.security,
                        request.period,
                        &request.begin_time,
                        &request.end_time,
                        500,
                    )
                    .await
                    .map(|r| r.candles)
            },
        )
        .await;
        let normalized = match load {
            Ok(load) => {
                tracing::info!(
                    target: "timeline_evidence",
                    symbol = %moo::api::helpers::format_symbol(security),
                    normalized = load.normalization.is_some(),
                    normalized_points = load
                        .normalization
                        .as_ref()
                        .map_or(0, |value| value.points.len()),
                    "TIMELINE_DAEMON_BASELINE_NORMALIZED"
                );
                load.normalization
            }
            Err(error) => {
                tracing::warn!(
                    target: "timeline_evidence",
                    symbol = %moo::api::helpers::format_symbol(security),
                    error = ?error,
                    "TIMELINE_DAEMON_BASELINE_FAILED"
                );
                if allow_compatibility_fallback {
                    if let Ok(result) = self.client.get_timeline(security.clone()).await {
                        if !result.points.is_empty() {
                            self.publish_timeline_snapshot_result(security, result)
                                .await;
                            return true;
                        }
                    }
                }
                self.publish_timeline_error(security).await;
                return false;
            }
        };
        let (session, bars, points) = match normalized {
            Some(result) => {
                let previous_close = self
                    .inner
                    .lock()
                    .await
                    .snapshots
                    .get(security)
                    .and_then(|quote| {
                        quote
                            .last_close_price
                            .is_finite()
                            .then_some(quote.last_close_price)
                    })
                    .map(|value| format!("{value:.6}"));
                (
                    Some(moo::api::MarketSessionMetadata {
                        market_date: result.selected_date.to_string(),
                        session_open: result.session.open.format("%H:%M:%S").to_string(),
                        session_close: result.session.close.format("%H:%M:%S").to_string(),
                        session_minutes: result.session.expected_slots as u16,
                        timezone: result.session.timezone.into(),
                        previous_close,
                    }),
                    result.bars.clone(),
                    result
                        .points
                        .into_iter()
                        .map(|p| p.timeline_point)
                        .collect(),
                )
            }
            None => {
                if allow_compatibility_fallback {
                    match self.client.get_timeline(security.clone()).await {
                        Ok(result) if !result.points.is_empty() => {
                            (result.session, Vec::new(), result.points)
                        }
                        _ => {
                            self.publish_timeline_error(security).await;
                            return false;
                        }
                    }
                } else {
                    (None, Vec::new(), Vec::new())
                }
            }
        };
        tracing::info!(
            target: "timeline_evidence",
            symbol = %moo::api::helpers::format_symbol(security),
            points = points.len(),
            bars = bars.len(),
            has_session = session.is_some(),
            "TIMELINE_DAEMON_BASELINE_READY_TO_APPLY"
        );
        self.apply_timeline_completion(security, session, bars, points)
            .await;
        true
    }

    /// Broadcast the cached timeline snapshot (legacy + keyed variants, plus
    /// the status pair) so a newly registered timeline lease holder receives
    /// the current baseline immediately.  Idempotent and safe to call on every
    /// lease (re)registration: clients deduplicate via generation/revision.
    /// Returns `true` when a ready/empty snapshot was published.
    pub(super) async fn publish_cached_timeline_snapshot(&self, security: &Security) -> bool {
        let inner = self.inner.lock().await;
        let generation = inner.timeline_generation;
        let Some(key) = inner.timeline_repository.key_for_symbol(security) else {
            return false;
        };
        let Some(dataset) = inner.timeline_repository.get(&key) else {
            return false;
        };
        if !matches!(
            dataset.acquisition_state,
            moo::TimelineAcquisitionState::Ready | moo::TimelineAcquisitionState::Empty
        ) {
            return false;
        }
        let snapshot = inner.timeline_repository.snapshot(&key).unwrap();
        let latest = snapshot.points.last();
        tracing::info!(
            target: "timeline_evidence",
            symbol = %moo::api::helpers::format_symbol(security),
            points = snapshot.points.len(),
            status = ?snapshot.status,
            generation = snapshot.generation,
            revision = snapshot.revision,
            "TIMELINE_DAEMON_LEASE_SNAPSHOT"
        );
        moo::timeline_handoff_trace::refresh(
            "DAEMON_TIMELINE_PUBLISH",
            "TimelineSnapshotUpdatedByKey",
            &key,
            snapshot.generation,
            Some(snapshot.revision),
            snapshot.points.len(),
            latest.map(|point| point.time.as_str()),
            latest.map(|point| point.price.as_str()),
            &[
                ("published", "true".into()),
                ("source", "cached_lease_join".into()),
                (
                    "subscriber_count",
                    inner.event_broadcast.receiver_count().to_string(),
                ),
                ("generation", generation.to_string()),
            ],
        );
        let _ = inner
            .event_broadcast
            .send(moo::IpcEvent::TimelineSnapshotUpdated(snapshot.clone()));
        let _ = inner
            .event_broadcast
            .send(moo::IpcEvent::TimelineSnapshotUpdatedByKey(
                moo::TimelineKeySnapshot {
                    key: key.clone(),
                    snapshot: snapshot.clone(),
                },
            ));
        let _ =
            inner
                .event_broadcast
                .send(moo::IpcEvent::TimelineStatus(moo::TimelineStatusUpdate {
                    symbol: security.clone(),
                    status: snapshot.status,
                    generation: snapshot.generation,
                    revision: Some(snapshot.revision),
                }));
        let _ = inner
            .event_broadcast
            .send(moo::IpcEvent::TimelineStatusByKey(
                moo::TimelineKeyStatusUpdate {
                    key,
                    status: snapshot.status,
                    generation: snapshot.generation,
                    revision: Some(snapshot.revision),
                },
            ));
        true
    }
    async fn publish_timeline_snapshot_result(
        &self,
        security: &Security,
        result: GetTimelineResult,
    ) {
        self.apply_timeline_completion(security, result.session, Vec::new(), result.points)
            .await;
    }
    async fn apply_timeline_completion(
        &self,
        security: &Security,
        session: Option<moo::api::MarketSessionMetadata>,
        bars: Vec<moo::CanonicalOhlcvBar>,
        points: Vec<moo::TimelinePointView>,
    ) {
        let point_count = points.len();
        let mut inner = self.inner.lock().await;
        let generation = inner.timeline_generation;
        let key = Self::timeline_key(security, session.as_ref());
        let mut service = std::mem::take(&mut inner.timeline_service);
        let accepted = service
            .install_complete_with_bars(
                &mut inner.timeline_repository,
                key.clone(),
                generation,
                moo::TimelineDatasetSource::CurrentGetRt,
                session,
                bars,
                points,
            )
            .is_ok();
        inner.timeline_service = service;
        tracing::info!(
            target: "timeline_evidence",
            symbol = %moo::api::helpers::format_symbol(security),
            accepted,
            points = point_count,
            has_timeline_lease = inner
                .feed_leases
                .has_active_lease(security, &MarketDataFeed::Timeline),
            "TIMELINE_DAEMON_COMPLETION"
        );
        if accepted
            && inner
                .feed_leases
                .has_active_lease(security, &MarketDataFeed::Timeline)
        {
            let snapshot = inner.timeline_repository.snapshot(&key).unwrap();
            tracing::info!(
                target: "timeline_evidence",
                symbol = %moo::api::helpers::format_symbol(security),
                points = snapshot.points.len(),
                status = ?snapshot.status,
                "TIMELINE_DAEMON_BROADCAST"
            );
            moo::timeline_handoff_trace::emit(
                "daemon_publish",
                "TimelineSnapshotUpdated",
                &key,
                snapshot.generation,
                Some(snapshot.revision),
                snapshot.points.len(),
                Some(snapshot.status),
                None,
            );
            let _ = inner
                .event_broadcast
                .send(moo::IpcEvent::TimelineSnapshotUpdated(snapshot.clone()));
            let keyed_snapshot =
                moo::IpcEvent::TimelineSnapshotUpdatedByKey(moo::TimelineKeySnapshot {
                    key: key.clone(),
                    snapshot: snapshot.clone(),
                });
            moo::timeline_handoff_trace::event(&keyed_snapshot, "daemon_publish");
            let _ = inner.event_broadcast.send(keyed_snapshot);
            let _ = inner.event_broadcast.send(moo::IpcEvent::TimelineStatus(
                moo::TimelineStatusUpdate {
                    symbol: security.clone(),
                    status: snapshot.status,
                    generation: snapshot.generation,
                    revision: Some(snapshot.revision),
                },
            ));
            let _ = inner
                .event_broadcast
                .send(moo::IpcEvent::TimelineStatusByKey(
                    moo::TimelineKeyStatusUpdate {
                        key: key.clone(),
                        status: snapshot.status,
                        generation: snapshot.generation,
                        revision: Some(snapshot.revision),
                    },
                ));
        }
    }
    async fn publish_timeline_error(&self, security: &Security) {
        let mut inner = self.inner.lock().await;
        let generation = inner.timeline_generation;
        let key = inner.timeline_repository.key_for_symbol(security);
        let revision = if let Some(key) = key.as_ref() {
            let mut service = std::mem::take(&mut inner.timeline_service);
            service.mark_error(&mut inner.timeline_repository, key);
            inner.timeline_service = service;
            inner
                .timeline_repository
                .get(key)
                .map(|dataset| dataset.revision)
                .unwrap_or_default()
        } else {
            0
        };
        let _ =
            inner
                .event_broadcast
                .send(moo::IpcEvent::TimelineStatus(moo::TimelineStatusUpdate {
                    symbol: security.clone(),
                    status: moo::TimelineStatus::Error,
                    generation,
                    revision: Some(revision),
                }));
    }
    fn timeline_key(
        security: &Security,
        session: Option<&moo::api::MarketSessionMetadata>,
    ) -> moo::TimelineDatasetKey {
        moo::TimelineDatasetKey {
            symbol: security.clone(),
            requested_trading_date: session.map_or_else(
                || chrono::Utc::now().date_naive().to_string(),
                |s| s.market_date.clone(),
            ),
            interval: moo::TimelineInterval::OneMinute,
            session_scope: moo::TimelineSessionScope::Regular,
        }
    }

    pub async fn warm_cached_timeline_view(&self, security: Security) -> Option<TimelineView> {
        let inner = self.inner.lock().await;
        let key = inner
            .timeline_repository
            .iter()
            .find(|(key, _)| key.symbol == security)
            .map(|(key, _)| key.clone())?;
        let snapshot = inner.timeline_repository.snapshot(&key)?;
        Some(crate::daemon::view::timeline_view(
            security,
            Some(&moo::GetTimelineResult {
                security: snapshot.symbol.clone(),
                points: snapshot.points.clone(),
                update_time: None,
                freshness: None,
                session: snapshot.session.clone(),
            }),
            false,
        ))
    }

    pub async fn canonical_completed_series(
        &self,
        symbol: moo::Security,
    ) -> Option<moo::CanonicalCompletedSeries> {
        let inner = self.inner.lock().await;
        let key = inner.timeline_repository.key_for_symbol(&symbol)?;
        inner.timeline_repository.completed_bars(&key)
    }

    pub async fn timeline_snapshot_by_key(
        &self,
        key: &moo::TimelineDatasetKey,
    ) -> Option<moo::TimelineSnapshot> {
        let inner = self.inner.lock().await;
        inner.timeline_repository.snapshot(key)
    }
}
