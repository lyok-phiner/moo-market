//! Governance tests for OpenD protocol ID mapping.
//!
//! This file validates:
//! - All production protocol ID constants match official MooMoo/OpenD values.
//! - Get (request) IDs and Update (callback) IDs are numerically separate.
//! - Rate-limit policy references match the canonical constants.
//! - Phase 264 fix values (3010, 3008, 3011, 3009) are permanent.
//! - No retired wrong values remain for Ticker/RT surfaces.

use moo::opend::protocol_ids as canonical;

/// Every canonical get-ID + update-ID pair must never collide.
#[test]
fn get_and_update_protocol_ids_do_not_collide() {
    let pairs: &[(&str, u32, u32)] = &[
        (
            "BasicQot",
            canonical::QOT_GET_BASIC_QOT,
            canonical::QOT_UPDATE_BASIC_QOT,
        ),
        ("RT", canonical::QOT_GET_RT, canonical::QOT_UPDATE_RT),
        (
            "Ticker",
            canonical::QOT_GET_TICKER,
            canonical::QOT_UPDATE_TICKER,
        ),
        (
            "OrderBook",
            canonical::QOT_GET_ORDER_BOOK,
            canonical::QOT_UPDATE_ORDER_BOOK,
        ),
        ("KL", canonical::QOT_GET_KL, canonical::QOT_UPDATE_KL),
    ];
    for (name, get_id, update_id) in pairs {
        assert_ne!(
            get_id, update_id,
            "Get/Update protocol IDs must not collide for {name}: get={get_id} update={update_id}"
        );
    }
}

/// Official MooMoo/OpenD protocol ID mapping verification.
#[test]
fn canonical_protocol_ids_match_official_mapping() {
    // --- Get / request-response IDs ---
    assert_eq!(canonical::INIT_CONNECT, 1001);
    assert_eq!(canonical::QOT_SUB, 3001);
    assert_eq!(canonical::QOT_GET_BASIC_QOT, 3004);
    assert_eq!(canonical::QOT_GET_RT, 3008);
    assert_eq!(canonical::QOT_GET_TICKER, 3010);
    assert_eq!(canonical::QOT_GET_ORDER_BOOK, 3012);
    assert_eq!(canonical::QOT_GET_KL, 3006);
    assert_eq!(canonical::QOT_GET_SUB_INFO, 3003);
    assert_eq!(canonical::QOT_REQUEST_HISTORY_KL, 3103);
    assert_eq!(canonical::QOT_GET_SECURITY_SNAPSHOT, 3203);
    assert_eq!(canonical::QOT_GET_USER_SECURITY, 3213);
    assert_eq!(canonical::QOT_MODIFY_USER_SECURITY, 3214);
    assert_eq!(canonical::QOT_GET_USER_SECURITY_GROUP, 3222);
    assert_eq!(canonical::GET_MARKET_STATE, 3223);
    assert_eq!(canonical::QOT_GET_PERIOD_CHANGE_RANK, 3416);

    // --- Update / callback IDs ---
    assert_eq!(canonical::QOT_UPDATE_BASIC_QOT, 3005);
    assert_eq!(canonical::QOT_UPDATE_RT, 3009);
    assert_eq!(canonical::QOT_UPDATE_TICKER, 3011);
    assert_eq!(canonical::QOT_UPDATE_ORDER_BOOK, 3013);
    assert_eq!(canonical::QOT_UPDATE_KL, 3007);
}

/// Site-local constants still match canonical mapping.
/// This prevents duplication drift between the canonical module and
/// the individual opend sub-modules.
#[test]
fn site_local_constants_match_canonical() {
    use moo::opend::{
        GET_MARKET_STATE_PROTO_ID, INIT_CONNECT_PROTO_ID, QOT_GET_BASIC_QOT_PROTO_ID,
        QOT_GET_KL_PROTO_ID, QOT_GET_ORDER_BOOK_PROTO_ID, QOT_GET_PERIOD_CHANGE_RANK_PROTO_ID,
        QOT_GET_RT_PROTO_ID, QOT_GET_SECURITY_SNAPSHOT_PROTO_ID, QOT_GET_TICKER_PROTO_ID,
        QOT_GET_USER_SECURITY_GROUP_PROTO_ID, QOT_GET_USER_SECURITY_PROTO_ID,
        QOT_MODIFY_USER_SECURITY_PROTO_ID, QOT_SUB_PROTO_ID, QOT_UPDATE_BASIC_QOT_PROTO_ID,
        QOT_UPDATE_KL_PROTO_ID, QOT_UPDATE_ORDER_BOOK_PROTO_ID, QOT_UPDATE_RT_PROTO_ID,
        QOT_UPDATE_TICKER_PROTO_ID,
    };

    assert_eq!(QOT_GET_BASIC_QOT_PROTO_ID, canonical::QOT_GET_BASIC_QOT);
    assert_eq!(QOT_GET_RT_PROTO_ID, canonical::QOT_GET_RT);
    assert_eq!(QOT_GET_TICKER_PROTO_ID, canonical::QOT_GET_TICKER);
    assert_eq!(QOT_GET_ORDER_BOOK_PROTO_ID, canonical::QOT_GET_ORDER_BOOK);
    assert_eq!(
        QOT_GET_SECURITY_SNAPSHOT_PROTO_ID,
        canonical::QOT_GET_SECURITY_SNAPSHOT
    );
    assert_eq!(
        QOT_GET_USER_SECURITY_GROUP_PROTO_ID,
        canonical::QOT_GET_USER_SECURITY_GROUP
    );
    assert_eq!(
        QOT_GET_USER_SECURITY_PROTO_ID,
        canonical::QOT_GET_USER_SECURITY
    );
    assert_eq!(
        QOT_MODIFY_USER_SECURITY_PROTO_ID,
        canonical::QOT_MODIFY_USER_SECURITY
    );
    assert_eq!(QOT_GET_KL_PROTO_ID, canonical::QOT_GET_KL);
    assert_eq!(QOT_SUB_PROTO_ID, canonical::QOT_SUB);
    assert_eq!(GET_MARKET_STATE_PROTO_ID, canonical::GET_MARKET_STATE);
    assert_eq!(
        QOT_GET_PERIOD_CHANGE_RANK_PROTO_ID,
        canonical::QOT_GET_PERIOD_CHANGE_RANK
    );
    assert_eq!(INIT_CONNECT_PROTO_ID, canonical::INIT_CONNECT);
    assert_eq!(
        QOT_UPDATE_BASIC_QOT_PROTO_ID,
        canonical::QOT_UPDATE_BASIC_QOT
    );
    assert_eq!(
        QOT_UPDATE_ORDER_BOOK_PROTO_ID,
        canonical::QOT_UPDATE_ORDER_BOOK
    );
    assert_eq!(QOT_UPDATE_TICKER_PROTO_ID, canonical::QOT_UPDATE_TICKER);
    assert_eq!(QOT_UPDATE_KL_PROTO_ID, canonical::QOT_UPDATE_KL);
    assert_eq!(QOT_UPDATE_RT_PROTO_ID, canonical::QOT_UPDATE_RT);
}

/// Phase 264 regression guard: Ticker/RT surfaces must never revert to
/// the retired wrong values (3007, 3101, 3006, 3008 for update ticker).
#[test]
fn official_kline_protocol_ids_are_permanent() {
    assert_eq!(canonical::QOT_GET_KL, 3006);
    assert_eq!(canonical::QOT_UPDATE_KL, 3007);
    assert_eq!(canonical::QOT_REQUEST_HISTORY_KL, 3103);
    assert_eq!(canonical::QOT_GET_SUB_INFO, 3003);
    assert_ne!(canonical::QOT_GET_KL, 3110);
    assert_ne!(canonical::QOT_UPDATE_KL, 3111);
}

#[test]
fn ticker_rt_mapping_regression_guard() {
    use moo::opend::{
        QOT_GET_RT_PROTO_ID, QOT_GET_TICKER_PROTO_ID, QOT_UPDATE_RT_PROTO_ID,
        QOT_UPDATE_TICKER_PROTO_ID,
    };

    // These were the wrong values before Phase 264.
    assert_ne!(
        QOT_GET_TICKER_PROTO_ID, 3007,
        "GetTicker was 3007 before Phase 264 fix"
    );
    assert_ne!(
        QOT_GET_RT_PROTO_ID, 3101,
        "GetRT was 3101 before Phase 264 fix"
    );
    assert_ne!(
        QOT_UPDATE_TICKER_PROTO_ID, 3008,
        "UpdateTicker was 3008 (collided with GetRT) before Phase 264 fix"
    );
    assert_ne!(
        QOT_UPDATE_RT_PROTO_ID, 3006,
        "UpdateRT was 3006 before Phase 264 fix"
    );

    // These are the correct official values after Phase 264.
    assert_eq!(QOT_GET_TICKER_PROTO_ID, 3010);
    assert_eq!(QOT_GET_RT_PROTO_ID, 3008);
    assert_eq!(QOT_UPDATE_TICKER_PROTO_ID, 3011);
    assert_eq!(QOT_UPDATE_RT_PROTO_ID, 3009);
}

/// Rate-limit policy must not silently drift from canonical protocol IDs.
/// This test reads the rate-limit policy source and validates that the
/// numeric IDs used in the default registry match the canonical mapping.
/// It does NOT require the rate-limit code to import canonical; it only
/// validates numeric values.
#[test]
fn rate_limit_policy_protocol_ids_match_canonical() {
    // InitConnect uses a plain Self::InitConnect key without Quote prefix.
    // MarketState uses Self::QuoteGetMarketState. All others use Self::Quote prefix.
    let expected: &[(u32, &str)] = &[
        (canonical::INIT_CONNECT, "InitConnect"),
        (canonical::GET_MARKET_STATE, "QuoteGetMarketState"),
        (canonical::QOT_SUB, "QuoteSub"),
        (canonical::QOT_GET_BASIC_QOT, "QuoteGetBasicQot"),
        (canonical::QOT_GET_KL, "QuoteGetCandles"),
        (canonical::QOT_GET_RT, "QuoteGetTimeline"),
        (canonical::QOT_GET_ORDER_BOOK, "QuoteGetOrderBook"),
        (canonical::QOT_GET_TICKER, "QuoteGetTicker"),
        (
            canonical::QOT_GET_USER_SECURITY_GROUP,
            "QuoteGetUserSecurityGroup",
        ),
        (canonical::QOT_GET_USER_SECURITY, "QuoteGetUserSecurity"),
        (
            canonical::QOT_MODIFY_USER_SECURITY,
            "QuoteModifyUserSecurity",
        ),
        (
            canonical::QOT_GET_SECURITY_SNAPSHOT,
            "QuoteGetSecuritySnapshot",
        ),
        (
            canonical::QOT_GET_PERIOD_CHANGE_RANK,
            "QuoteGetPeriodChangeRank",
        ),
    ];

    let source = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/opend/rate_limit_policy.rs"),
    )
    .expect("rate_limit_policy source");

    for (canonical_id, label) in expected {
        // The rate-limit key uses "Self::<label> => Some(<id>)"
        let key_fragment = format!("Self::{label}");
        assert!(
            source.contains(&key_fragment),
            "rate_limit_policy must contain key {key_fragment}"
        );
        assert!(
            source.contains(&canonical_id.to_string()),
            "rate_limit_policy must reference canonical ID {canonical_id} near key {label}"
        );
    }
}
