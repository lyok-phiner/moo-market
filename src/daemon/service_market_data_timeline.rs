use super::DaemonService;
use crate::{
    api::{CandleView, GetTimelineResult, KlinePeriod, Security, TimelineView},
    daemon::view::timeline_view,
    MarketDataFeed,
};
use chrono::NaiveDate;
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
    normalization: Option<crate::timeline_normalization::TimelineNormalizationResult>,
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
        source: crate::timeline_normalization::TimelineNormalizationError,
    },
}

async fn load_timeline_baseline_with<F, Fut, E>(
    security: &Security,
    selection: crate::timeline_normalization::TimelineDateSelection,
    clock: &impl crate::timeline_normalization::TimelineClock,
    mut request_history: F,
) -> Result<TimelineBaselineLoad, TimelineBaselineLoadError<E>>
where
    F: FnMut(TimelineHistoryRequest) -> Fut,
    Fut: Future<Output = Result<Vec<CandleView>, E>>,
{
    let candidates = crate::timeline_normalization::date_candidates(selection, clock);
    for date in candidates.candidates {
        let session = crate::timeline_normalization::TimelineSessionSpec::for_date(date);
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
                crate::timeline_normalization::TimelineDateSelection::Explicit(_)
            ) {
                return Ok(TimelineBaselineLoad {
                    normalization: None,
                });
            }
            continue;
        }
        match crate::timeline_normalization::normalize_timeline_bars(
            &crate::timeline_normalization::TimelineNormalizationRequest {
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
            Err(crate::timeline_normalization::TimelineNormalizationError::NoValidBars)
                if matches!(
                    selection,
                    crate::timeline_normalization::TimelineDateSelection::Latest
                ) =>
            {
                continue
            }
            Err(crate::timeline_normalization::TimelineNormalizationError::NoValidBars) => {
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
        packet: crate::transport::codec::OpendPacket,
    ) -> Result<(), crate::MooError> {
        if packet.proto_id != crate::opend::QOT_UPDATE_RT_PROTO_ID {
            return Err(crate::MooError::InvalidConfig(format!(
                "replay packet proto_id must be {}, got {}",
                crate::opend::QOT_UPDATE_RT_PROTO_ID,
                packet.proto_id
            )));
        }
        let result = crate::opend::decode_timeline_push(&packet)?;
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
            crate::TimelineDatasetSource::CurrentGetRt,
            session,
            result.points,
        );
        inner.timeline_service = service;
        if let Some(dataset) = inner.timeline_repository.get(&key).cloned() {
            super::service_product_cache_mirror::mirror_timeline_if_enabled(
                &mut inner, &dataset, generation,
            );
        }
    }
    pub async fn recover_timeline_after_generation(&self) {
        let symbols = {
            let mut inner = self.inner.lock().await;
            let active = inner
                .timeline_repository
                .iter()
                .filter(|(key, _)| {
                    inner
                        .feed_leases
                        .has_active_lease(&key.symbol, &MarketDataFeed::Timeline)
                })
                .map(|(key, _)| key.symbol.clone())
                .collect::<Vec<_>>();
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
                crate::timeline_normalization::TimelineDateSelection::Latest,
                true,
            )
            .await;
        }
    }
    pub(super) async fn refresh_timeline_cache_if_missing(&self, security: &Security) {
        self.refresh_timeline_cache_for_selection(
            security,
            crate::timeline_normalization::TimelineDateSelection::Latest,
            false,
        )
        .await;
    }
    async fn refresh_timeline_cache_for_selection(
        &self,
        security: &Security,
        selection: crate::timeline_normalization::TimelineDateSelection,
        allow_compatibility_fallback: bool,
    ) {
        if self
            .inner
            .lock()
            .await
            .timeline_repository
            .iter()
            .any(|(key, _)| &key.symbol == security)
        {
            return;
        }
        let load = load_timeline_baseline_with(
            security,
            selection,
            &crate::timeline_normalization::SystemTimelineClock,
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
            Ok(load) => load.normalization,
            Err(_) => {
                if allow_compatibility_fallback {
                    if let Ok(result) = self.client.get_timeline(security.clone()).await {
                        if !result.points.is_empty() {
                            self.publish_timeline_snapshot_result(security, result)
                                .await;
                            return;
                        }
                    }
                }
                self.publish_timeline_error(security).await;
                return;
            }
        };
        let (session, points) = match normalized {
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
                    Some(crate::api::MarketSessionMetadata {
                        market_date: result.selected_date.to_string(),
                        session_open: result.session.open.format("%H:%M:%S").to_string(),
                        session_close: result.session.close.format("%H:%M:%S").to_string(),
                        session_minutes: result.session.expected_slots as u16,
                        timezone: result.session.timezone.into(),
                        previous_close,
                    }),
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
                        Ok(result) if !result.points.is_empty() => (result.session, result.points),
                        _ => {
                            self.publish_timeline_error(security).await;
                            return;
                        }
                    }
                } else {
                    (None, Vec::new())
                }
            }
        };
        self.apply_timeline_completion(security, session, points)
            .await;
    }
    async fn publish_timeline_snapshot_result(
        &self,
        security: &Security,
        result: GetTimelineResult,
    ) {
        self.apply_timeline_completion(security, result.session, result.points)
            .await;
    }
    async fn apply_timeline_completion(
        &self,
        security: &Security,
        session: Option<crate::api::MarketSessionMetadata>,
        points: Vec<crate::TimelinePointView>,
    ) {
        let point_count = points.len();
        let mut inner = self.inner.lock().await;
        let generation = inner.timeline_generation;
        let key = Self::timeline_key(security, session.as_ref());
        let mut service = std::mem::take(&mut inner.timeline_service);
        let accepted = service
            .install_complete(
                &mut inner.timeline_repository,
                key.clone(),
                generation,
                crate::TimelineDatasetSource::CurrentGetRt,
                session,
                points,
            )
            .is_ok();
        inner.timeline_service = service;
        tracing::info!(
            target: "timeline_evidence",
            symbol = %crate::api::helpers::format_symbol(security),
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
                symbol = %crate::api::helpers::format_symbol(security),
                points = snapshot.points.len(),
                status = ?snapshot.status,
                "TIMELINE_DAEMON_BROADCAST"
            );
            crate::timeline_handoff_trace::emit(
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
                .send(crate::IpcEvent::TimelineSnapshotUpdated(snapshot.clone()));
            let keyed_snapshot =
                crate::IpcEvent::TimelineSnapshotUpdatedByKey(crate::TimelineKeySnapshot {
                    key: key.clone(),
                    snapshot: snapshot.clone(),
                });
            crate::timeline_handoff_trace::event(&keyed_snapshot, "daemon_publish");
            let _ = inner.event_broadcast.send(keyed_snapshot);
            let _ = inner.event_broadcast.send(crate::IpcEvent::TimelineStatus(
                crate::TimelineStatusUpdate {
                    symbol: security.clone(),
                    status: snapshot.status,
                    generation: snapshot.generation,
                    revision: Some(snapshot.revision),
                },
            ));
            let _ = inner
                .event_broadcast
                .send(crate::IpcEvent::TimelineStatusByKey(
                    crate::TimelineKeyStatusUpdate {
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
        let _ = inner.event_broadcast.send(crate::IpcEvent::TimelineStatus(
            crate::TimelineStatusUpdate {
                symbol: security.clone(),
                status: crate::TimelineStatus::Error,
                generation,
                revision: Some(revision),
            },
        ));
    }
    fn timeline_key(
        security: &Security,
        session: Option<&crate::api::MarketSessionMetadata>,
    ) -> crate::TimelineDatasetKey {
        crate::TimelineDatasetKey {
            symbol: security.clone(),
            requested_trading_date: session.map_or_else(
                || chrono::Utc::now().date_naive().to_string(),
                |s| s.market_date.clone(),
            ),
            interval: crate::TimelineInterval::OneMinute,
            session_scope: crate::TimelineSessionScope::Regular,
        }
    }

    pub async fn timeline_snapshot_by_key(
        &self,
        key: &crate::TimelineDatasetKey,
    ) -> Option<crate::TimelineSnapshot> {
        let inner = self.inner.lock().await;
        inner.timeline_repository.snapshot(key)
    }

    pub async fn timeline_view(&self, security: Security) -> TimelineView {
        let inner = self.inner.lock().await;
        let requested = inner
            .feed_leases
            .has_active_lease(&security, &MarketDataFeed::Timeline);
        let snapshot = inner
            .timeline_repository
            .iter()
            .find(|(key, _)| key.symbol == security)
            .and_then(|(key, _)| inner.timeline_repository.snapshot(key));
        drop(inner);
        super::service_product_cache_mirror::shadow_compare_legacy_timeline_view(self, &security)
            .await;
        let timeline = snapshot.as_ref().map(|s| crate::GetTimelineResult {
            security: s.symbol.clone(),
            points: s.points.clone(),
            update_time: None,
            freshness: None,
            session: s.session.clone(),
        });
        timeline_view(security, timeline.as_ref(), requested)
    }
}
