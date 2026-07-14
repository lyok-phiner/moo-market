use std::{
    collections::{HashMap, HashSet},
    sync::atomic::{AtomicU64, Ordering as AtomicOrdering},
    time::{Duration, SystemTime},
};

use crate::{
    daemon::cache::{CachePolicy, CacheValue, SystemClock, TtlCache},
    GetMarketSnapshotResult, GetPlateSetResult, IndustryMonitorEntry, Market, MooError, PlateInfo,
    PlateSetType, Security, UsIndustryDirectionalRankings,
};
use tokio::{sync::Mutex, time::Instant};

const UNIVERSE_CACHE_KEY: &str = "US_INDUSTRY";
const SNAPSHOT_CHUNK_SIZE: usize = 200;
const GAINERS_COUNT: usize = 20;
const LOSERS_COUNT: usize = 10;
const RESULT_TTL: Duration = Duration::from_secs(7);

pub type UniverseCache = TtlCache<&'static str, Vec<PlateInfo>, SystemClock>;

#[derive(Default)]
struct MonitorResultState {
    result: Option<UsIndustryDirectionalRankings>,
    fetched_at: Option<Instant>,
}

pub struct UsIndustryMonitor {
    universe: UniverseCache,
    result: Mutex<MonitorResultState>,
    load_lock: Mutex<()>,
    refresh_generation: AtomicU64,
}

impl UsIndustryMonitor {
    pub fn new() -> Self {
        Self {
            universe: TtlCache::new(
                "us_industry_universe",
                CachePolicy {
                    found_ttl: Duration::from_secs(7 * 24 * 60 * 60),
                    not_found_ttl: Duration::from_secs(24 * 60 * 60),
                    stale_if_error: Some(Duration::from_secs(30 * 24 * 60 * 60)),
                    max_entries: 1,
                },
                SystemClock,
            ),
            result: Mutex::new(MonitorResultState::default()),
            load_lock: Mutex::new(()),
            refresh_generation: AtomicU64::new(0),
        }
    }

    pub async fn get(
        &self,
        client: &dyn super::DaemonQuoteClient,
    ) -> Result<UsIndustryDirectionalRankings, MooError> {
        if let Some(result) = self.fresh_result().await {
            tracing::debug!(
                published_gainers = result.gainers.len(),
                published_losers = result.losers.len(),
                "US industry result cache hit"
            );
            return Ok(result);
        }
        let _load_guard = self.load_lock.lock().await;
        if let Some(result) = self.fresh_result().await {
            tracing::debug!(
                published_gainers = result.gainers.len(),
                published_losers = result.losers.len(),
                "US industry result singleflight hit"
            );
            return Ok(result);
        }
        let generation = self
            .refresh_generation
            .fetch_add(1, AtomicOrdering::Relaxed)
            + 1;
        let started = std::time::Instant::now();
        match self.refresh(client).await {
            Ok(result) => {
                let mut state = self.result.lock().await;
                state.result = Some(result.clone());
                state.fetched_at = Some(Instant::now());
                tracing::info!(
                    generation,
                    source_plate_count = result.source_count,
                    valid_snapshot_count = result.valid_count,
                    positive_count = result.positive_count,
                    negative_count = result.negative_count,
                    published_gainers = result.gainers.len(),
                    published_losers = result.losers.len(),
                    snapshot_request_count = result.source_count.div_ceil(SNAPSHOT_CHUNK_SIZE),
                    refresh_duration_ms = started.elapsed().as_millis(),
                    "US industry refresh completed"
                );
                Ok(result)
            }
            Err(error) => {
                let previous = self.result.lock().await.result.clone();
                tracing::warn!(
                    generation,
                    ?error,
                    retained_gainers = previous.as_ref().map(|result| result.gainers.len()),
                    retained_losers = previous.as_ref().map(|result| result.losers.len()),
                    refresh_duration_ms = started.elapsed().as_millis(),
                    "US industry refresh failed"
                );
                Err(error)
            }
        }
    }

    async fn fresh_result(&self) -> Option<UsIndustryDirectionalRankings> {
        let state = self.result.lock().await;
        state
            .fetched_at
            .filter(|at| at.elapsed() < RESULT_TTL)
            .and(state.result.clone())
    }

    async fn refresh(
        &self,
        client: &dyn super::DaemonQuoteClient,
    ) -> Result<UsIndustryDirectionalRankings, MooError> {
        let universe = self.resolve_universe(client).await?;
        let securities: Vec<_> = universe
            .iter()
            .map(|plate| plate.security.clone())
            .collect();
        let mut snapshots = Vec::new();
        let mut first_error = None;
        for chunk in securities.chunks(SNAPSHOT_CHUNK_SIZE) {
            match client.get_market_snapshot(chunk.to_vec()).await {
                Ok(values) => snapshots.extend(values),
                Err(error) => {
                    first_error.get_or_insert(error);
                }
            }
        }
        if snapshots.is_empty() {
            if let Some(error) = first_error {
                return Err(error);
            }
        }
        Ok(rank_directional(&universe, snapshots))
    }

    async fn resolve_universe(
        &self,
        client: &dyn super::DaemonQuoteClient,
    ) -> Result<Vec<PlateInfo>, MooError> {
        let initial = self.universe.lookup_many(&[UNIVERSE_CACHE_KEY]).await;
        if let Some(CacheValue::Found(value)) = initial.fresh.get(UNIVERSE_CACHE_KEY) {
            tracing::debug!(
                universe_count = value.len(),
                "US industry universe cache hit"
            );
            return Ok(value.clone());
        }
        let _guard = self.universe.load_guard().await;
        let checked = self.universe.lookup_many(&[UNIVERSE_CACHE_KEY]).await;
        if let Some(CacheValue::Found(value)) = checked.fresh.get(UNIVERSE_CACHE_KEY) {
            tracing::debug!(
                universe_count = value.len(),
                "US industry universe singleflight hit"
            );
            return Ok(value.clone());
        }
        match client
            .get_plate_set(Market::Us, PlateSetType::Industry)
            .await
        {
            Ok(result) => {
                let raw_record_count = result.plates.len();
                let normalized = normalize_universe(result);
                let value = if normalized.is_empty() {
                    CacheValue::NotFound
                } else {
                    CacheValue::Found(normalized.clone())
                };
                self.universe
                    .insert_many([(UNIVERSE_CACHE_KEY, value)])
                    .await;
                tracing::info!(
                    raw_record_count,
                    normalized_count = normalized.len(),
                    duplicate_count = raw_record_count.saturating_sub(normalized.len()),
                    first_code = normalized.first().map(|plate| plate.security.code.as_str()),
                    last_code = normalized.last().map(|plate| plate.security.code.as_str()),
                    sample = ?bounded_universe_sample(&normalized),
                    "US industry universe loaded"
                );
                if normalized.is_empty() {
                    Err(MooError::UnexpectedResponse(
                        "US industry universe is empty".into(),
                    ))
                } else {
                    Ok(normalized)
                }
            }
            Err(error) => checked
                .stale_found
                .get(UNIVERSE_CACHE_KEY)
                .cloned()
                .ok_or(error),
        }
    }
}

pub fn normalize_universe(result: GetPlateSetResult) -> Vec<PlateInfo> {
    let mut dedup = HashMap::new();
    for plate in result.plates {
        if plate.security.market == Market::Us && plate.plate_type == PlateSetType::Industry {
            dedup.insert(plate.security.clone(), plate);
        }
    }
    let mut plates: Vec<_> = dedup.into_values().collect();
    plates.sort_by(|left, right| left.security.code.cmp(&right.security.code));
    plates
}

fn bounded_universe_sample(plates: &[PlateInfo]) -> Vec<String> {
    plates
        .iter()
        .take(5)
        .map(|plate| {
            format!(
                "{}:{}:{:?}",
                plate.security.code, plate.name, plate.plate_type
            )
        })
        .collect()
}

pub fn rank_directional(
    universe: &[PlateInfo],
    snapshots: Vec<GetMarketSnapshotResult>,
) -> UsIndustryDirectionalRankings {
    let names: HashMap<_, _> = universe
        .iter()
        .map(|plate| (plate.security.clone(), plate.name.clone()))
        .collect();
    let allowed: HashSet<_> = names.keys().cloned().collect();
    let mut dedup = HashMap::new();
    for snapshot in snapshots {
        if allowed.contains(&snapshot.security) {
            dedup.insert(snapshot.security.clone(), snapshot);
        }
    }
    let entries: Vec<_> = dedup
        .into_values()
        .filter_map(|snapshot| entry_from_snapshot(snapshot, &names))
        .collect();
    let valid_count = entries.len();
    let mut gainers: Vec<_> = entries
        .iter()
        .filter(|entry| entry.change_rate > 0.0)
        .cloned()
        .collect();
    let mut losers: Vec<_> = entries
        .into_iter()
        .filter(|entry| entry.change_rate < 0.0)
        .collect();
    let positive_count = gainers.len();
    let negative_count = losers.len();
    gainers.sort_by(|left, right| {
        right
            .change_rate
            .total_cmp(&left.change_rate)
            .then_with(|| left.plate.code.cmp(&right.plate.code))
    });
    losers.sort_by(|left, right| {
        left.change_rate
            .total_cmp(&right.change_rate)
            .then_with(|| left.plate.code.cmp(&right.plate.code))
    });
    gainers.truncate(GAINERS_COUNT);
    losers.truncate(LOSERS_COUNT);
    UsIndustryDirectionalRankings {
        gainers,
        losers,
        fetched_at: SystemTime::now(),
        source_count: universe.len(),
        valid_count,
        positive_count,
        negative_count,
    }
}

fn entry_from_snapshot(
    snapshot: GetMarketSnapshotResult,
    names: &HashMap<Security, String>,
) -> Option<IndustryMonitorEntry> {
    let quote = snapshot.quote?;
    if !quote.plate_valid {
        return None;
    }
    let last = quote.last_price?;
    let previous = quote.prev_close_price?;
    if !last.is_finite() || !previous.is_finite() || previous <= 0.0 {
        return None;
    }
    let change_value = last - previous;
    let change_rate = change_value / previous * 100.0;
    if !change_rate.is_finite() {
        return None;
    }
    Some(IndustryMonitorEntry {
        plate: snapshot.security.clone(),
        plate_name: names.get(&snapshot.security)?.clone(),
        last_price: Some(last),
        change_rate,
        change_value: Some(change_value),
        raise_count: quote.plate_raise_count,
        fall_count: quote.plate_fall_count,
        equal_count: quote.plate_equal_count,
        market_update_time: quote.update_time,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{MarketSnapshotQuote, SecurityType};

    fn plate(code: &str, name: &str) -> PlateInfo {
        let mut security = Security::new(Market::Us, code);
        security.security_type = SecurityType::Plate;
        PlateInfo {
            security,
            name: name.into(),
            plate_type: PlateSetType::Industry,
        }
    }

    fn snapshot(plate: &PlateInfo, last: f64, previous: f64) -> GetMarketSnapshotResult {
        GetMarketSnapshotResult {
            security: plate.security.clone(),
            quote: Some(MarketSnapshotQuote {
                security: plate.security.clone(),
                name: Some(plate.name.clone()),
                update_time: Some("2026-07-13 10:00:00".into()),
                last_price: Some(last),
                open_price: None,
                high_price: None,
                low_price: None,
                prev_close_price: Some(previous),
                volume: None,
                turnover: None,
                plate_valid: true,
                plate_raise_count: Some(10),
                plate_fall_count: Some(5),
                plate_equal_count: Some(1),
            }),
        }
    }

    #[test]
    fn normalization_filters_deduplicates_and_sorts() {
        let mut hk = plate("HK.X", "HK");
        hk.security.market = Market::Hk;
        let mut concept = plate("US.C", "Concept");
        concept.plate_type = PlateSetType::Concept;
        let result = GetPlateSetResult {
            market: Market::Us,
            plate_type: PlateSetType::Industry,
            plates: vec![plate("US.B", "B"), hk, concept, plate("US.A", "A")],
        };
        let values = normalize_universe(result);
        assert_eq!(
            values
                .iter()
                .map(|p| p.security.code.as_str())
                .collect::<Vec<_>>(),
            ["US.A", "US.B"]
        );
    }

    #[test]
    fn directional_ranking_truncates_sorts_and_excludes_zero() {
        let universe: Vec<_> = (0..40)
            .map(|index| plate(&format!("US.{index:02}"), &format!("Industry {index}")))
            .collect();
        let snapshots = universe
            .iter()
            .enumerate()
            .map(|(index, plate)| {
                let last = if index < 25 {
                    101.0 + index as f64
                } else if index < 37 {
                    90.0 + (index - 25) as f64 / 2.0
                } else {
                    100.0
                };
                snapshot(plate, last, 100.0)
            })
            .collect();
        let result = rank_directional(&universe, snapshots);
        assert_eq!(result.gainers.len(), 20);
        assert_eq!(result.losers.len(), 10);
        assert_eq!(result.positive_count, 25);
        assert_eq!(result.negative_count, 12);
        assert!(result
            .gainers
            .windows(2)
            .all(|p| p[0].change_rate >= p[1].change_rate));
        assert!(result
            .losers
            .windows(2)
            .all(|p| p[0].change_rate <= p[1].change_rate));
        assert!(result.gainers.iter().all(|e| e.change_rate > 0.0));
        assert!(result.losers.iter().all(|e| e.change_rate < 0.0));
        assert_eq!(result.valid_count, 40);
    }

    #[test]
    fn ties_use_canonical_code_and_short_lists_remain_short() {
        let universe = vec![plate("US.B", "B"), plate("US.A", "A"), plate("US.C", "C")];
        let result = rank_directional(
            &universe,
            vec![
                snapshot(&universe[0], 101.0, 100.0),
                snapshot(&universe[1], 101.0, 100.0),
                snapshot(&universe[2], 99.0, 100.0),
            ],
        );
        assert_eq!(
            result
                .gainers
                .iter()
                .map(|e| e.plate.code.as_str())
                .collect::<Vec<_>>(),
            ["US.A", "US.B"]
        );
        assert_eq!(result.losers.len(), 1);
    }
}
