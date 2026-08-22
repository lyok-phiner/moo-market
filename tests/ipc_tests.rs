use moo::{
    ipc::{
        read_framed_message, read_framed_message_checked, write_framed_message, IpcCodec,
        IpcFrameReadError,
    },
    BasicQuote, BasicQuotePolicyStats, CandleView, CandlesView, CustomGroupMutationResult,
    CustomGroupMutationStatus, CustomGroupSetResult, CustomGroupSymbolOp, DaemonStatus,
    FeedDataStatus, GetSnapshotResult, GetSnapshotSource, IpcEvent, IpcEventCapability, IpcMessage,
    IpcRequest, IpcResponse, JsonIpcCodec, KlinePeriod, Market, MarketDataFeed, MarketDataView,
    OrderBookLevelView, OrderBookView, Security, SubType, SymbolDisplay, SymbolFeedStatus,
    SymbolView, TickerItemView, TickerView, TimelinePointView, TimelineView, WatchlistGroup,
    WatchlistGroupSummary, WatchlistGroupType, WatchlistGroupView, WatchlistGroupsDiagnostics,
    WatchlistGroupsSource, WatchlistGroupsView, WatchlistLoadStatus, WatchlistMarketDataView,
    WatchlistMarketDataViewDiagnostics, WatchlistMarketDataViewSource, WatchlistModifyOp,
    WatchlistSnapshot, WatchlistSource, WatchlistView,
};
use tokio::io::duplex;

fn us_aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}

fn sample_watchlist_snapshot() -> WatchlistSnapshot {
    WatchlistSnapshot {
        source: WatchlistSource::Empty,
        load_status: WatchlistLoadStatus::Empty,
        groups: vec![WatchlistGroup {
            name: "Tech".to_string(),
            group_type: WatchlistGroupType::Custom,
            raw_name_hex: None,
        }],
        items: Vec::new(),
        ignored_for_subscription: Vec::new(),
        subscribed_from_watchlist: Vec::new(),
        warnings: Vec::new(),
    }
}

fn sample_watchlist_view() -> WatchlistView {
    WatchlistView {
        source: WatchlistSource::CustomGroupsOnly,
        load_status: WatchlistLoadStatus::Complete,
        groups: vec![WatchlistGroupView {
            name: "RustTest".to_string(),
            group_type: WatchlistGroupType::Custom,
            symbols: Vec::new(),
            symbol_count: 0,
        }],
        total_symbols: 0,
        subscribed_count: 0,
        warnings: Vec::new(),
    }
}

fn sample_watchlist_groups_view() -> WatchlistGroupsView {
    WatchlistGroupsView {
        groups: vec![WatchlistGroupSummary {
            name: "Tech".to_string(),
            symbol_count: 2,
        }],
        diagnostics: WatchlistGroupsDiagnostics {
            source: WatchlistGroupsSource::CurrentDaemonWatchlistSnapshot,
            total_groups: 1,
            total_symbols: 2,
            deduped_symbols: 2,
            group_metadata_available: true,
        },
    }
}

fn sample_symbol_view() -> SymbolView {
    SymbolView {
        symbol: us_aapl(),
        display: SymbolDisplay {
            market: "US".to_string(),
            code: "AAPL".to_string(),
            name: Some("Apple".to_string()),
            label: "US.AAPL".to_string(),
        },
        quote: None,
        feed_status: SymbolFeedStatus {
            basic_quote: FeedDataStatus::NotRequested,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: vec![moo::KlineFeedStatus {
                period: KlinePeriod::Min1,
                status: FeedDataStatus::NotRequested,
            }],
        },
        freshness: None,
        warnings: Vec::new(),
        rolling_3m_pct: None,
    }
}

fn sample_order_book_view() -> OrderBookView {
    OrderBookView {
        symbol: us_aapl(),
        bids: Vec::<OrderBookLevelView>::new(),
        asks: Vec::<OrderBookLevelView>::new(),
        update_time: None,
        freshness: None,
        status: FeedDataStatus::NotRequested,
    }
}

fn sample_ticker_view() -> TickerView {
    TickerView {
        symbol: us_aapl(),
        items: Vec::<TickerItemView>::new(),
        freshness: None,
        status: FeedDataStatus::NotRequested,
    }
}

fn sample_candles_view() -> CandlesView {
    CandlesView {
        symbol: us_aapl(),
        period: KlinePeriod::Min1,
        items: Vec::<CandleView>::new(),
        freshness: None,
        status: FeedDataStatus::NotRequested,
    }
}

fn sample_timeline_view() -> TimelineView {
    TimelineView {
        symbol: us_aapl(),
        items: Vec::<TimelinePointView>::new(),
        freshness: None,
        status: FeedDataStatus::NotRequested,
        session: None,
    }
}

fn quote() -> BasicQuote {
    BasicQuote {
        security: us_aapl(),
        name: Some("Apple".to_string()),
        is_suspended: false,
        cur_price: 123.45,
        last_close_price: 122.0,
        open_price: 123.0,
        high_price: 124.0,
        low_price: 121.5,
        volume: 1000,
        turnover: 123450.0,
        turnover_rate: 0.1,
        amplitude: 1.2,
        update_time: Some("2026-06-22 09:30:00".to_string()),
        update_timestamp: Some(1782130200.0),
    }
}

#[tokio::test]
async fn ipc_frame_round_trip_bytes() {
    let (mut client, mut server) = duplex(128);
    let body = b"hello ipc frame".to_vec();
    let expected = body.clone();

    let writer = tokio::spawn(async move { write_framed_message(&mut client, &body).await });
    let read = read_framed_message(&mut server, 1024).await.unwrap();
    writer.await.unwrap().unwrap();

    assert_eq!(read, expected);
}

#[tokio::test]
async fn ipc_frame_clean_disconnect_is_classified() {
    let (client, mut server) = duplex(128);
    drop(client);

    let err = read_framed_message_checked(&mut server, 1024)
        .await
        .unwrap_err();

    assert!(matches!(err, IpcFrameReadError::Disconnected(_)));
}

#[tokio::test]
async fn ipc_frame_oversize_is_malformed() {
    let (mut client, mut server) = duplex(128);
    let writer =
        tokio::spawn(async move { tokio::io::AsyncWriteExt::write_u32(&mut client, 2048).await });

    let err = read_framed_message_checked(&mut server, 1024)
        .await
        .unwrap_err();
    writer.await.unwrap().unwrap();

    assert!(matches!(err, IpcFrameReadError::Malformed(_)));
}

#[test]
fn json_ipc_codec_round_trip() {
    let codec = JsonIpcCodec;
    let message = IpcMessage::Request(IpcRequest::Subscribe {
        request_id: Some(42),
        securities: vec![us_aapl()],
        sub_types: vec![SubType::Basic],
    });

    let encoded = codec.encode(&message).unwrap();
    let decoded = codec.decode(&encoded).unwrap();

    assert_eq!(decoded, message);
}

#[test]
fn ipc_message_variants_serialize() {
    let messages = vec![
        IpcMessage::Request(IpcRequest::Subscribe {
            request_id: Some(1),
            securities: vec![us_aapl()],
            sub_types: vec![SubType::Basic],
        }),
        IpcMessage::Request(IpcRequest::Unsubscribe {
            request_id: Some(2),
            securities: vec![us_aapl()],
            sub_types: vec![SubType::Basic],
        }),
        IpcMessage::Request(IpcRequest::GetSnapshot {
            request_id: Some(3),
            securities: vec![us_aapl()],
            sub_types: vec![SubType::Basic],
        }),
        IpcMessage::Request(IpcRequest::GetStatus {
            request_id: Some(4),
        }),
        IpcMessage::Request(IpcRequest::GetWatchlist {
            request_id: Some(5),
        }),
        IpcMessage::Request(IpcRequest::GetWatchlistView {
            request_id: Some(51),
        }),
        IpcMessage::Request(IpcRequest::GetWatchlistGroups {
            request_id: Some(511),
        }),
        IpcMessage::Request(IpcRequest::GetSymbolView {
            request_id: Some(52),
            symbol: us_aapl(),
        }),
        IpcMessage::Request(IpcRequest::GetOrderBookView {
            request_id: Some(55),
            symbol: us_aapl(),
        }),
        IpcMessage::Request(IpcRequest::GetTickerView {
            request_id: Some(56),
            symbol: us_aapl(),
            limit: 500,
        }),
        IpcMessage::Request(IpcRequest::GetCandlesView {
            request_id: Some(58),
            symbol: us_aapl(),
            period: KlinePeriod::Min1,
            limit: 1000,
        }),
        IpcMessage::Request(IpcRequest::GetTimelineView {
            request_id: Some(59),
            symbol: us_aapl(),
        }),
        IpcMessage::Request(IpcRequest::EnsureSymbolFeeds {
            request_id: Some(53),
            symbol: us_aapl(),
            feeds: vec![
                MarketDataFeed::BasicQuote,
                MarketDataFeed::Kline {
                    period: KlinePeriod::Min1,
                },
            ],
        }),
        IpcMessage::Request(IpcRequest::ReleaseSymbolFeeds {
            request_id: Some(54),
            symbol: us_aapl(),
            feeds: vec![MarketDataFeed::OrderBook],
        }),
        IpcMessage::Request(IpcRequest::RefreshWatchlist {
            request_id: Some(6),
        }),
        IpcMessage::Request(IpcRequest::AddToWatchlist {
            request_id: Some(7),
            group_name: "Tech".to_string(),
            securities: vec![us_aapl()],
        }),
        IpcMessage::Request(IpcRequest::RemoveFromWatchlist {
            request_id: Some(8),
            group_name: "Tech".to_string(),
            securities: vec![us_aapl()],
        }),
        IpcMessage::Response(IpcResponse::SubscribeAck {
            request_id: Some(1),
            securities: vec![us_aapl()],
            sub_types: vec![SubType::Basic],
        }),
        IpcMessage::Response(IpcResponse::SubscribeError {
            request_id: Some(1),
            message: "bad subscribe".to_string(),
        }),
        IpcMessage::Response(IpcResponse::UnsubscribeAck {
            request_id: Some(2),
            securities: vec![us_aapl()],
            sub_types: vec![SubType::Basic],
        }),
        IpcMessage::Response(IpcResponse::UnsubscribeError {
            request_id: Some(2),
            message: "bad unsubscribe".to_string(),
        }),
        IpcMessage::Response(IpcResponse::GetSnapshotResult {
            request_id: Some(3),
            results: vec![GetSnapshotResult {
                security: us_aapl(),
                quote: Some(quote()),
                source: GetSnapshotSource::Cache,
            }],
        }),
        IpcMessage::Response(IpcResponse::GetSnapshotError {
            request_id: Some(3),
            message: "not implemented".to_string(),
        }),
        IpcMessage::Response(IpcResponse::MarketDataSnapshot {
            security: us_aapl(),
            quote: quote(),
        }),
        IpcMessage::Response(IpcResponse::MarketDataUpdate {
            security: us_aapl(),
            quote: quote(),
        }),
        IpcMessage::Response(IpcResponse::Status {
            request_id: Some(4),
            status: moo::DaemonStatus {
                opend: Default::default(),
                stats: moo_daemon_core::daemon::DaemonStats::default(),
                subscriber_count: 1,
                subscription_count: 1,
                pending_unsubscribe_count: 0,
                basic_quote_policy: BasicQuotePolicyStats {
                    active_lease_count: 2,
                    active_symbol_count: 1,
                    opend_subscribed_count: 1,
                    pending_unsubscribe_count: 0,
                    subscribe_failed_count: 0,
                    unsubscribe_failed_count: 0,
                },
                order_book_policy: moo::OrderBookPolicyStats::default(),
                ticker_policy: moo::TickerPolicyStats::default(),
                kline_policy: moo::KlinePolicyStats::default(),
                timeline_policy: moo::TimelinePolicyStats::default(),
                startup_feed: moo_daemon_core::daemon::service::StartupFeedStatus::NotRun,
                diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus {
                    startup_feed_force_fail: false,
                    core_symbols: Vec::new(),
                    watchlist_group_configured: false,
                    ..Default::default()
                },
                last_refresh: moo_daemon_core::daemon::service::RefreshStatus::NotRun,
                rate_limit_status: vec![],
                static_metadata_stale: false,
                static_metadata_persistence: Default::default(),
            },
        }),
        IpcMessage::Response(IpcResponse::WatchlistSnapshot {
            request_id: Some(5),
            snapshot: sample_watchlist_snapshot(),
        }),
        IpcMessage::Response(IpcResponse::WatchlistView {
            request_id: Some(51),
            view: sample_watchlist_view(),
        }),
        IpcMessage::Response(IpcResponse::WatchlistGroupsResult {
            request_id: Some(511),
            view: sample_watchlist_groups_view(),
        }),
        IpcMessage::Response(IpcResponse::SymbolView {
            request_id: Some(52),
            view: sample_symbol_view(),
        }),
        IpcMessage::Response(IpcResponse::OrderBookView {
            request_id: Some(55),
            view: sample_order_book_view(),
        }),
        IpcMessage::Response(IpcResponse::TickerView {
            request_id: Some(56),
            view: sample_ticker_view(),
        }),
        IpcMessage::Response(IpcResponse::CandlesView {
            request_id: Some(58),
            view: sample_candles_view(),
        }),
        IpcMessage::Response(IpcResponse::TimelineView {
            request_id: Some(59),
            view: sample_timeline_view(),
        }),
        IpcMessage::Response(IpcResponse::MarketDataViewError {
            request_id: Some(57),
            message: "view error".to_string(),
        }),
        IpcMessage::Response(IpcResponse::SymbolFeedsAck {
            request_id: Some(53),
            symbol: us_aapl(),
            feeds: vec![
                MarketDataFeed::BasicQuote,
                MarketDataFeed::Kline {
                    period: KlinePeriod::Min1,
                },
            ],
            view: sample_symbol_view(),
        }),
        IpcMessage::Response(IpcResponse::SymbolViewError {
            request_id: Some(54),
            message: "symbol failed".to_string(),
        }),
        IpcMessage::Response(IpcResponse::RefreshWatchlistAck {
            request_id: Some(6),
            snapshot: sample_watchlist_snapshot(),
            result: moo_daemon_core::daemon::service::RefreshWatchlistResult {
                gating: moo_daemon_core::daemon::service::StartupFeedAcquisitionResult {
                    total_candidates: 2,
                    watchlist_candidates: 2,
                    restored_candidates: 0,
                    open: 0,
                    closed: 2,
                    unknown: 0,
                    fallback: 0,
                    subscribed: 2,
                    skipped: 0,
                    decisions: vec![moo_daemon_core::daemon::service::StartupFeedDecision {
                        security: moo::Security::new(moo::Market::Us, "AAPL"),
                        state: moo_daemon_core::daemon::runtime_policy::MarketSessionState::Closed,
                        source: moo_daemon_core::daemon::runtime_policy::MarketSessionDecisionSource::OpenD,
                        action: moo_daemon_core::daemon::service::StartupFeedAction::SubscribeBasic,
                        reason: "test".into(),
                        raw_state: Some(10),
                    }],
                },
                diff: moo_daemon_core::daemon::service::RefreshWatchlistDiff {
                    added: vec![],
                    removed: vec![],
                    unchanged: vec![],
                    retained_by_manual: vec![],
                    retained_by_persisted: vec![],
                    eligible_for_auto_release: vec![],
                    auto_release_requested: vec![],
                    auto_release_skipped: vec![],
                },
            },
        }),
        IpcMessage::Response(IpcResponse::WatchlistModifyAck {
            request_id: Some(7),
            group_name: "Tech".to_string(),
            securities: vec![us_aapl()],
            op: WatchlistModifyOp::Add,
            snapshot: sample_watchlist_snapshot(),
        }),
        IpcMessage::Response(IpcResponse::WatchlistError {
            request_id: Some(8),
            message: "disabled".to_string(),
        }),
        IpcMessage::Response(IpcResponse::ConnectionError {
            message: "connection error".to_string(),
        }),
        IpcMessage::Request(IpcRequest::ListCustomGroups {
            request_id: Some(9),
            force_refresh: None,
        }),
        IpcMessage::Request(IpcRequest::GetCustomGroupSymbols {
            request_id: Some(10),
            group_name: "RustTest".to_string(),
        }),
        IpcMessage::Request(IpcRequest::AddSymbolsToCustomGroup {
            request_id: Some(11),
            group_name: "RustTest".to_string(),
            securities: vec![us_aapl()],
        }),
        IpcMessage::Request(IpcRequest::RemoveSymbolsFromCustomGroup {
            request_id: Some(12),
            group_name: "RustTest".to_string(),
            securities: vec![us_aapl()],
        }),
        IpcMessage::Request(IpcRequest::SetCustomGroupSymbols {
            request_id: Some(13),
            group_name: "RustTest".to_string(),
            securities: vec![us_aapl()],
        }),
        IpcMessage::Response(IpcResponse::CustomGroups {
            request_id: Some(14),
            groups: vec![WatchlistGroup {
                name: "RustTest".to_string(),
                group_type: WatchlistGroupType::Custom,
                raw_name_hex: None,
            }],
        }),
        IpcMessage::Response(IpcResponse::CustomGroupSymbols {
            request_id: Some(15),
            group_name: "RustTest".to_string(),
            items: Vec::new(),
        }),
        IpcMessage::Response(IpcResponse::CustomGroupMutation {
            request_id: Some(16),
            result: CustomGroupMutationResult {
                group_name: "RustTest".to_string(),
                operation: CustomGroupSymbolOp::Add,
                requested_symbols: vec![us_aapl()],
                before_items: Vec::new(),
                after_items: vec![moo::WatchlistItem {
                    security: us_aapl(),
                    name: Some("Apple".to_string()),
                    groups: vec!["RustTest".to_string()],
                    security_type: moo::WatchlistSecurityType::Equity,
                    is_us_market: true,
                    eligible_for_auto_subscribe: true,
                }],
                changed_symbols: vec![us_aapl()],
                unchanged_symbols: Vec::new(),
                missing_symbols: Vec::new(),
                status: CustomGroupMutationStatus::Complete,
                warnings: Vec::new(),
            },
        }),
        IpcMessage::Response(IpcResponse::CustomGroupSet {
            request_id: Some(17),
            result: CustomGroupSetResult {
                group_name: "RustTest".to_string(),
                desired_symbols: vec![us_aapl()],
                before_items: Vec::new(),
                after_items: vec![moo::WatchlistItem {
                    security: us_aapl(),
                    name: Some("Apple".to_string()),
                    groups: vec!["RustTest".to_string()],
                    security_type: moo::WatchlistSecurityType::Equity,
                    is_us_market: true,
                    eligible_for_auto_subscribe: true,
                }],
                to_add: vec![us_aapl()],
                to_remove: Vec::new(),
                added: vec![us_aapl()],
                removed: Vec::new(),
                missing_after_set: Vec::new(),
                unexpected_after_set: Vec::new(),
                status: CustomGroupMutationStatus::Complete,
                warnings: Vec::new(),
            },
        }),
        IpcMessage::Response(IpcResponse::CustomGroupError {
            request_id: Some(18),
            group_name: Some("RustTest".to_string()),
            message: "custom group not found".to_string(),
        }),
    ];

    for message in messages {
        let json = serde_json::to_string(&message).unwrap();
        assert!(!json.is_empty());
        let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, message);
    }
}

// ---- IpcEvent tests ----

#[test]
fn ipc_event_json_roundtrip_heartbeat() {
    let event = IpcMessage::Event(IpcEvent::Heartbeat {
        unix_ms: 1234567890,
    });
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn ipc_event_json_roundtrip_status_changed() {
    let status = DaemonStatus {
        opend: Default::default(),
        stats: moo_daemon_core::daemon::DaemonStats::default(),
        subscriber_count: 1,
        subscription_count: 2,
        pending_unsubscribe_count: 3,
        basic_quote_policy: BasicQuotePolicyStats::default(),
        order_book_policy: moo::OrderBookPolicyStats::default(),
        ticker_policy: moo::TickerPolicyStats::default(),
        kline_policy: moo::KlinePolicyStats::default(),
        timeline_policy: moo::TimelinePolicyStats::default(),
        startup_feed: moo_daemon_core::daemon::service::StartupFeedStatus::NotRun,
        diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus {
            startup_feed_force_fail: false,
            core_symbols: Vec::new(),
            watchlist_group_configured: false,
            ..Default::default()
        },
        last_refresh: moo_daemon_core::daemon::service::RefreshStatus::NotRun,
        rate_limit_status: vec![],
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
    };
    let event = IpcMessage::Event(IpcEvent::StatusChanged(status));
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn ipc_event_json_roundtrip_symbol_view_updated() {
    let view = moo::SymbolView {
        symbol: us_aapl(),
        display: moo::SymbolDisplay {
            market: "US".into(),
            code: "AAPL".into(),
            name: Some("Apple".into()),
            label: "US.AAPL".into(),
        },
        quote: None,
        feed_status: moo::SymbolFeedStatus {
            basic_quote: FeedDataStatus::NotRequested,
            order_book: FeedDataStatus::NotRequested,
            ticker: FeedDataStatus::NotRequested,
            timeline: FeedDataStatus::NotRequested,
            kline: vec![],
        },
        freshness: None,
        warnings: vec![],
        rolling_3m_pct: None,
    };
    let event = IpcMessage::Event(IpcEvent::SymbolViewUpdated(view));
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn ipc_event_json_roundtrip_order_book_view_updated() {
    let view = OrderBookView {
        symbol: us_aapl(),
        bids: vec![],
        asks: vec![],
        update_time: None,
        freshness: None,
        status: FeedDataStatus::NotRequested,
    };
    let event = IpcMessage::Event(IpcEvent::OrderBookViewUpdated(view));
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn ipc_event_json_roundtrip_ticker_view_updated() {
    let view = TickerView {
        symbol: us_aapl(),
        items: vec![],
        freshness: None,
        status: FeedDataStatus::NotRequested,
    };
    let event = IpcMessage::Event(IpcEvent::TickerViewUpdated(view));
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn ipc_event_json_roundtrip_candles_view_updated() {
    let view = CandlesView {
        symbol: us_aapl(),
        period: KlinePeriod::Min1,
        items: vec![],
        freshness: None,
        status: FeedDataStatus::NotRequested,
    };
    let event = IpcMessage::Event(IpcEvent::CandlesViewUpdated(view));
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn ipc_event_json_roundtrip_timeline_view_updated() {
    let view = TimelineView {
        symbol: us_aapl(),
        items: vec![],
        freshness: None,
        status: FeedDataStatus::NotRequested,
        session: None,
    };
    let event = IpcMessage::Event(IpcEvent::TimelineViewUpdated(view));
    let json = serde_json::to_string(&event).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, event);
}

#[test]
fn existing_request_response_ipc_roundtrip_with_event_variant() {
    let codec = JsonIpcCodec;

    let request = IpcMessage::Request(IpcRequest::GetStatus {
        request_id: Some(1),
    });
    let encoded = codec.encode(&request).unwrap();
    let decoded: IpcMessage = codec.decode(&encoded).unwrap();
    assert_eq!(decoded, request);

    let status = DaemonStatus {
        opend: Default::default(),
        stats: moo_daemon_core::daemon::DaemonStats::default(),
        subscriber_count: 0,
        subscription_count: 0,
        pending_unsubscribe_count: 0,
        basic_quote_policy: BasicQuotePolicyStats::default(),
        order_book_policy: moo::OrderBookPolicyStats::default(),
        ticker_policy: moo::TickerPolicyStats::default(),
        kline_policy: moo::KlinePolicyStats::default(),
        timeline_policy: moo::TimelinePolicyStats::default(),
        startup_feed: moo_daemon_core::daemon::service::StartupFeedStatus::NotRun,
        diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus {
            startup_feed_force_fail: false,
            core_symbols: Vec::new(),
            watchlist_group_configured: false,
            ..Default::default()
        },
        last_refresh: moo_daemon_core::daemon::service::RefreshStatus::NotRun,
        rate_limit_status: vec![],
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
    };
    let response = IpcMessage::Response(IpcResponse::Status {
        request_id: Some(1),
        status,
    });
    let encoded = codec.encode(&response).unwrap();
    let decoded: IpcMessage = codec.decode(&encoded).unwrap();
    assert_eq!(decoded, response);
}

#[test]
fn subscribe_events_request_response_roundtrip() {
    let codec = JsonIpcCodec;
    let request = IpcMessage::Request(IpcRequest::SubscribeEvents {
        request_id: Some(42),
    });
    let encoded = codec.encode(&request).unwrap();
    let decoded: IpcMessage = codec.decode(&encoded).unwrap();
    assert_eq!(decoded, request);

    let response = IpcMessage::Response(IpcResponse::EventsSubscribed {
        request_id: Some(42),
    });
    let encoded = codec.encode(&response).unwrap();
    let decoded: IpcMessage = codec.decode(&encoded).unwrap();
    assert_eq!(decoded, response);
}

#[test]
fn subscribe_events_with_capabilities_request_response_roundtrip() {
    let codec = JsonIpcCodec;
    let request = IpcMessage::Request(IpcRequest::SubscribeEventsWithCapabilities {
        request_id: Some(99),
        event_capabilities: vec![IpcEventCapability::TimelineByKey],
    });
    let encoded = codec.encode(&request).unwrap();
    let decoded: IpcMessage = codec.decode(&encoded).unwrap();
    assert_eq!(decoded, request);

    let response = IpcMessage::Response(IpcResponse::EventsSubscribedWithCapabilities {
        request_id: Some(99),
        accepted_capabilities: vec![IpcEventCapability::TimelineByKey],
    });
    let encoded = codec.encode(&response).unwrap();
    let decoded: IpcMessage = codec.decode(&encoded).unwrap();
    assert_eq!(decoded, response);
}

// --- StartupFeedStatus serialization tests ---

#[test]
fn startup_feed_status_not_run_serializes() {
    let status = moo_daemon_core::daemon::service::StartupFeedStatus::NotRun;
    let json = serde_json::to_string(&status).unwrap();
    assert_eq!(json, "\"NotRun\"");
    let decoded: moo_daemon_core::daemon::service::StartupFeedStatus =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, status);
}

#[test]
fn startup_feed_status_success_serializes() {
    let result = moo_daemon_core::daemon::service::StartupFeedAcquisitionResult {
        total_candidates: 2,
        watchlist_candidates: 2,
        restored_candidates: 0,
        open: 1,
        closed: 1,
        unknown: 0,
        fallback: 0,
        subscribed: 1,
        skipped: 1,
        decisions: vec![moo_daemon_core::daemon::service::StartupFeedDecision {
            security: Security::new(Market::Us, "AAPL"),
            state: moo_daemon_core::daemon::runtime_policy::MarketSessionState::Open,
            source: moo_daemon_core::daemon::runtime_policy::MarketSessionDecisionSource::OpenD,
            action: moo_daemon_core::daemon::service::StartupFeedAction::SubscribeBasic,
            reason: "test".into(),
            raw_state: Some(10),
        }],
    };
    let status = moo_daemon_core::daemon::service::StartupFeedStatus::Success(result);
    let json = serde_json::to_string(&status).unwrap();
    let decoded: moo_daemon_core::daemon::service::StartupFeedStatus =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, status);
}

#[test]
fn startup_feed_status_failed_serializes() {
    let failure = moo_daemon_core::daemon::service::StartupFeedFailure {
        kind: moo_daemon_core::daemon::service::StartupFeedFailureKind::RuntimeError,
        message: "test error".into(),
        previous_result_present: true,
        failed_at_unix_ms: Some(1234567890),
    };
    let status = moo_daemon_core::daemon::service::StartupFeedStatus::Failed(failure);
    let json = serde_json::to_string(&status).unwrap();
    let decoded: moo_daemon_core::daemon::service::StartupFeedStatus =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, status);
}

#[test]
fn daemon_status_roundtrip_with_startup_feed_not_run() {
    let status = moo::DaemonStatus {
        opend: Default::default(),
        stats: moo_daemon_core::daemon::DaemonStats::default(),
        subscriber_count: 0,
        subscription_count: 0,
        pending_unsubscribe_count: 0,
        basic_quote_policy: moo::BasicQuotePolicyStats::default(),
        order_book_policy: moo::OrderBookPolicyStats::default(),
        ticker_policy: moo::TickerPolicyStats::default(),
        kline_policy: moo::KlinePolicyStats::default(),
        timeline_policy: moo::TimelinePolicyStats::default(),
        startup_feed: moo_daemon_core::daemon::service::StartupFeedStatus::NotRun,
        diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus {
            startup_feed_force_fail: false,
            core_symbols: Vec::new(),
            watchlist_group_configured: false,
            ..Default::default()
        },
        last_refresh: moo_daemon_core::daemon::service::RefreshStatus::NotRun,
        rate_limit_status: vec![],
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
    };
    let json = serde_json::to_string(&status).unwrap();
    let decoded: moo::DaemonStatus = serde_json::from_str(&json).unwrap();
    assert_eq!(
        decoded.startup_feed,
        moo_daemon_core::daemon::service::StartupFeedStatus::NotRun
    );
}

#[test]
fn startup_feed_failure_kind_serializes() {
    let runtime_err = moo_daemon_core::daemon::service::StartupFeedFailureKind::RuntimeError;
    let json = serde_json::to_string(&runtime_err).unwrap();
    assert_eq!(json, "\"RuntimeError\"");
    let decoded: moo_daemon_core::daemon::service::StartupFeedFailureKind =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, runtime_err);

    let diag = moo_daemon_core::daemon::service::StartupFeedFailureKind::DiagnosticForceFail;
    let json = serde_json::to_string(&diag).unwrap();
    assert_eq!(json, "\"DiagnosticForceFail\"");
    let decoded: moo_daemon_core::daemon::service::StartupFeedFailureKind =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, diag);
}

#[test]
fn daemon_diagnostics_status_roundtrip() {
    let diagnostics = moo_daemon_core::daemon::DaemonDiagnosticsStatus {
        startup_feed_force_fail: true,
        core_symbols: Vec::new(),
        watchlist_group_configured: false,
        ..Default::default()
    };
    let json = serde_json::to_string(&diagnostics).unwrap();
    let decoded: moo_daemon_core::daemon::DaemonDiagnosticsStatus =
        serde_json::from_str(&json).unwrap();
    assert!(decoded.startup_feed_force_fail);
}

#[test]
fn daemon_status_roundtrip_with_diagnostics() {
    let status = moo::DaemonStatus {
        opend: Default::default(),
        stats: moo_daemon_core::daemon::DaemonStats::default(),
        subscriber_count: 0,
        subscription_count: 0,
        pending_unsubscribe_count: 0,
        basic_quote_policy: moo::BasicQuotePolicyStats::default(),
        order_book_policy: moo::OrderBookPolicyStats::default(),
        ticker_policy: moo::TickerPolicyStats::default(),
        kline_policy: moo::KlinePolicyStats::default(),
        timeline_policy: moo::TimelinePolicyStats::default(),
        startup_feed: moo_daemon_core::daemon::service::StartupFeedStatus::NotRun,
        diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus {
            startup_feed_force_fail: true,
            core_symbols: Vec::new(),
            watchlist_group_configured: false,
            ..Default::default()
        },
        last_refresh: moo_daemon_core::daemon::service::RefreshStatus::NotRun,
        rate_limit_status: vec![],
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
    };
    let json = serde_json::to_string(&status).unwrap();
    let decoded: moo::DaemonStatus = serde_json::from_str(&json).unwrap();
    assert!(decoded.diagnostics.startup_feed_force_fail);
    assert_eq!(
        decoded.startup_feed,
        moo_daemon_core::daemon::service::StartupFeedStatus::NotRun
    );
}

// --- RefreshWatchlist IPC tests ---

#[test]
fn refresh_watchlist_ack_serializes() {
    let gating = moo_daemon_core::daemon::service::StartupFeedAcquisitionResult {
        total_candidates: 2,
        watchlist_candidates: 2,
        restored_candidates: 0,
        open: 0,
        closed: 2,
        unknown: 0,
        fallback: 0,
        subscribed: 0,
        skipped: 2,
        decisions: vec![],
    };
    let result = moo_daemon_core::daemon::service::RefreshWatchlistResult {
        gating,
        diff: moo_daemon_core::daemon::service::RefreshWatchlistDiff {
            added: vec![],
            removed: vec![],
            unchanged: vec![],
            retained_by_manual: vec![],
            retained_by_persisted: vec![],
            eligible_for_auto_release: vec![],
            auto_release_requested: vec![],
            auto_release_skipped: vec![],
        },
    };
    let msg = IpcMessage::Response(IpcResponse::RefreshWatchlistAck {
        request_id: Some(10),
        snapshot: sample_watchlist_snapshot(),
        result,
    });
    let json = serde_json::to_string(&msg).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, msg);
}

#[test]
fn refresh_status_serde_roundtrip() {
    let not_run = moo_daemon_core::daemon::service::RefreshStatus::NotRun;
    let json = serde_json::to_string(&not_run).unwrap();
    assert_eq!(json, "\"NotRun\"");
    let decoded: moo_daemon_core::daemon::service::RefreshStatus =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, not_run);

    let gating = moo_daemon_core::daemon::service::StartupFeedAcquisitionResult {
        total_candidates: 1,
        watchlist_candidates: 1,
        restored_candidates: 0,
        open: 0,
        closed: 1,
        unknown: 0,
        fallback: 0,
        subscribed: 0,
        skipped: 1,
        decisions: vec![],
    };
    let wr = moo_daemon_core::daemon::service::RefreshWatchlistResult {
        gating,
        diff: moo_daemon_core::daemon::service::RefreshWatchlistDiff {
            added: vec![],
            removed: vec![],
            unchanged: vec![],
            retained_by_manual: vec![],
            retained_by_persisted: vec![],
            eligible_for_auto_release: vec![],
            auto_release_requested: vec![],
            auto_release_skipped: vec![],
        },
    };
    let success = moo_daemon_core::daemon::service::RefreshStatus::Success(wr);
    let json = serde_json::to_string(&success).unwrap();
    let decoded: moo_daemon_core::daemon::service::RefreshStatus =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, success);

    let failure = moo_daemon_core::daemon::service::RefreshStatus::Failed(
        moo_daemon_core::daemon::service::StartupFeedFailure {
            kind: moo_daemon_core::daemon::service::StartupFeedFailureKind::RuntimeError,
            message: "refresh failed".into(),
            previous_result_present: false,
            failed_at_unix_ms: None,
        },
    );
    let json = serde_json::to_string(&failure).unwrap();
    let decoded: moo_daemon_core::daemon::service::RefreshStatus =
        serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, failure);
}

#[test]
fn daemon_status_roundtrip_with_last_refresh() {
    let status = moo::DaemonStatus {
        opend: Default::default(),
        stats: moo_daemon_core::daemon::DaemonStats::default(),
        subscriber_count: 0,
        subscription_count: 0,
        pending_unsubscribe_count: 0,
        basic_quote_policy: moo::BasicQuotePolicyStats::default(),
        order_book_policy: moo::OrderBookPolicyStats::default(),
        ticker_policy: moo::TickerPolicyStats::default(),
        kline_policy: moo::KlinePolicyStats::default(),
        timeline_policy: moo::TimelinePolicyStats::default(),
        startup_feed: moo_daemon_core::daemon::service::StartupFeedStatus::NotRun,
        diagnostics: moo_daemon_core::daemon::DaemonDiagnosticsStatus {
            startup_feed_force_fail: false,
            core_symbols: Vec::new(),
            ..Default::default()
        },
        last_refresh: moo_daemon_core::daemon::service::RefreshStatus::Success(
            moo_daemon_core::daemon::service::RefreshWatchlistResult {
                gating: moo_daemon_core::daemon::service::StartupFeedAcquisitionResult {
                    total_candidates: 3,
                    watchlist_candidates: 2,
                    restored_candidates: 1,
                    open: 1,
                    closed: 2,
                    unknown: 0,
                    fallback: 0,
                    subscribed: 1,
                    skipped: 2,
                    decisions: vec![],
                },
                diff: moo_daemon_core::daemon::service::RefreshWatchlistDiff {
                    added: vec![],
                    removed: vec![],
                    unchanged: vec![],
                    retained_by_manual: vec![],
                    retained_by_persisted: vec![],
                    eligible_for_auto_release: vec![],
                    auto_release_requested: vec![],
                    auto_release_skipped: vec![],
                },
            },
        ),
        rate_limit_status: vec![],
        static_metadata_stale: false,
        static_metadata_persistence: Default::default(),
    };
    let json = serde_json::to_string(&status).unwrap();
    let decoded: moo::DaemonStatus = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, status);
}

// --- GetMarketDataView IPC tests ---

#[test]
fn market_data_view_request_serde() {
    let req = IpcMessage::Request(IpcRequest::GetMarketDataView {
        request_id: Some(1),
        symbols: vec![
            Security::new(Market::Us, "AAPL"),
            Security::new(Market::Us, "NVDA"),
        ],
        periods: vec![KlinePeriod::Min3, KlinePeriod::Min15],
    });
    let json = serde_json::to_string(&req).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, req);
}

#[test]
fn market_data_quote_display_serde_roundtrip() {
    let display = moo::MarketDataQuoteDisplay {
        last: Some("123.450000".to_string()),
        change: Some("1.230000".to_string()),
        change_rate: Some("1.000000".to_string()),
    };
    let json = serde_json::to_string(&display).unwrap();
    let decoded: moo::MarketDataQuoteDisplay = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, display);
}

#[test]
fn market_snapshot_quote_serde_roundtrip() {
    let quote = moo::MarketSnapshotQuote {
        security: Security::new(Market::Us, "AAPL"),
        name: Some("Apple".to_string()),
        update_time: Some("2026-06-26 16:00:00".to_string()),
        last_price: Some(123.45),
        open_price: Some(120.0),
        high_price: Some(124.0),
        low_price: Some(119.0),
        prev_close_price: Some(120.0),
        volume: Some(12345.0),
        turnover: Some(45678.0),
        plate_valid: false,
        plate_raise_count: None,
        plate_fall_count: None,
        plate_equal_count: None,
    };
    let json = serde_json::to_string(&quote).unwrap();
    assert!(json.contains("update_time"));
    let decoded: moo::MarketSnapshotQuote = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, quote);
}

#[test]
fn market_data_previous_day_fallback_source_serde_roundtrip() {
    let entry = moo::MarketDataViewEntry {
        security: Security::new(Market::Us, "AAPL"),
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(moo::MarketDataQuoteDisplay {
            last: Some("123.450000".to_string()),
            change: None,
            change_rate: None,
        }),
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: Some(moo::MarketDataFallbackSource::PreviousTradingDayHistory),
        fallback_reason: Some(
            "fallback=previous_trading_day fallback_reason=market_closed_snapshot_empty selected_bar=2026-06-26 16:00:00"
                .to_string(),
        ),
        fallback_time: Some("2026-06-26 16:00:00".to_string()),
        candles: vec![],
        errors: vec![moo::MarketDataViewError {
            scope: moo::MarketDataViewErrorScope::Snapshot,
            message: "previous trading day fallback: close only".to_string(),
        }],
    };
    let json = serde_json::to_string(&entry).unwrap();
    assert!(json.contains("PreviousTradingDayHistory"));
    assert!(json.contains("fallback_time"));
    assert!(json.contains("2026-06-26 16:00:00"));
    let decoded: moo::MarketDataViewEntry = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, entry);
}

#[test]
fn market_data_view_response_serde() {
    let entry = moo::MarketDataViewEntry {
        security: Security::new(Market::Us, "AAPL"),
        snapshot: None,
        snapshot_source: None,
        quote_display: Some(moo::MarketDataQuoteDisplay {
            last: Some("123.450000".to_string()),
            change: Some("1.230000".to_string()),
            change_rate: Some("1.000000".to_string()),
        }),
        quote_source: Some(moo::MarketDataQuoteSource::MarketSnapshot),
        quote_time: Some("2026-06-26 16:00:00".to_string()),
        market_snapshot: Some(moo::MarketSnapshotQuote {
            security: Security::new(Market::Us, "AAPL"),
            name: Some("Apple".to_string()),
            update_time: Some("2026-06-26 16:00:00".to_string()),
            last_price: Some(123.45),
            open_price: Some(120.0),
            high_price: Some(124.0),
            low_price: Some(119.0),
            prev_close_price: Some(120.0),
            volume: Some(12345.0),
            turnover: Some(45678.0),
            plate_valid: false,
            plate_raise_count: None,
            plate_fall_count: None,
            plate_equal_count: None,
        }),
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let view = moo::MarketDataView {
        results: vec![entry],
    };
    let resp = IpcMessage::Response(IpcResponse::MarketDataViewResult {
        request_id: Some(1),
        view,
    });
    let json = serde_json::to_string(&resp).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, resp);
}

#[test]
fn market_data_view_entry_full_security() {
    let us_aapl = moo::MarketDataViewEntry {
        security: Security::new(Market::Us, "AAPL"),
        snapshot: None,
        snapshot_source: None,
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    let hk_aapl = moo::MarketDataViewEntry {
        security: Security::new(Market::Hk, "AAPL"),
        snapshot: None,
        snapshot_source: None,
        quote_display: None,
        quote_source: None,
        quote_time: None,
        market_snapshot: None,
        fallback_source: None,
        fallback_reason: None,
        fallback_time: None,
        candles: vec![],
        errors: vec![],
    };
    // Different markets, same code — should not be equal
    assert_ne!(us_aapl, hk_aapl);
}

// --- GetWatchlistMarketDataView IPC tests ---

#[test]
fn watchlist_market_data_view_request_serde() {
    let req = IpcMessage::Request(IpcRequest::GetWatchlistMarketDataView {
        request_id: Some(1),
        group_name: None,
        periods: vec![KlinePeriod::Min3, KlinePeriod::Min15],
    });
    let json = serde_json::to_string(&req).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, req);
}

#[test]
fn watchlist_market_data_view_response_serde() {
    let diagnostics = WatchlistMarketDataViewDiagnostics {
        watchlist_source: WatchlistMarketDataViewSource::CurrentDaemonWatchlistSnapshot,
        group_name: None,
        group_found: true,
        total_candidates: 2,
        deduped_symbols: 2,
    };
    let view = WatchlistMarketDataView {
        view: MarketDataView { results: vec![] },
        symbol_count: 0,
        diagnostics,
    };
    let resp = IpcResponse::WatchlistMarketDataViewResult {
        request_id: Some(1),
        view,
    };
    let msg = IpcMessage::Response(resp);
    let json = serde_json::to_string(&msg).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, msg);
}

#[test]
fn watchlist_groups_view_serde_roundtrip() {
    let view = sample_watchlist_groups_view();
    let json = serde_json::to_string(&view).unwrap();
    let decoded: WatchlistGroupsView = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, view);
}

#[test]
fn watchlist_groups_request_serde() {
    let req = IpcMessage::Request(IpcRequest::GetWatchlistGroups {
        request_id: Some(77),
    });
    let json = serde_json::to_string(&req).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, req);
}

#[test]
fn watchlist_groups_response_serde() {
    let msg = IpcMessage::Response(IpcResponse::WatchlistGroupsResult {
        request_id: Some(78),
        view: sample_watchlist_groups_view(),
    });
    let json = serde_json::to_string(&msg).unwrap();
    let decoded: IpcMessage = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, msg);
}
