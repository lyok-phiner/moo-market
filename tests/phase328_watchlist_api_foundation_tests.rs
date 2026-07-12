use moo::{
    opend::watchlist::{group_filter_to_i32, strict_group_type_from_i32, validate_modify_request},
    Market, ModifyWatchlistRequest, Security, WatchlistGroupFilter, WatchlistGroupName,
    WatchlistModifyOperation,
};

#[test]
fn watchlist_group_name_rejects_blank_and_preserves_unicode() {
    assert!(WatchlistGroupName::new("   ").is_err());
    assert_eq!(
        WatchlistGroupName::new("測試組").unwrap().as_str(),
        "測試組"
    );
}

#[test]
fn group_filter_maps_to_official_proto_values() {
    use moo::proto::qot_get_user_security_group::GroupType;
    assert_eq!(
        group_filter_to_i32(WatchlistGroupFilter::Custom),
        GroupType::Custom as i32
    );
    assert_eq!(
        group_filter_to_i32(WatchlistGroupFilter::System),
        GroupType::System as i32
    );
    assert_eq!(
        group_filter_to_i32(WatchlistGroupFilter::All),
        GroupType::All as i32
    );
}

#[test]
fn unknown_group_type_is_rejected() {
    assert!(strict_group_type_from_i32(999).is_err());
}

#[test]
fn modify_request_rejects_empty_and_duplicate_symbols() {
    let group_name = WatchlistGroupName::new("Test").unwrap();
    assert!(validate_modify_request(&ModifyWatchlistRequest {
        group_name: group_name.clone(),
        operation: WatchlistModifyOperation::Add,
        symbols: vec![],
    })
    .is_err());
    let symbol = Security::new(Market::Us, "AAPL");
    assert!(validate_modify_request(&ModifyWatchlistRequest {
        group_name,
        operation: WatchlistModifyOperation::MoveOut,
        symbols: vec![symbol.clone(), symbol],
    })
    .is_err());
}

#[test]
fn new_ipc_variants_round_trip_unicode_and_multi_market() {
    let request = moo::IpcMessage::Request(moo::IpcRequest::ModifyWatchlist {
        request_id: Some(1),
        group_name: WatchlistGroupName::new("測試組").unwrap(),
        operation: WatchlistModifyOperation::Delete,
        symbols: vec![
            Security::new(Market::Us, "AAPL"),
            Security::new(Market::Hk, "00700"),
        ],
    });
    let encoded = serde_json::to_string(&request).unwrap();
    let decoded: moo::IpcMessage = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, request);
}
