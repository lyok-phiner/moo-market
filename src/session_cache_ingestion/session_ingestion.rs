use moo_domain::{DomainError, InsertOutcome, OneMinuteBar, SessionCache};

/// Outcome of ingesting a completed bar into the SessionCache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IngestionOutcome {
    pub bar_insert: InsertOutcome,
}

/// Ingest a completed OneMinuteBar into the SessionCache.
/// The bar is inserted by its symbol and minute index.
/// No calculation is triggered — call `calculate_minute` separately.
pub fn ingest_completed_bar(
    cache: &mut SessionCache,
    bar: OneMinuteBar,
) -> Result<IngestionOutcome, DomainError> {
    let outcome = cache.insert_bar(bar)?;
    Ok(IngestionOutcome {
        bar_insert: outcome,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use moo_domain::{MarketDate, MinuteIndex, SessionId, Symbol};

    fn session() -> (SessionCache, SessionId) {
        let sid = SessionId::new(MarketDate::new(2024, 1, 2));
        (SessionCache::new(sid), sid)
    }

    fn bar(sid: SessionId, symbol: &str, index: u16) -> OneMinuteBar {
        let minute = MinuteIndex::try_new(index).unwrap();
        let ts = sid.timestamp_for_index(minute);
        OneMinuteBar::try_new(
            Symbol::parse(symbol).unwrap(),
            ts,
            "2024-01-02",
            100.0,
            101.0,
            99.0,
            100.5,
            1,
        )
        .unwrap()
    }

    #[test]
    fn first_bar_insert() {
        let (mut cache, sid) = session();
        let b = bar(sid, "AAPL", 0);
        let result = ingest_completed_bar(&mut cache, b);
        assert!(result.is_ok());
        assert_eq!(result.unwrap().bar_insert, InsertOutcome::Inserted);
    }

    #[test]
    fn same_minute_replacement() {
        let (mut cache, sid) = session();
        let b1 = bar(sid, "AAPL", 0);
        let mut b2 = bar(sid, "AAPL", 0);
        b2.close = 101.0;
        assert_eq!(
            ingest_completed_bar(&mut cache, b1).unwrap().bar_insert,
            InsertOutcome::Inserted
        );
        assert_eq!(
            ingest_completed_bar(&mut cache, b2).unwrap().bar_insert,
            InsertOutcome::Replaced
        );
        let stored = cache
            .bar(
                &Symbol::parse("AAPL").unwrap(),
                MinuteIndex::try_new(0).unwrap(),
            )
            .unwrap();
        assert_eq!(stored.close, 101.0);
    }

    #[test]
    fn sequential_minute_insert() {
        let (mut cache, sid) = session();
        assert_eq!(
            ingest_completed_bar(&mut cache, bar(sid, "AAPL", 0))
                .unwrap()
                .bar_insert,
            InsertOutcome::Inserted
        );
        assert_eq!(
            ingest_completed_bar(&mut cache, bar(sid, "AAPL", 1))
                .unwrap()
                .bar_insert,
            InsertOutcome::Inserted
        );
        assert_eq!(
            ingest_completed_bar(&mut cache, bar(sid, "AAPL", 2))
                .unwrap()
                .bar_insert,
            InsertOutcome::Inserted
        );
        assert_eq!(
            cache
                .bar(
                    &Symbol::parse("AAPL").unwrap(),
                    MinuteIndex::try_new(0).unwrap()
                )
                .unwrap()
                .open,
            100.0
        );
        assert_eq!(
            cache
                .bar(
                    &Symbol::parse("AAPL").unwrap(),
                    MinuteIndex::try_new(1).unwrap()
                )
                .unwrap()
                .open,
            100.0
        );
    }

    #[test]
    fn multi_symbol_isolation() {
        let (mut cache, sid) = session();
        ingest_completed_bar(&mut cache, bar(sid, "AAPL", 0)).unwrap();
        ingest_completed_bar(&mut cache, bar(sid, "QQQ", 0)).unwrap();
        assert!(cache
            .bar(
                &Symbol::parse("AAPL").unwrap(),
                MinuteIndex::try_new(0).unwrap()
            )
            .is_some());
        assert!(cache
            .bar(
                &Symbol::parse("QQQ").unwrap(),
                MinuteIndex::try_new(0).unwrap()
            )
            .is_some());
    }

    #[test]
    fn wrong_session_rejected() {
        let (mut cache, sid) = session();
        let mut b = bar(sid, "AAPL", 0);
        b.session_id = "2024-01-03".into();
        assert!(ingest_completed_bar(&mut cache, b).is_err());
    }

    #[test]
    fn completed_bars_only_allows_priced_bars() {
        let (mut cache, sid) = session();
        let b = bar(sid, "AAPL", 0);
        assert!(ingest_completed_bar(&mut cache, b).is_ok());
    }
}
