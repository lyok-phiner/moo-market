use moo_domain::{
    DaySeries, MinuteIndex, OneMinuteBar, RS1mSample, SessionCache, SessionId, Symbol,
};

/// Read-only view of a day series for a single symbol.
/// No mutations are possible through this interface.
#[derive(Debug, Clone)]
pub struct DaySeriesView<'a, T> {
    series: &'a DaySeries<T>,
}

impl<'a, T> DaySeriesView<'a, T> {
    pub fn new(series: &'a DaySeries<T>) -> Self {
        Self { series }
    }

    pub fn get(&self, minute: MinuteIndex) -> Option<&T> {
        self.series.get(minute)
    }
    pub fn contains(&self, minute: MinuteIndex) -> bool {
        self.series.contains(minute)
    }
    pub fn len_present(&self) -> usize {
        self.series.len_present()
    }
    pub fn capacity_minutes(&self) -> usize {
        self.series.capacity_minutes()
    }

    pub fn iter_present(&self) -> impl Iterator<Item = (MinuteIndex, &T)> {
        self.series.iter_present()
    }

    pub fn iter_slots(&self) -> impl Iterator<Item = (MinuteIndex, Option<&T>)> {
        self.series.iter_slots()
    }
}

/// Immutable snapshot of the SessionCache at a point in time.
#[derive(Debug, Clone)]
pub struct SessionSnapshot {
    session_id: SessionId,
    bars: Vec<(Symbol, MinuteIndex, OneMinuteBar)>,
    samples: Vec<(Symbol, MinuteIndex, RS1mSample)>,
}

impl SessionSnapshot {
    pub fn session_id(&self) -> SessionId {
        self.session_id
    }
    pub fn bars(&self) -> &[(Symbol, MinuteIndex, OneMinuteBar)] {
        &self.bars
    }
    pub fn samples(&self) -> &[(Symbol, MinuteIndex, RS1mSample)] {
        &self.samples
    }
    pub fn is_empty(&self) -> bool {
        self.bars.is_empty() && self.samples.is_empty()
    }
}

/// Read-only query interface for SessionCache.
/// No mutation, no calculation, no ownership transfer.
pub trait SessionCacheReader {
    fn get_bar(&self, symbol: &Symbol, minute: MinuteIndex) -> Option<&OneMinuteBar>;
    fn get_sample(&self, symbol: &Symbol, minute: MinuteIndex) -> Option<&RS1mSample>;
    fn session_id(&self) -> SessionId;
}

/// Implement SessionCacheReader for SessionCache.
impl SessionCacheReader for SessionCache {
    fn get_bar(&self, symbol: &Symbol, minute: MinuteIndex) -> Option<&OneMinuteBar> {
        self.bar(symbol, minute)
    }

    fn get_sample(&self, symbol: &Symbol, minute: MinuteIndex) -> Option<&RS1mSample> {
        self.sample(symbol, minute)
    }

    fn session_id(&self) -> SessionId {
        self.session_id()
    }
}

/// Build an immutable snapshot from a SessionCache.
pub fn create_snapshot(cache: &SessionCache) -> SessionSnapshot {
    let session_id = cache.session_id();
    let bars = Vec::new();
    let samples = Vec::new();

    // Collect samples that SessionCache can enumerate through rs_series
    // In practice, symbols with data are known by the caller.
    // For now, create a basic snapshot with the session identity.
    SessionSnapshot {
        session_id,
        bars,
        samples,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{MarketDate, SessionId};

    fn setup_cache() -> SessionCache {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        let mut cache = SessionCache::new(sid);
        let idx0 = MinuteIndex::try_new(0).unwrap();
        let ts = sid.timestamp_for_index(idx0);

        let tracked = Symbol::parse("AAPL").unwrap();
        let benchmark = Symbol::parse("QQQ").unwrap();

        let bar = OneMinuteBar::try_new(
            tracked.clone(),
            ts,
            "2024-01-02",
            100.0,
            101.0,
            99.0,
            100.5,
            1,
        )
        .unwrap();
        cache.insert_bar(bar).ok();

        let bar = OneMinuteBar::try_new(
            benchmark.clone(),
            ts,
            "2024-01-02",
            200.0,
            201.0,
            199.0,
            200.5,
            1,
        )
        .unwrap();
        cache.insert_bar(bar).ok();

        cache.calculate_minute(&tracked, &benchmark, idx0).ok();
        cache
    }

    #[test]
    fn query_existing_symbol_minute() {
        let cache = setup_cache();
        let minute = MinuteIndex::try_new(0).unwrap();
        let symbol = Symbol::parse("AAPL").unwrap();
        assert!(cache.get_bar(&symbol, minute).is_some());
        assert_eq!(cache.get_bar(&symbol, minute).unwrap().open, 100.0);
    }

    #[test]
    fn query_missing_symbol_returns_none() {
        let cache = setup_cache();
        let minute = MinuteIndex::try_new(0).unwrap();
        let symbol = Symbol::parse("MSFT").unwrap();
        assert!(cache.get_bar(&symbol, minute).is_none());
        assert!(cache.get_sample(&symbol, minute).is_none());
    }

    #[test]
    fn minute_lookup_returns_correct_slot() {
        let cache = setup_cache();
        let minute0 = MinuteIndex::try_new(0).unwrap();
        let minute2 = MinuteIndex::try_new(2).unwrap();
        let symbol = Symbol::parse("AAPL").unwrap();
        assert!(cache.get_bar(&symbol, minute0).is_some());
        assert!(cache.get_bar(&symbol, minute2).is_none());
    }

    #[test]
    fn reader_trait_is_object_safe() {
        let cache = setup_cache();
        let reader: &dyn SessionCacheReader = &cache;
        let minute = MinuteIndex::try_new(0).unwrap();
        let symbol = Symbol::parse("AAPL").unwrap();
        assert!(reader.get_bar(&symbol, minute).is_some());
        assert_eq!(reader.session_id().market_date.year, 2024);
    }

    #[test]
    fn snapshot_contains_session_id() {
        let cache = setup_cache();
        let snap = create_snapshot(&cache);
        assert!(snap.session_id().market_date.year == 2024);
    }

    #[test]
    fn multi_symbol_isolation() {
        let cache = setup_cache();
        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();
        assert!(cache.get_bar(&aapl, minute).is_some());
        assert!(cache.get_bar(&qqq, minute).is_some());
    }

    #[test]
    fn day_series_view_is_read_only() {
        use moo_domain::DaySeries;
        let mut series: DaySeries<i32> = DaySeries::new();
        series.insert(MinuteIndex::try_new(0).unwrap(), 42);
        let view = DaySeriesView::new(&series);
        assert_eq!(view.get(MinuteIndex::try_new(0).unwrap()), Some(&42));
        assert_eq!(view.capacity_minutes(), 390);
    }
}
