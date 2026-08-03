use super::*;
use moo_domain::KlinePeriod;
use moo_domain::Market;

fn owner(id: u64) -> FeedLeaseOwner {
    FeedLeaseOwner::session(SubscriberId(id))
}

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn us_nvda() -> Security {
    Security::new(Market::Us, "NVDA")
}

fn us_msft() -> Security {
    Security::new(Market::Us, "MSFT")
}

// ------------------------------------------------------------------
// 1. Same owner duplicate ensure is idempotent
// ------------------------------------------------------------------

#[test]
fn same_owner_duplicate_ensure_is_idempotent() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let sym = us_aapl();
    let feed = MarketDataFeed::BasicQuote;

    let first = table.ensure(a, sym.clone(), feed.clone());
    assert!(first, "first ensure should create lease");

    let second = table.ensure(a, sym.clone(), feed.clone());
    assert!(!second, "duplicate ensure should be no-op (idempotent)");

    assert_eq!(table.total_leases(), 1, "only one lease should exist");
    assert_eq!(
        table.owner_count(&sym, &feed),
        1,
        "one owner should be counted"
    );
    assert!(table.has_active_lease(&sym, &feed));
}

// ------------------------------------------------------------------
// 2. Two owners can share the same (symbol, feed)
// ------------------------------------------------------------------

#[test]
fn two_owners_can_share_same_symbol_feed() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let b = owner(2);
    let sym = us_aapl();
    let feed = MarketDataFeed::BasicQuote;

    assert!(table.ensure(a, sym.clone(), feed.clone()));
    assert!(table.ensure(b, sym.clone(), feed.clone()));

    assert_eq!(table.total_leases(), 2);
    assert_eq!(table.owner_count(&sym, &feed), 2);
    assert!(table.has_active_lease(&sym, &feed));
}

// ------------------------------------------------------------------
// 3. One owner release does not deactivate another owner's feed
// ------------------------------------------------------------------

#[test]
fn one_owner_release_does_not_deactivate_other() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let b = owner(2);
    let sym = us_aapl();
    let feed = MarketDataFeed::BasicQuote;

    table.ensure(a, sym.clone(), feed.clone());
    table.ensure(b, sym.clone(), feed.clone());

    // A releases
    let released_a = table.release(a, &sym, &feed);
    assert!(released_a, "A's lease should be released");

    // B's lease should still be active
    assert_eq!(table.total_leases(), 1);
    assert_eq!(table.owner_count(&sym, &feed), 1);
    assert!(table.has_active_lease(&sym, &feed));

    // B releases
    let released_b = table.release(b, &sym, &feed);
    assert!(released_b, "B's lease should be released");

    assert_eq!(table.total_leases(), 0);
    assert_eq!(table.owner_count(&sym, &feed), 0);
    assert!(!table.has_active_lease(&sym, &feed));
}

// ------------------------------------------------------------------
// 4. Release without matching ensure is safe
// ------------------------------------------------------------------

#[test]
fn release_without_matching_ensure_is_safe() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let sym = us_aapl();
    let feed = MarketDataFeed::BasicQuote;

    // Release a feed that was never ensured
    let result = table.release(a, &sym, &feed);
    assert!(!result, "release of non-existent lease should return false");

    // Table state should be unchanged
    assert_eq!(table.total_leases(), 0);
    assert!(!table.has_active_lease(&sym, &feed));
}

#[test]
fn release_with_mismatched_owner_is_safe() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let b = owner(2);
    let sym = us_aapl();
    let feed = MarketDataFeed::BasicQuote;

    table.ensure(a, sym.clone(), feed.clone());

    // B tries to release A's lease
    let result = table.release(b, &sym, &feed);
    assert!(!result, "B cannot release A's lease");

    // A's lease should still exist
    assert_eq!(table.total_leases(), 1);
    assert!(table.has_active_lease(&sym, &feed));
}

// ------------------------------------------------------------------
// 5. Disconnect cleanup releases only that owner's feed leases
// ------------------------------------------------------------------

#[test]
fn disconnect_cleanup_releases_only_that_owner() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let b = owner(2);
    let sym_aapl = us_aapl();
    let sym_nvda = us_nvda();
    let feed_bq = MarketDataFeed::BasicQuote;
    let feed_ob = MarketDataFeed::OrderBook;

    // A ensures AAPL BasicQuote
    table.ensure(a, sym_aapl.clone(), feed_bq.clone());
    // A ensures AAPL OrderBook
    table.ensure(a, sym_aapl.clone(), feed_ob.clone());
    // B ensures NVDA BasicQuote
    table.ensure(b, sym_nvda.clone(), feed_bq.clone());

    assert_eq!(table.total_leases(), 3);

    // A disconnects
    let released = table.release_all_for_owner(a);
    assert_eq!(released.len(), 2, "A had 2 leases");
    assert!(released.contains(&(sym_aapl.clone(), feed_bq.clone())));
    assert!(released.contains(&(sym_aapl.clone(), feed_ob.clone())));

    // B's lease should remain
    assert_eq!(table.total_leases(), 1);
    assert!(table.has_active_lease(&sym_nvda, &feed_bq));
    assert!(!table.has_active_lease(&sym_aapl, &feed_bq));
    assert!(!table.has_active_lease(&sym_aapl, &feed_ob));
}

#[test]
fn disconnect_cleanup_of_owner_with_no_leases_is_safe() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let b = owner(2);
    let sym = us_aapl();
    let feed = MarketDataFeed::BasicQuote;

    table.ensure(b, sym.clone(), feed.clone());

    // A has no leases; cleanup should be a no-op
    let released = table.release_all_for_owner(a);
    assert!(released.is_empty());
    assert_eq!(table.total_leases(), 1);
}

// ------------------------------------------------------------------
// 6. Kline period-specific leases are independent
// ------------------------------------------------------------------

#[test]
fn kline_period_specific_leases_are_independent() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let sym = us_aapl();
    let feed_min1 = MarketDataFeed::Kline {
        period: KlinePeriod::Min1,
    };
    let feed_day = MarketDataFeed::Kline {
        period: KlinePeriod::Day,
    };

    // Ensure Min1
    assert!(table.ensure(a, sym.clone(), feed_min1.clone()));
    assert!(table.has_active_lease(&sym, &feed_min1));
    assert!(!table.has_active_lease(&sym, &feed_day));

    // Ensure Day
    assert!(table.ensure(a, sym.clone(), feed_day.clone()));
    assert!(table.has_active_lease(&sym, &feed_day));

    // Release Min1
    assert!(table.release(a, &sym, &feed_min1));
    assert!(!table.has_active_lease(&sym, &feed_min1));
    assert!(table.has_active_lease(&sym, &feed_day));

    assert_eq!(table.total_leases(), 1);
}

// ------------------------------------------------------------------
// 7. Multiple feeds for same symbol work independently
// ------------------------------------------------------------------

#[test]
fn multiple_feeds_for_same_symbol_are_independent() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let sym = us_aapl();

    let feeds = vec![
        MarketDataFeed::BasicQuote,
        MarketDataFeed::OrderBook,
        MarketDataFeed::Ticker,
        MarketDataFeed::Kline {
            period: KlinePeriod::Min1,
        },
        MarketDataFeed::Timeline,
    ];

    // Ensure all five
    for feed in &feeds {
        assert!(table.ensure(a, sym.clone(), feed.clone()));
    }
    assert_eq!(table.total_leases(), 5);
    assert_eq!(table.owner_count(&sym, &feeds[0]), 1);

    // Release one
    assert!(table.release(a, &sym, &feeds[2])); // Ticker
    assert!(!table.has_active_lease(&sym, &feeds[2]));
    assert!(table.has_active_lease(&sym, &feeds[0]));
    assert_eq!(table.total_leases(), 4);
}

// ------------------------------------------------------------------
// 8. Large-scale multi-client scenario
// ------------------------------------------------------------------

#[test]
fn multi_client_scenario() {
    let mut table = FeedLeaseTable::new();
    let a = owner(1);
    let b = owner(2);
    let c = owner(3);
    let sym_aapl = us_aapl();
    let sym_nvda = us_nvda();
    let sym_msft = us_msft();
    let bq = MarketDataFeed::BasicQuote;
    let ob = MarketDataFeed::OrderBook;

    // A ensures AAPL BasicQuote, AAPL OrderBook, MSFT BasicQuote
    assert!(table.ensure(a, sym_aapl.clone(), bq.clone()));
    assert!(table.ensure(a, sym_aapl.clone(), ob.clone()));
    assert!(table.ensure(a, sym_msft.clone(), bq.clone()));

    // B ensures AAPL BasicQuote, NVDA BasicQuote
    assert!(table.ensure(b, sym_aapl.clone(), bq.clone()));
    assert!(table.ensure(b, sym_nvda.clone(), bq.clone()));

    // C ensures NVDA BasicQuote
    assert!(table.ensure(c, sym_nvda.clone(), bq.clone()));

    // Total leases: 3 (A) + 2 (B) + 1 (C) = 6
    assert_eq!(table.total_leases(), 6);

    // AAPL BasicQuote has 2 owners (A, B)
    assert_eq!(table.owner_count(&sym_aapl, &bq), 2);
    assert!(table.has_active_lease(&sym_aapl, &bq));

    // AAPL OrderBook has 1 owner (A)
    assert_eq!(table.owner_count(&sym_aapl, &ob), 1);

    // NVDA BasicQuote has 2 owners (B, C)
    assert_eq!(table.owner_count(&sym_nvda, &bq), 2);

    // MSFT BasicQuote has 1 owner (A)
    assert_eq!(table.owner_count(&sym_msft, &bq), 1);

    // A releases AAPL BasicQuote
    assert!(table.release(a, &sym_aapl, &bq));
    assert_eq!(table.owner_count(&sym_aapl, &bq), 1); // only B remains
    assert!(table.has_active_lease(&sym_aapl, &bq)); // B still has it

    // B disconnects
    let b_released = table.release_all_for_owner(b);
    assert_eq!(b_released.len(), 2);
    // AAPL BasicQuote should now be 0 owners (only B had it after A released)
    assert_eq!(table.owner_count(&sym_aapl, &bq), 0);
    assert!(!table.has_active_lease(&sym_aapl, &bq));

    // NVDA BasicQuote should now only have C
    assert_eq!(table.owner_count(&sym_nvda, &bq), 1);
    assert!(table.has_active_lease(&sym_nvda, &bq));

    // C disconnects
    table.release_all_for_owner(c);
    assert!(!table.has_active_lease(&sym_nvda, &bq));

    // Only A's leases remain (AAPL OrderBook, MSFT BasicQuote)
    assert_eq!(table.total_leases(), 2);
}
