use moo::{Market, MarketStateKind, Security};

#[test]
fn domain_types_do_not_require_generated_proto() {
    let security = Security {
        market: Market::Us,
        code: "AAPL".to_string(),
    };
    assert_eq!(security.code, "AAPL");
}

#[test]
fn unknown_market_state_is_preserved() {
    let state = moo::opend::market_state::map_market_state(123456);
    assert_eq!(state, MarketStateKind::Unknown(123456));
}
