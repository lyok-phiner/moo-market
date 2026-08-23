use std::collections::HashMap;

use moo_domain::{
    DaySeries, InsertOutcome, MinuteIndex, RS1mSample, RsCanonicalProvenance, Symbol,
};

/// Dedicated store for computed RS1mSample results.
/// Each symbol has a 390-slot DaySeries (one per session minute).
/// Replace-on-same-minute semantics: inserting a sample for the same
/// (symbol, minute) replaces the previous sample.
#[derive(Debug, Clone)]
pub struct RSStore {
    series_by_symbol: HashMap<Symbol, DaySeries<RS1mSample>>,
    provenance_by_symbol: HashMap<Symbol, RsCanonicalProvenance>,
    /// Monotonic aggregate data-change revision.
    revision: u64,
    /// Per-symbol revisions used by isolated snapshot consumers.
    symbol_revisions: HashMap<Symbol, u64>,
    /// GOV-015 — monotonic revision of the derived live output (forming-minute
    /// projection). Bumped on install/clear so render caching can distinguish
    /// live-tail changes from completed-series changes.
    pub(crate) live_output_revisions: HashMap<Symbol, u64>,
    live_by_symbol: HashMap<Symbol, LiveRsEnvelope>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LiveRsEnvelope {
    pub symbol: Symbol,
    pub benchmark: Symbol,
    pub sample: RS1mSample,
    pub tracked_completed_revision: u64,
    pub tracked_live_revision: u64,
    pub benchmark_completed_revision: u64,
    pub benchmark_live_revision: u64,
    pub forming_minute: String,
    pub market_session: String,
    pub calculation_version: String,
}

impl RSStore {
    pub fn new() -> Self {
        Self {
            series_by_symbol: HashMap::new(),
            provenance_by_symbol: HashMap::new(),
            revision: 0,
            symbol_revisions: HashMap::new(),
            live_output_revisions: HashMap::new(),
            live_by_symbol: HashMap::new(),
        }
    }

    /// Current data-change revision. Increments only when a sample is
    /// inserted or replaced for a (symbol, minute) slot.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn clear_live(&mut self, symbol: &Symbol) {
        if self.live_by_symbol.remove(symbol).is_some() {
            *self
                .live_output_revisions
                .entry(symbol.clone())
                .or_default() += 1;
        }
    }

    pub fn live(&self, symbol: &Symbol) -> Option<&LiveRsEnvelope> {
        self.live_by_symbol.get(symbol)
    }
    pub fn install_live(&mut self, symbol: &Symbol, envelope: LiveRsEnvelope) {
        self.live_by_symbol.insert(symbol.clone(), envelope);
        *self
            .live_output_revisions
            .entry(symbol.clone())
            .or_default() += 1;
    }

    pub fn provenance(&self, symbol: &Symbol) -> Option<&RsCanonicalProvenance> {
        self.provenance_by_symbol.get(symbol)
    }

    pub fn symbol_revision(&self, symbol: &Symbol) -> u64 {
        self.symbol_revisions.get(symbol).copied().unwrap_or(0)
    }

    pub(crate) fn transaction_snapshot(
        &self,
    ) -> (
        HashMap<Symbol, DaySeries<RS1mSample>>,
        u64,
        HashMap<Symbol, u64>,
    ) {
        (
            self.series_by_symbol.clone(),
            self.revision,
            self.symbol_revisions.clone(),
        )
    }

    pub(crate) fn restore_transaction_snapshot(
        &mut self,
        snapshot: (
            HashMap<Symbol, DaySeries<RS1mSample>>,
            u64,
            HashMap<Symbol, u64>,
        ),
    ) {
        self.series_by_symbol = snapshot.0;
        self.revision = snapshot.1;
        self.symbol_revisions = snapshot.2;
    }

    /// Insert or replace an RS1mSample for a (symbol, minute) pair.
    pub fn insert_sample(
        &mut self,
        symbol: Symbol,
        minute: MinuteIndex,
        sample: RS1mSample,
    ) -> InsertOutcome {
        let outcome = self
            .series_by_symbol
            .entry(symbol.clone())
            .or_default()
            .insert(minute, sample);
        if outcome != InsertOutcome::Unchanged {
            self.revision = self.revision.saturating_add(1);
            *self.symbol_revisions.entry(symbol).or_default() += 1;
        }
        outcome
    }

    /// BUGFIX-B07: atomically commit a batch of samples for one symbol with a
    /// single public revision increment.  Returns the number of samples that
    /// actually changed store state.  Historical hydration must use this so a
    /// 390-point batch produces exactly one revision bump, one cache
    /// invalidation, and one render-model rebuild.
    pub fn insert_batch(
        &mut self,
        symbol: Symbol,
        samples: impl IntoIterator<Item = (MinuteIndex, RS1mSample)>,
    ) -> usize {
        let series = self.series_by_symbol.entry(symbol.clone()).or_default();
        let mut changed = 0usize;
        for (minute, sample) in samples {
            if series.insert(minute, sample) != InsertOutcome::Unchanged {
                changed += 1;
            }
        }
        if changed > 0 {
            self.revision = self.revision.saturating_add(1);
            *self.symbol_revisions.entry(symbol).or_default() += 1;
        }
        changed
    }

    /// BUGFIX-B08: atomically install a MULTI-symbol batch with a SINGLE
    /// public revision increment across the whole batch.  Returns the number
    /// of samples that changed store state.  This is the one store
    /// transaction for an entire historical hydration generation.
    pub fn install_multi_with_provenance(
        &mut self,
        entries: impl IntoIterator<
            Item = (
                Symbol,
                Vec<(MinuteIndex, RS1mSample)>,
                RsCanonicalProvenance,
            ),
        >,
    ) -> usize {
        let mut changed = 0usize;
        let mut entry_symbols = Vec::new();
        for (symbol, samples, provenance) in entries {
            entry_symbols.push(symbol.clone());
            self.provenance_by_symbol.insert(symbol.clone(), provenance);
            let series = self.series_by_symbol.entry(symbol.clone()).or_default();
            for (minute, sample) in samples {
                if series.insert(minute, sample) != InsertOutcome::Unchanged {
                    changed += 1;
                }
            }
        }
        if changed > 0 {
            self.revision = self.revision.saturating_add(1);
            for symbol in entry_symbols {
                *self.symbol_revisions.entry(symbol).or_default() += 1;
            }
        }
        changed
    }

    /// Atomically replace one symbol's complete current-session series and
    /// bump the public revision once. Used only by exceptional corrections.
    pub fn replace_series(
        &mut self,
        symbol: Symbol,
        samples: impl IntoIterator<Item = (MinuteIndex, RS1mSample)>,
    ) -> usize {
        let mut series = DaySeries::new();
        let mut changed = 0usize;
        for (minute, sample) in samples {
            if series.insert(minute, sample) != InsertOutcome::Unchanged {
                changed += 1;
            }
        }
        self.series_by_symbol.insert(symbol.clone(), series);
        if changed > 0 {
            self.revision = self.revision.saturating_add(1);
            *self.symbol_revisions.entry(symbol).or_default() += 1;
        }
        changed
    }

    pub fn install_multi(
        &mut self,
        entries: impl IntoIterator<Item = (Symbol, Vec<(MinuteIndex, RS1mSample)>)>,
    ) -> usize {
        self.install_multi_with_provenance(entries.into_iter().map(|(s, v)| {
            (
                s,
                v,
                RsCanonicalProvenance::legacy_private("cumulative-session-v2"),
            )
        }))
    }

    /// Retrieve a sample by symbol and minute.
    pub fn get_sample(&self, symbol: &Symbol, minute: MinuteIndex) -> Option<&RS1mSample> {
        self.series_by_symbol.get(symbol)?.get(minute)
    }

    /// Get the full DaySeries for a symbol.
    pub fn series(&self, symbol: &Symbol) -> Option<&DaySeries<RS1mSample>> {
        self.series_by_symbol.get(symbol)
    }

    /// Number of symbols with data.
    pub fn len(&self) -> usize {
        self.series_by_symbol.len()
    }
    pub fn is_empty(&self) -> bool {
        self.series_by_symbol.is_empty()
    }

    /// List all symbols that have RS data.
    pub fn symbols(&self) -> Vec<Symbol> {
        self.series_by_symbol.keys().cloned().collect()
    }

    /// Clear all data (e.g., for a new session). Resets the revision.
    pub fn clear(&mut self) {
        self.series_by_symbol.clear();
        self.provenance_by_symbol.clear();
        self.symbol_revisions.clear();
        self.live_output_revisions.clear();
        self.live_by_symbol.clear();
        self.revision = 0;
    }
}

impl Default for RSStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{RS1mSampleStatus, Rs1mValue, UtcMillis};

    fn sample(symbol: &str, minute: u16, value: f64) -> RS1mSample {
        let sym = Symbol::parse(symbol).unwrap();
        let bench = Symbol::parse("QQQ").unwrap();
        RS1mSample {
            symbol: sym,
            benchmark: bench,
            minute_ts: UtcMillis::from_unix_millis(minute as i64 * 60_000),
            value: Some(Rs1mValue::try_new(value).unwrap()),
            symbol_return: Some(value),
            benchmark_return: Some(0.0),
            status: RS1mSampleStatus::Valid,
            quality: Default::default(),
        }
    }

    #[test]
    fn first_insert_store_has_data() {
        let mut store = RSStore::new();
        assert!(store.is_empty());

        let sym = Symbol::parse("AAPL").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();
        let outcome = store.insert_sample(sym.clone(), minute, sample("AAPL", 0, 0.005));
        assert_eq!(outcome, InsertOutcome::Inserted);
        assert_eq!(store.len(), 1);
        assert!(!store.is_empty());
    }

    #[test]
    fn same_minute_replaces() {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();

        assert_eq!(
            store.insert_sample(sym.clone(), minute, sample("AAPL", 0, 0.005)),
            InsertOutcome::Inserted
        );
        assert_eq!(
            store.insert_sample(sym.clone(), minute, sample("AAPL", 0, 0.010)),
            InsertOutcome::Replaced
        );

        let stored = store.get_sample(&sym, minute).unwrap();
        assert!((stored.value.unwrap().as_decimal() - 0.010).abs() < 1e-12);
    }

    #[test]
    fn multi_symbol_isolation() {
        let mut store = RSStore::new();
        let aapl = Symbol::parse("AAPL").unwrap();
        let qqq = Symbol::parse("QQQ").unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        store.insert_sample(aapl.clone(), m0, sample("AAPL", 0, 0.005));
        store.insert_sample(qqq.clone(), m0, sample("QQQ", 0, 0.010));

        assert_eq!(store.len(), 2);
        assert!(store.get_sample(&aapl, m0).is_some());
        assert!(store.get_sample(&qqq, m0).is_some());

        let symbols = store.symbols();
        assert_eq!(symbols.len(), 2);
    }

    #[test]
    fn missing_symbol_returns_none() {
        let store = RSStore::new();
        let minute = MinuteIndex::try_new(0).unwrap();
        let sym = Symbol::parse("AAPL").unwrap();

        assert!(store.get_sample(&sym, minute).is_none());
        assert!(store.series(&sym).is_none());
    }

    #[test]
    fn clear_removes_all_data() {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();

        store.insert_sample(sym.clone(), minute, sample("AAPL", 0, 0.005));
        assert_eq!(store.len(), 1);

        store.clear();
        assert!(store.is_empty());
        assert_eq!(store.len(), 0);
    }

    fn live_envelope(symbol: &Symbol, benchmark: &Symbol) -> LiveRsEnvelope {
        LiveRsEnvelope {
            symbol: symbol.clone(),
            benchmark: benchmark.clone(),
            sample: sample(symbol.as_str(), 0, 0.01),
            tracked_completed_revision: 0,
            tracked_live_revision: 0,
            benchmark_completed_revision: 0,
            benchmark_live_revision: 0,
            forming_minute: "0".into(),
            market_session: "2024-01-02".into(),
            calculation_version: "test".into(),
        }
    }

    #[test]
    fn gov045b_effective_and_ineffective_live_clear_revisions() {
        let x = Symbol::parse("US.AAPL").unwrap();
        let y = Symbol::parse("US.MSFT").unwrap();
        let benchmark = Symbol::parse("US.QQQ").unwrap();
        let mut store = RSStore::new();
        let completed_before = store.symbol_revision(&x);
        let y_before = (
            store.symbol_revision(&y),
            store.live_output_revisions.get(&y).copied().unwrap_or(0),
        );

        store.install_live(&x, live_envelope(&x, &benchmark));
        let live_after_install = store.live_output_revisions[&x];
        assert_eq!(store.symbol_revision(&x), completed_before);
        store.clear_live(&x);
        let live_after_clear = store.live_output_revisions[&x];
        assert!(live_after_clear > live_after_install);
        assert_eq!(store.symbol_revision(&x), completed_before);
        store.clear_live(&x);
        assert_eq!(store.live_output_revisions[&x], live_after_clear);
        assert_eq!(
            (
                store.symbol_revision(&y),
                store.live_output_revisions.get(&y).copied().unwrap_or(0)
            ),
            y_before
        );
    }

    #[test]
    fn gov045b_noop_completed_insert_preserves_revisions() {
        let x = Symbol::parse("US.AAPL").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();
        let mut store = RSStore::new();
        assert_eq!(
            store.insert_sample(x.clone(), minute, sample("US.AAPL", 0, 0.1)),
            InsertOutcome::Inserted
        );
        let before = (
            store.symbol_revision(&x),
            store.live_output_revisions.get(&x).copied().unwrap_or(0),
        );
        assert_eq!(
            store.insert_sample(x.clone(), minute, sample("US.AAPL", 0, 0.1)),
            InsertOutcome::Unchanged
        );
        assert_eq!(
            (
                store.symbol_revision(&x),
                store.live_output_revisions.get(&x).copied().unwrap_or(0)
            ),
            before
        );
    }

    #[test]
    fn gov045b_completed_and_live_revisions_are_independent_by_symbol() {
        let x = Symbol::parse("US.AAPL").unwrap();
        let y = Symbol::parse("US.MSFT").unwrap();
        let minute = MinuteIndex::try_new(0).unwrap();
        let mut store = RSStore::new();
        store.insert_sample(y.clone(), minute, sample("US.MSFT", 0, 0.2));
        let y_before = (
            store.symbol_revision(&y),
            store.live_output_revisions.get(&y).copied().unwrap_or(0),
        );
        store.insert_sample(x.clone(), minute, sample("US.AAPL", 0, 0.1));
        let x_completed = store.symbol_revision(&x);
        store.install_live(&x, live_envelope(&x, &Symbol::parse("US.QQQ").unwrap()));
        assert_eq!(store.symbol_revision(&x), x_completed);
        assert!(store.live_output_revisions[&x] > 0);
        assert_eq!(
            (
                store.symbol_revision(&y),
                store.live_output_revisions.get(&y).copied().unwrap_or(0)
            ),
            y_before
        );
    }

    #[test]
    fn series_has_correct_capacity() {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();

        for i in 0..390u16 {
            let minute = MinuteIndex::try_new(i).unwrap();
            store.insert_sample(sym.clone(), minute, sample("AAPL", i, i as f64 * 0.001));
        }

        let series = store.series(&sym).unwrap();
        assert_eq!(series.capacity_minutes(), 390);
        assert_eq!(series.len_present(), 390);
    }

    #[test]
    fn p069_multi_install_keeps_samples_and_provenance_same_generation() {
        let mut store = RSStore::new();
        let a = Symbol::parse("US.AAPL").unwrap();
        let b = Symbol::parse("US.MSFT").unwrap();
        let m = MinuteIndex::try_new(0).unwrap();
        let pa = RsCanonicalProvenance::legacy_private("p069-old");
        let pb = RsCanonicalProvenance::legacy_private("p069-new");
        let changed = store.install_multi_with_provenance(vec![
            (a.clone(), vec![(m, sample("AAPL", 0, 1.0))], pa.clone()),
            (b.clone(), vec![(m, sample("AAPL", 0, 2.0))], pb.clone()),
        ]);
        assert_eq!(changed, 2);
        assert_eq!(store.revision(), 1);
        assert_eq!(store.provenance(&a), Some(&pa));
        assert_eq!(store.provenance(&b), Some(&pb));
        assert!(store.get_sample(&a, m).is_some());
        assert!(store.get_sample(&b, m).is_some());
    }

    #[test]
    fn deterministic_insert_order() {
        let mut store = RSStore::new();
        let sym = Symbol::parse("AAPL").unwrap();

        let m1 = MinuteIndex::try_new(1).unwrap();
        let m0 = MinuteIndex::try_new(0).unwrap();

        // Insert out of order
        store.insert_sample(sym.clone(), m1, sample("AAPL", 1, 0.010));
        store.insert_sample(sym.clone(), m0, sample("AAPL", 0, 0.005));

        // Iteration should be in minute order
        let series = store.series(&sym).unwrap();
        let values: Vec<_> = series
            .iter_present()
            .map(|(_, s)| s.value.unwrap().as_decimal())
            .collect();
        assert_eq!(values, vec![0.005, 0.010]);
    }
}
