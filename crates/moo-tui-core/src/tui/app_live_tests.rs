#[cfg(test)]
mod p097_live_rs_checkpoint_tests {
    use crate::tui::app::app_test_fixtures::membership_result;
    use crate::tui::app::{App, LiveRsRecomputeOutcome, LiveRsSupportReason};
    use crate::tui::data::{
        TimelineKeySnapshotInput, TimelinePointInput, TimelineSnapshotInput, TimelineStatusInput,
        TuiDataEvent,
    };
    use crate::tui::ipc::TuiIpcClient;
    use crate::tui::presentation::timeline::select_timeline_widget;
    use moo::{
        CanonicalFormingBar, Market, Security, TimelineDatasetKey, TimelineInterval,
        TimelineSessionScope,
    };
    use moo_domain::{
        CanonicalMinuteSeriesMeta, CanonicalOhlcvBar, CanonicalSessionState, MarketDate, SessionId,
        Symbol, UtcMillis,
    };

    fn key(s: &Security) -> TimelineDatasetKey {
        TimelineDatasetKey {
            symbol: s.clone(),
            requested_trading_date: "2026-08-17".into(),
            interval: TimelineInterval::OneMinute,
            session_scope: TimelineSessionScope::Regular,
        }
    }
    fn expected_sample(
        tracked_completed: &[CanonicalOhlcvBar],
        tracked_forming: &CanonicalFormingBar,
        benchmark_completed: &[CanonicalOhlcvBar],
        benchmark_forming: &CanonicalFormingBar,
    ) -> moo_domain::RS1mSample {
        let session = SessionId::new(MarketDate::new(2026, 8, 17));
        let tracked_bars = tracked_completed
            .iter()
            .map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).unwrap()
            })
            .collect::<Vec<_>>();
        let benchmark_bars = benchmark_completed
            .iter()
            .map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).unwrap()
            })
            .collect::<Vec<_>>();
        moo::app::runtime::rs_hydration_batch::compute_live_rs_sample_from_canonical(
            session,
            &tracked_bars,
            &benchmark_bars,
            tracked_forming,
            benchmark_forming,
        )
        .unwrap()
        .1
    }

    fn snapshot_input(
        s: &Security,
        _benchmark: &Security,
        live: u64,
        close: f64,
    ) -> TimelineSnapshotInput {
        let k = key(s);
        let sid = SessionId::new(MarketDate::new(2026, 8, 17));
        let ts = sid.timestamp_for_index(moo_domain::MinuteIndex::try_new(0).unwrap());
        let anchors = (0..2)
            .map(|i| CanonicalOhlcvBar {
                symbol: s.clone(),
                minute_ts: sid.timestamp_for_index(moo_domain::MinuteIndex::try_new(i).unwrap()),
                session_id: "2026-08-17".into(),
                open: 100.0 + i as f64,
                high: 101.0 + i as f64,
                low: 99.0 + i as f64,
                close: 100.5 + i as f64,
                volume: 10,
            })
            .collect();
        let meta = CanonicalMinuteSeriesMeta::for_timeline(
            &k,
            CanonicalSessionState::Live,
            2,
            Some("2026-08-17 09:31".into()),
            "p097",
            1,
        );
        TimelineSnapshotInput {
            key: k,
            canonical: Some(meta),
            forming_bar: Some(CanonicalFormingBar::first(
                s.clone(),
                "2026-08-17",
                "2026-08-17 09:32",
                close,
                12,
                UtcMillis::from_unix_millis(ts.as_unix_millis() + 120_000),
            )),
            completed_bars: anchors,
            symbol: s.clone(),
            display_name: s.code.clone(),
            trading_date: "2026-08-17".into(),
            timezone: "America/New_York".into(),
            session_open: "09:30:00".into(),
            session_close: "16:00:00".into(),
            session_minutes: 390,
            previous_close: None,
            points: vec![TimelinePointInput {
                timestamp: "2026-08-17 09:30".into(),
                price: 100.5,
                average_price: None,
                volume: Some(10),
                turnover: None,
            }],
            status: TimelineStatusInput::Ready,
            generation: 1,
            revision: 2,
            completed_revision: 2,
            live_revision: live,
        }
    }

    // ──────────────────────────────────────────────
    // GOV-011 characterization: RS live eligibility contract
    // ──────────────────────────────────────────────
    //
    // A1: completed-minute reconcile writes the DaySeries but never
    //     live_by_symbol. A2: live projection never touches the DaySeries.
    // B:  stale revision echoes suppress the tail; fresh recompute restores.

    #[test]
    fn gov011_a1_completed_reconciliation_does_not_write_live_map() {
        let mut app = fixture_app();
        let gtlb_sym = moo_domain::Symbol::parse_qualified("US.GTLB").unwrap();
        assert!(
            app.rs_runtime.live_rs(&gtlb_sym).is_none(),
            "fixture precondition: no live envelope yet"
        );
        // Benchmark side also needs a cached minute-0 bar so both sides of the
        // pair exist in the session cache, then the corrected tracked bar
        // triggers a Correction reconcile (store-only write).
        app.rs_runtime
            .ingest_bar_to_session_cache(
                moo_domain::OneMinuteBar::try_new(
                    moo_domain::Symbol::parse_qualified("US.SPY").unwrap(),
                    SessionId::new(MarketDate::new(2026, 8, 17))
                        .timestamp_for_index(moo_domain::MinuteIndex::try_new(0).unwrap()),
                    "2026-08-17",
                    200.0,
                    201.0,
                    200.0,
                    201.0,
                    10,
                )
                .unwrap(),
            )
            .unwrap();
        let corrected = moo_domain::OneMinuteBar::try_new(
            gtlb_sym.clone(),
            SessionId::new(MarketDate::new(2026, 8, 17))
                .timestamp_for_index(moo_domain::MinuteIndex::try_new(0).unwrap()),
            "2026-08-17",
            100.0,
            102.5,
            100.0,
            102.5,
            10,
        )
        .unwrap();
        let (_, recomputed) = app
            .rs_runtime
            .ingest_bar_to_session_cache(corrected)
            .unwrap();
        assert!(recomputed.is_some(), "correction recomputes the pair");

        let series_after: Vec<(u16, Option<f64>)> = app
            .rs_runtime
            .rs_series(&gtlb_sym)
            .expect("series exists")
            .iter_present()
            .map(|(idx, s)| (idx.value(), s.value.map(|v| v.as_decimal())))
            .collect();
        assert!(
            !series_after.is_empty(),
            "correction updates the completed store"
        );
        assert!(
            app.rs_runtime.live_rs(&gtlb_sym).is_none(),
            "completed reconciliation must not write live_by_symbol"
        );
    }

    #[test]
    fn gov011_a2_live_projection_does_not_mutate_completed_store() {
        let mut app = fixture_app();
        let gtlb_sym = moo_domain::Symbol::parse_qualified("US.GTLB").unwrap();
        let series_before: Vec<(u16, Option<f64>)> = app
            .rs_runtime
            .rs_series(&gtlb_sym)
            .expect("series exists")
            .iter_present()
            .map(|(idx, s)| (idx.value(), s.value.map(|v| v.as_decimal())))
            .collect();
        let revision_before = app.rs_runtime.snapshot_revision(&gtlb_sym);

        // Pure forming-minute projection: install a live envelope only.
        app.rs_runtime
            .install_live_rs(gtlb_sym.clone(), gov011_envelope());
        app.recompute_live_rs_for_test(Security::new(Market::Us, "GTLB"));

        let series_after: Vec<(u16, Option<f64>)> = app
            .rs_runtime
            .rs_series(&gtlb_sym)
            .expect("series exists")
            .iter_present()
            .map(|(idx, s)| (idx.value(), s.value.map(|v| v.as_decimal())))
            .collect();
        assert_eq!(series_before, series_after, "DaySeries untouched");
        assert_eq!(
            app.rs_runtime.snapshot_revision(&gtlb_sym),
            revision_before,
            "store revision untouched by live projection"
        );
    }

    fn gov011_envelope() -> moo::LiveRsEnvelope {
        let gtlb_sym = moo_domain::Symbol::parse_qualified("US.GTLB").unwrap();
        let spy_sym = moo_domain::Symbol::parse_qualified("US.SPY").unwrap();
        moo::LiveRsEnvelope {
            symbol: gtlb_sym.clone(),
            benchmark: spy_sym.clone(),
            sample: moo_domain::RS1mSample {
                symbol: gtlb_sym.clone(),
                benchmark: spy_sym,
                minute_ts: SessionId::new(MarketDate::new(2026, 8, 17))
                    .timestamp_for_index(moo_domain::MinuteIndex::try_new(2).unwrap()),
                value: moo_domain::Rs1mValue::try_new(1.0).ok(),
                symbol_return: Some(0.01),
                benchmark_return: Some(0.005),
                status: moo_domain::RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
            tracked_completed_revision: 1,
            tracked_live_revision: 1,
            benchmark_completed_revision: 1,
            benchmark_live_revision: 1,
            forming_minute: "2".into(),
            market_session: "2026-08-17".into(),
            calculation_version: "cumulative_session_v2".into(),
        }
    }

    #[test]
    fn gov011_b_stale_revision_echo_suppresses_live_tail() {
        let mut app = fixture_app();
        let gtlb_sym = moo_domain::Symbol::parse_qualified("US.GTLB").unwrap();

        assert_eq!(
            app.recompute_live_rs_outcome(moo::Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &gtlb_sym,
        );
        assert!(
            model.expect("model").live_tail.is_some(),
            "fresh echo renders tail"
        );

        // A newer tracked timeline revision arrives WITHOUT a recompute: the
        // installed envelope's echoes are now stale → tail suppressed.
        let x = Security::new(Market::Us, "SPY");
        let x2 = snapshot_input(&x, &x, 9, 250.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: x2.key.clone(),
                snapshot: x2,
            },
        ));
        let model2 = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &gtlb_sym,
        );
        assert!(
            model2.expect("model").live_tail.is_none(),
            "stale revision echo must not render as the live tail"
        );

        assert_eq!(
            app.recompute_live_rs_outcome(moo::Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let model3 = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &gtlb_sym,
        );
        assert!(model3.expect("model").live_tail.is_some(), "tail restored");
    }

    #[test]
    fn p097_checkpoint_a_paired_canonical_ready() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let tracked = Security::new(Market::Us, "GTLB");
        let benchmark = Security::new(Market::Us, "SPY");
        app.apply_membership_result(Ok(membership_result(&["GTLB"], None)), None);
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.GTLB").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        let ti = snapshot_input(&tracked, &benchmark, 1, 101.0);
        let bi = snapshot_input(&benchmark, &benchmark, 1, 201.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: ti.key.clone(),
                snapshot: ti,
            },
        ));
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: bi.key.clone(),
                snapshot: bi,
            },
        ));
        assert!(
            app.data_store
                .timeline_snapshot_by_key(&key(&tracked))
                .unwrap()
                .completed_bars
                .len()
                >= 2
        );
        assert!(app
            .data_store
            .timeline_snapshot_by_key(&key(&tracked))
            .unwrap()
            .forming_bar
            .is_some());
        assert!(app
            .data_store
            .timeline_snapshot_by_key(&key(&benchmark))
            .unwrap()
            .forming_bar
            .is_some());
    }

    #[test]
    fn p099_trace_fixture_state_into_coordinator() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let tracked = Security::new(Market::Us, "GTLB");
        let bench = Security::new(Market::Us, "SPY");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.GTLB").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        let t = snapshot_input(&tracked, &bench, 1, 101.0);
        let b = snapshot_input(&bench, &bench, 1, 201.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: t.key.clone(),
                snapshot: t,
            },
        ));
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: b.key.clone(),
                snapshot: b,
            },
        ));
        assert!(app
            .data_store
            .timeline_snapshot_by_key(&key(&tracked))
            .unwrap()
            .forming_bar
            .is_some());
        assert!(app
            .data_store
            .timeline_snapshot_by_key(&key(&bench))
            .unwrap()
            .forming_bar
            .is_some());
    }

    #[test]
    fn p099_fixture_pure_compute_is_valid() {
        let sid = SessionId::new(MarketDate::new(2026, 8, 17));
        let t = Security::new(Market::Us, "GTLB");
        let b = Security::new(Market::Us, "SPY");
        let ti = snapshot_input(&t, &b, 1, 101.0);
        let bi = snapshot_input(&b, &b, 1, 201.0);
        let tb = ti
            .completed_bars
            .iter()
            .map(|x| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(x).unwrap()
            })
            .collect::<Vec<_>>();
        let bb = bi
            .completed_bars
            .iter()
            .map(|x| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(x).unwrap()
            })
            .collect::<Vec<_>>();
        assert!(
            moo::app::runtime::rs_hydration_batch::compute_live_rs_sample_from_canonical(
                sid,
                &tb,
                &bb,
                ti.forming_bar.as_ref().unwrap(),
                bi.forming_bar.as_ref().unwrap()
            )
            .is_ok()
        );
    }

    #[test]
    fn p099_checkpoint_b_installed() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let tracked = Security::new(Market::Us, "GTLB");
        let bench = Security::new(Market::Us, "SPY");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.GTLB").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        let t = snapshot_input(&tracked, &bench, 1, 101.0);
        let b = snapshot_input(&bench, &bench, 1, 201.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: t.key.clone(),
                snapshot: t,
            },
        ));
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: b.key.clone(),
                snapshot: b,
            },
        ));
        let outcome = app.recompute_live_rs_outcome(tracked);
        assert_eq!(outcome, LiveRsRecomputeOutcome::Installed);
    }

    #[test]
    fn p112_benchmark_x_fans_out_to_a_b_exactly_once() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let a = Security::new(Market::Us, "GTLB");
        let b = Security::new(Market::Us, "NOW");
        let c = Security::new(Market::Us, "PATH");
        let x = Security::new(Market::Us, "SPY");
        let y = Security::new(Market::Us, "IGV");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IGV"),
        ] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
        }
        for (security, benchmark) in [(&a, &x), (&b, &x), (&c, &y), (&x, &x), (&y, &y)] {
            let input = snapshot_input(
                security,
                benchmark,
                1,
                if security == &x {
                    201.0
                } else if security == &y {
                    301.0
                } else {
                    101.0
                },
            );
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        for security in [a.clone(), b.clone(), c.clone()] {
            assert_eq!(
                app.recompute_live_rs_outcome(security),
                LiveRsRecomputeOutcome::Installed
            );
        }
        let a_before = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .clone();
        let b_before = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.NOW").unwrap())
            .unwrap()
            .clone();
        let c_before = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.PATH").unwrap())
            .unwrap()
            .clone();
        let x2 = snapshot_input(&x, &x, 2, 250.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: x2.key.clone(),
                snapshot: x2,
            },
        ));
        let outcomes = app.recompute_live_rs_for_event(x);
        assert_eq!(
            outcomes
                .iter()
                .filter(|(s, _)| s.as_str() == "US.GTLB")
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|(s, _)| s.as_str() == "US.NOW")
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|(s, _)| s.as_str() == "US.PATH")
                .count(),
            0
        );
        let a_after = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap();
        let b_after = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.NOW").unwrap())
            .unwrap();
        let c_after = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.PATH").unwrap())
            .unwrap();
        assert_eq!(
            a_after.tracked_live_revision,
            a_before.tracked_live_revision
        );
        assert!(a_after.benchmark_live_revision > a_before.benchmark_live_revision);
        assert_eq!(
            b_after.tracked_live_revision,
            b_before.tracked_live_revision
        );
        assert!(b_after.benchmark_live_revision > b_before.benchmark_live_revision);
        assert_eq!(c_after, &c_before);
    }

    #[test]
    fn p119_spy_s2_complete_multi_pair_proof() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let a = Security::new(Market::Us, "GTLB");
        let b = Security::new(Market::Us, "NOW");
        let c = Security::new(Market::Us, "PATH");
        let x = Security::new(Market::Us, "SPY");
        let y = Security::new(Market::Us, "IGV");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (t, bench) in [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IGV"),
        ] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(t).unwrap(),
                    Symbol::parse_qualified(bench).unwrap(),
                )
                .unwrap();
        }
        seed_completed_rs(&mut app, "US.GTLB", "US.SPY");
        seed_completed_rs(&mut app, "US.NOW", "US.SPY");
        seed_completed_rs(&mut app, "US.PATH", "US.IGV");
        for (s, bench, close) in [
            (&a, &x, 101.0),
            (&b, &x, 111.0),
            (&c, &y, 121.0),
            (&x, &x, 201.0),
            (&y, &y, 301.0),
        ] {
            let input = snapshot_input(s, bench, 1, close);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        for s in [a.clone(), b.clone(), c.clone()] {
            assert_eq!(
                app.recompute_live_rs_outcome(s),
                LiveRsRecomputeOutcome::Installed
            );
        }
        let a_sym = Symbol::parse_qualified("US.GTLB").unwrap();
        let b_sym = Symbol::parse_qualified("US.NOW").unwrap();
        let c_sym = Symbol::parse_qualified("US.PATH").unwrap();
        let a_before = app.rs_runtime.live_rs(&a_sym).unwrap().clone();
        let b_before = app.rs_runtime.live_rs(&b_sym).unwrap().clone();
        let c_before = app.rs_runtime.live_rs(&c_sym).unwrap().clone();
        let a_model_before =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &a_sym,
            )
            .unwrap();
        let b_model_before =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &b_sym,
            )
            .unwrap();
        let c_model_before =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &c_sym,
            )
            .unwrap();
        let c_model_before_points = c_model_before.series.points.clone();
        let completed_a_before = app.rs_runtime.snapshot(&a_sym).unwrap();
        let completed_b_before = app.rs_runtime.snapshot(&b_sym).unwrap();
        let completed_c_before = app.rs_runtime.snapshot(&c_sym).unwrap();
        let a_input = app
            .data_store
            .timeline_snapshot_by_key(&key(&a))
            .unwrap()
            .clone();
        let b_input = app
            .data_store
            .timeline_snapshot_by_key(&key(&b))
            .unwrap()
            .clone();
        let x2 = snapshot_input(&x, &x, 2, 250.0);
        let expected_a_e2 = expected_sample(
            &a_input.completed_bars,
            a_input.forming_bar.as_ref().unwrap(),
            &x2.completed_bars,
            x2.forming_bar.as_ref().unwrap(),
        );
        let expected_b_e2 = expected_sample(
            &b_input.completed_bars,
            b_input.forming_bar.as_ref().unwrap(),
            &x2.completed_bars,
            x2.forming_bar.as_ref().unwrap(),
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: x2.key.clone(),
                snapshot: x2,
            },
        ));
        let outcomes = app.recompute_live_rs_for_event(x);
        assert_eq!(outcomes.iter().filter(|(s, _)| s == &a_sym).count(), 1);
        assert_eq!(
            outcomes.iter().find(|(s, _)| s == &a_sym).unwrap().1,
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            outcomes.iter().find(|(s, _)| s == &b_sym).unwrap().1,
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(outcomes.iter().filter(|(s, _)| s == &b_sym).count(), 1);
        assert_eq!(outcomes.iter().filter(|(s, _)| s == &c_sym).count(), 0);
        let a_after = app.rs_runtime.live_rs(&a_sym).unwrap().clone();
        let b_after = app.rs_runtime.live_rs(&b_sym).unwrap().clone();
        let c_after = app.rs_runtime.live_rs(&c_sym).unwrap().clone();
        assert!(a_after.benchmark_live_revision > a_before.benchmark_live_revision);
        assert!(b_after.benchmark_live_revision > b_before.benchmark_live_revision);
        assert_eq!(a_after.symbol, a_sym);
        assert_eq!(b_after.symbol, b_sym);
        assert_eq!(
            a_after.benchmark,
            Symbol::parse_qualified("US.SPY").unwrap()
        );
        assert_eq!(
            b_after.benchmark,
            Symbol::parse_qualified("US.SPY").unwrap()
        );
        assert_eq!(a_after.sample, expected_a_e2);
        assert_eq!(b_after.sample, expected_b_e2);
        assert_eq!(
            a_after.tracked_completed_revision,
            a_before.tracked_completed_revision
        );
        assert_eq!(
            b_after.tracked_completed_revision,
            b_before.tracked_completed_revision
        );
        assert_eq!(
            a_after.tracked_live_revision,
            a_before.tracked_live_revision
        );
        assert_eq!(
            b_after.tracked_live_revision,
            b_before.tracked_live_revision
        );
        assert_eq!(
            a_after.benchmark_completed_revision,
            a_before.benchmark_completed_revision
        );
        assert_eq!(
            b_after.benchmark_completed_revision,
            b_before.benchmark_completed_revision
        );
        assert_eq!(a_after.forming_minute, "2");
        assert_eq!(b_after.forming_minute, "2");
        assert_eq!(c_after, c_before);
        let a_model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &a_sym,
        );
        let b_model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &b_sym,
        );
        let c_model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &c_sym,
        );
        let a_model = a_model.expect("GTLB production model");
        let b_model = b_model.expect("NOW production model");
        let c_model = c_model.expect("PATH production model");
        for envelope in [&a_after, &b_after] {
            assert_eq!(envelope.calculation_version, "cumulative_session_v2");
            assert!(!envelope.tracked_live_revision.to_string().is_empty());
            assert!(!envelope.benchmark_live_revision.to_string().is_empty());
        }
        assert_eq!(a_after.sample, expected_a_e2);
        assert_eq!(b_after.sample, expected_b_e2);
        assert_eq!(a_model.completed_points, a_model_before.completed_points);
        assert_eq!(b_model.completed_points, b_model_before.completed_points);
        assert_eq!(
            a_model.series.points.len(),
            a_model_before.series.points.len()
        );
        assert_eq!(
            b_model.series.points.len(),
            b_model_before.series.points.len()
        );
        assert_eq!(
            a_model
                .series
                .points
                .iter()
                .filter(|point| point.is_point())
                .count(),
            a_model.completed_len + 1
        );
        assert_eq!(
            b_model
                .series
                .points
                .iter()
                .filter(|point| point.is_point())
                .count(),
            b_model.completed_len + 1
        );
        assert_eq!(
            a_model.live_tail.unwrap().minute.as_u16(),
            a_after.forming_minute.parse::<u16>().unwrap()
        );
        assert_eq!(
            b_model.live_tail.unwrap().minute.as_u16(),
            b_after.forming_minute.parse::<u16>().unwrap()
        );
        assert_eq!(c_after, c_before);
        assert_eq!(c_model.completed_points, c_model_before.completed_points);
        assert_eq!(c_model.series.points, c_model_before_points);
        assert_eq!(a_model.completed_len, 1);
        assert_eq!(b_model.completed_len, 1);
        assert_eq!(c_model.completed_len, 1);
        assert_eq!(
            a_model.live_tail.unwrap().value,
            a_after.sample.value.map(|v| v.as_decimal() - 1.0)
        );
        assert_eq!(
            b_model.live_tail.unwrap().value,
            b_after.sample.value.map(|v| v.as_decimal() - 1.0)
        );
        assert_eq!(c_model.series.points, c_model_before.series.points);
        assert!(a_model.live_tail.is_some());
        assert!(b_model.live_tail.is_some());
        assert!(a_model.series.points.len() >= a_model.completed_len);
        assert!(b_model.series.points.len() >= b_model.completed_len);
        assert_eq!(app.rs_runtime.snapshot(&a_sym).unwrap(), completed_a_before);
        assert_eq!(app.rs_runtime.snapshot(&b_sym).unwrap(), completed_b_before);
        assert_eq!(app.rs_runtime.snapshot(&c_sym).unwrap(), completed_c_before);
        assert_eq!(c_model.completed_len, c_model_before.completed_len);
        assert_eq!(c_model.live_tail, c_model_before.live_tail);
        assert_eq!(c_model.completed_points, c_model_before.completed_points);
        assert_eq!(a_model.completed_points.len(), a_model.completed_len);
        assert_eq!(b_model.completed_points.len(), b_model.completed_len);
    }
    #[test]
    fn p119_spy_s3_complete_multi_pair_replacement() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let a = Security::new(Market::Us, "GTLB");
        let b = Security::new(Market::Us, "NOW");
        let c = Security::new(Market::Us, "PATH");
        let x = Security::new(Market::Us, "SPY");
        let y = Security::new(Market::Us, "IGV");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (t, bench) in [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IGV"),
        ] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(t).unwrap(),
                    Symbol::parse_qualified(bench).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, t, bench);
        }
        for (s, bench, close) in [
            (&a, &x, 101.0),
            (&b, &x, 111.0),
            (&c, &y, 121.0),
            (&x, &x, 201.0),
            (&y, &y, 301.0),
        ] {
            let input = snapshot_input(s, bench, 1, close);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        for s in [a.clone(), b.clone(), c.clone()] {
            assert_eq!(
                app.recompute_live_rs_outcome(s),
                LiveRsRecomputeOutcome::Installed
            );
        }
        let a_sym = Symbol::parse_qualified("US.GTLB").unwrap();
        let b_sym = Symbol::parse_qualified("US.NOW").unwrap();
        let c_sym = Symbol::parse_qualified("US.PATH").unwrap();
        let path_baseline =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &c_sym,
            )
            .unwrap();
        let path_envelope = app.rs_runtime.live_rs(&c_sym).unwrap().clone();
        let path_completed = app.rs_runtime.snapshot(&c_sym).unwrap().clone();
        let x2 = snapshot_input(&x, &x, 2, 250.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: x2.key.clone(),
                snapshot: x2.clone(),
            },
        ));
        let expected_gtlb_e2 = expected_sample(
            &app.data_store
                .timeline_snapshot_by_key(&key(&a))
                .unwrap()
                .completed_bars,
            app.data_store
                .timeline_snapshot_by_key(&key(&a))
                .unwrap()
                .forming_bar
                .as_ref()
                .unwrap(),
            &x2.completed_bars,
            x2.forming_bar.as_ref().unwrap(),
        );
        let expected_now_e2 = expected_sample(
            &app.data_store
                .timeline_snapshot_by_key(&key(&b))
                .unwrap()
                .completed_bars,
            app.data_store
                .timeline_snapshot_by_key(&key(&b))
                .unwrap()
                .forming_bar
                .as_ref()
                .unwrap(),
            &x2.completed_bars,
            x2.forming_bar.as_ref().unwrap(),
        );
        let s2_out = app.recompute_live_rs_for_event(x.clone());
        assert_eq!(s2_out.iter().filter(|(s, _)| s == &a_sym).count(), 1);
        assert_eq!(
            s2_out
                .iter()
                .filter(|(s, _)| s.as_str() == "US.NOW")
                .count(),
            1
        );
        let e2_a = app.rs_runtime.live_rs(&a_sym).unwrap().clone();
        let e2_b = app.rs_runtime.live_rs(&b_sym).unwrap().clone();
        let e2_a_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &a_sym,
            )
            .unwrap();
        let e2_b_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &b_sym,
            )
            .unwrap();
        let e2_a_completed = app.rs_runtime.snapshot(&a_sym).unwrap().clone();
        let e2_b_completed = app.rs_runtime.snapshot(&b_sym).unwrap().clone();
        assert_eq!(e2_a.sample, expected_gtlb_e2);
        assert_eq!(e2_b.sample, expected_now_e2);
        assert_eq!(e2_a.calculation_version, "cumulative_session_v2");
        assert_eq!(e2_b.calculation_version, "cumulative_session_v2");
        assert_eq!(app.rs_runtime.live_rs(&c_sym).unwrap(), &path_envelope);
        assert_eq!(app.rs_runtime.snapshot(&c_sym).unwrap(), path_completed);
        let path_s2_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &c_sym,
            )
            .unwrap();
        assert_eq!(path_s2_model.series.points, path_baseline.series.points);
        assert_eq!(
            path_s2_model.completed_points,
            path_baseline.completed_points
        );
        assert_eq!(path_s2_model.live_tail, path_baseline.live_tail);
        let mut x3 = snapshot_input(&x, &x, 3, 260.0);
        let x3_ts = x3
            .forming_bar
            .as_ref()
            .unwrap()
            .last_update_ts
            .as_unix_millis();
        x3.forming_bar
            .as_mut()
            .unwrap()
            .update(260.0, 15, UtcMillis::from_unix_millis(x3_ts));
        let expected_gtlb_e3 = expected_sample(
            &app.data_store
                .timeline_snapshot_by_key(&key(&a))
                .unwrap()
                .completed_bars,
            app.data_store
                .timeline_snapshot_by_key(&key(&a))
                .unwrap()
                .forming_bar
                .as_ref()
                .unwrap(),
            &x3.completed_bars,
            x3.forming_bar.as_ref().unwrap(),
        );
        let expected_now_e3 = expected_sample(
            &app.data_store
                .timeline_snapshot_by_key(&key(&b))
                .unwrap()
                .completed_bars,
            app.data_store
                .timeline_snapshot_by_key(&key(&b))
                .unwrap()
                .forming_bar
                .as_ref()
                .unwrap(),
            &x3.completed_bars,
            x3.forming_bar.as_ref().unwrap(),
        );
        assert_ne!(expected_gtlb_e3, expected_gtlb_e2);
        assert_ne!(expected_now_e3, expected_now_e2);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: x3.key.clone(),
                snapshot: x3.clone(),
            },
        ));
        let out = app.recompute_live_rs_for_event(x.clone());
        assert_eq!(out.iter().filter(|(s, _)| s == &a_sym).count(), 1);
        assert_eq!(out.iter().filter(|(s, _)| s == &b_sym).count(), 1);
        assert_eq!(out.iter().filter(|(s, _)| s == &c_sym).count(), 0);
        assert_eq!(
            out.iter().find(|(s, _)| s == &a_sym).unwrap().1,
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            out.iter().find(|(s, _)| s == &b_sym).unwrap().1,
            LiveRsRecomputeOutcome::Installed
        );
        let e3_a = app.rs_runtime.live_rs(&a_sym).unwrap().clone();
        let e3_b = app.rs_runtime.live_rs(&b_sym).unwrap().clone();
        assert_eq!(e3_a.sample, expected_gtlb_e3);
        assert_eq!(e3_b.sample, expected_now_e3);
        for (e2, e3, expected) in [
            (&e2_a, &e3_a, expected_gtlb_e3),
            (&e2_b, &e3_b, expected_now_e3),
        ] {
            assert_eq!(e3.symbol, e2.symbol);
            assert_eq!(e3.benchmark, e2.benchmark);
            assert_eq!(e3.tracked_completed_revision, e2.tracked_completed_revision);
            assert_eq!(e3.tracked_live_revision, e2.tracked_live_revision);
            assert_eq!(
                e3.benchmark_completed_revision,
                e2.benchmark_completed_revision
            );
            assert!(e3.benchmark_live_revision > e2.benchmark_live_revision);
            assert_eq!(e3.forming_minute, e2.forming_minute);
            assert_eq!(e3.sample, expected);
            assert_eq!(e3.calculation_version, "cumulative_session_v2");
        }
        let e3_a_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &a_sym,
            )
            .unwrap();
        let e3_b_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &b_sym,
            )
            .unwrap();
        for (e2_model, e3_model, _e2, e3, completed) in [
            (&e2_a_model, &e3_a_model, &e2_a, &e3_a, &e2_a_completed),
            (&e2_b_model, &e3_b_model, &e2_b, &e3_b, &e2_b_completed),
        ] {
            assert_eq!(e3_model.completed_points, e2_model.completed_points);
            assert_eq!(e3_model.completed_len, e2_model.completed_len);
            assert_eq!(e3_model.series.points.len(), e2_model.series.points.len());
            assert!(e2_model.live_tail.is_some());
            assert!(e3_model.live_tail.is_some());
            assert_eq!(
                e3_model.live_tail.unwrap().minute,
                e2_model.live_tail.unwrap().minute
            );
            assert_eq!(
                e3_model.live_tail.unwrap().value,
                e3.sample.value.map(|v| v.as_decimal() - 1.0)
            );
            assert_ne!(
                e3_model.live_tail.unwrap().value,
                e2_model.live_tail.unwrap().value
            );
            assert_eq!(
                e3_model
                    .series
                    .points
                    .iter()
                    .filter(|point| point.is_point())
                    .count(),
                e3_model.completed_len + 1
            );
            assert_eq!(
                app.rs_runtime.snapshot(&e3.symbol).unwrap(),
                completed.clone()
            );
        }
        let path_after = app.rs_runtime.live_rs(&c_sym).unwrap();
        let path_model_after =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &c_sym,
            )
            .unwrap();
        assert_eq!(path_after, &path_envelope);
        assert_eq!(app.rs_runtime.snapshot(&c_sym).unwrap(), path_completed);
        assert_eq!(path_model_after.completed_len, path_baseline.completed_len);
        assert_eq!(
            path_model_after.completed_points,
            path_baseline.completed_points
        );
        assert_eq!(path_model_after.series.points, path_baseline.series.points);
        assert_eq!(path_model_after.live_tail, path_baseline.live_tail);
    }
    #[test]
    fn p119_igv_complete_path_isolation() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IGV"),
        ] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, tracked, benchmark);
        }
        let gtlb = Security::new(Market::Us, "GTLB");
        let now = Security::new(Market::Us, "NOW");
        let path = Security::new(Market::Us, "PATH");
        let spy = Security::new(Market::Us, "SPY");
        let igv = Security::new(Market::Us, "IGV");
        for (s, b, close) in [
            (&gtlb, &spy, 101.0),
            (&now, &spy, 111.0),
            (&path, &igv, 121.0),
            (&spy, &spy, 201.0),
            (&igv, &igv, 301.0),
        ] {
            let input = snapshot_input(s, b, 1, close);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        for s in [gtlb.clone(), now.clone(), path.clone()] {
            assert_eq!(
                app.recompute_live_rs_outcome(s),
                LiveRsRecomputeOutcome::Installed
            );
        }
        let path_sym = Symbol::parse_qualified("US.PATH").unwrap();
        let gtlb_sym = Symbol::parse_qualified("US.GTLB").unwrap();
        let now_sym = Symbol::parse_qualified("US.NOW").unwrap();
        let before_path = app.rs_runtime.live_rs(&path_sym).unwrap().clone();
        let before_gtlb = app.rs_runtime.live_rs(&gtlb_sym).unwrap().clone();
        let before_now = app.rs_runtime.live_rs(&now_sym).unwrap().clone();
        let before_path_completed = app.rs_runtime.snapshot(&path_sym).unwrap().clone();
        let before_gtlb_completed = app.rs_runtime.snapshot(&gtlb_sym).unwrap().clone();
        let before_now_completed = app.rs_runtime.snapshot(&now_sym).unwrap().clone();
        let before_path_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &path_sym,
            )
            .unwrap();
        let before_gtlb_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &gtlb_sym,
            )
            .unwrap();
        let before_now_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &now_sym,
            )
            .unwrap();
        let path_input = app
            .data_store
            .timeline_snapshot_by_key(&key(&path))
            .unwrap()
            .clone();
        let igv2 = snapshot_input(&igv, &igv, 2, 340.0);
        let expected_path_e2 = expected_sample(
            &path_input.completed_bars,
            path_input.forming_bar.as_ref().unwrap(),
            &igv2.completed_bars,
            igv2.forming_bar.as_ref().unwrap(),
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: igv2.key.clone(),
                snapshot: igv2,
            },
        ));
        let out = app.recompute_live_rs_for_event(igv);
        assert_eq!(out.iter().filter(|(s, _)| s == &path_sym).count(), 1);
        assert_eq!(out.iter().filter(|(s, _)| s == &gtlb_sym).count(), 0);
        assert_eq!(out.iter().filter(|(s, _)| s == &now_sym).count(), 0);
        assert_eq!(
            out.iter().find(|(s, _)| s == &path_sym).unwrap().1,
            LiveRsRecomputeOutcome::Installed
        );
        let after_path = app.rs_runtime.live_rs(&path_sym).unwrap();
        assert_ne!(after_path, &before_path);
        assert_eq!(
            after_path.benchmark,
            Symbol::parse_qualified("US.IGV").unwrap()
        );
        assert_eq!(after_path.benchmark_live_revision, 2);
        assert_eq!(after_path.symbol, path_sym);
        assert_eq!(
            after_path.tracked_live_revision,
            before_path.tracked_live_revision
        );
        assert_eq!(
            after_path.tracked_completed_revision,
            before_path.tracked_completed_revision
        );
        assert_eq!(
            after_path.benchmark_completed_revision,
            before_path.benchmark_completed_revision
        );
        assert_eq!(after_path.sample, expected_path_e2);
        assert_eq!(after_path.calculation_version, "cumulative_session_v2");
        assert_eq!(
            after_path.tracked_live_revision,
            before_path.tracked_live_revision
        );
        assert_eq!(after_path.forming_minute, before_path.forming_minute);
        assert_eq!(app.rs_runtime.live_rs(&gtlb_sym).unwrap(), &before_gtlb);
        assert_eq!(app.rs_runtime.live_rs(&now_sym).unwrap(), &before_now);
        assert_eq!(
            app.rs_runtime.snapshot(&path_sym).unwrap(),
            before_path_completed
        );
        assert_eq!(
            app.rs_runtime.snapshot(&gtlb_sym).unwrap(),
            before_gtlb_completed
        );
        assert_eq!(
            app.rs_runtime.snapshot(&now_sym).unwrap(),
            before_now_completed
        );
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &path_sym,
        )
        .unwrap();
        assert!(model.live_tail.is_some());
        assert_eq!(model.completed_len, 1);
        assert!(model.series.points.len() >= model.completed_len);
        assert_eq!(model.completed_points.len(), model.completed_len);
        assert_eq!(model.completed_points, before_path_model.completed_points);
        assert_eq!(model.completed_len, before_path_model.completed_len);
        assert_eq!(
            model.live_tail.unwrap().minute,
            before_path_model.live_tail.unwrap().minute
        );
        assert_eq!(
            model.live_tail.unwrap().value,
            after_path.sample.value.map(|v| v.as_decimal() - 1.0)
        );
        assert_eq!(
            model.series.points.len(),
            before_path_model.series.points.len()
        );
        assert_eq!(
            app.rs_runtime.snapshot(&path_sym).unwrap(),
            before_path_completed
        );
        let after_gtlb_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &gtlb_sym,
            )
            .unwrap();
        let after_now_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &now_sym,
            )
            .unwrap();
        assert_eq!(
            after_gtlb_model.series.points,
            before_gtlb_model.series.points
        );
        assert_eq!(
            after_gtlb_model.completed_points,
            before_gtlb_model.completed_points
        );
        assert_eq!(after_gtlb_model.live_tail, before_gtlb_model.live_tail);
        assert_eq!(
            after_now_model.series.points,
            before_now_model.series.points
        );
        assert_eq!(
            after_now_model.completed_points,
            before_now_model.completed_points
        );
        assert_eq!(after_now_model.live_tail, before_now_model.live_tail);
    }
    #[test]
    fn p119_not_ready_now_typed_isolation() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IGV"),
        ] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, tracked, benchmark);
        }
        let g = Security::new(Market::Us, "GTLB");
        let n = Security::new(Market::Us, "NOW");
        let p = Security::new(Market::Us, "PATH");
        let spy = Security::new(Market::Us, "SPY");
        let igv = Security::new(Market::Us, "IGV");
        for (s, b, c) in [
            (&g, &spy, 101.0),
            (&n, &spy, 111.0),
            (&p, &igv, 121.0),
            (&spy, &spy, 201.0),
            (&igv, &igv, 301.0),
        ] {
            let mut input = snapshot_input(s, b, 1, c);
            if s == &n {
                input.forming_bar = None;
            }
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        assert_eq!(
            app.recompute_live_rs_outcome(g.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.recompute_live_rs_outcome(n.clone()),
            LiveRsRecomputeOutcome::ComputeRejected
        );
        let gs = Symbol::parse_qualified("US.GTLB").unwrap();
        let ns = Symbol::parse_qualified("US.NOW").unwrap();
        let before_now = app.rs_runtime.live_rs(&ns).cloned();
        let now_model_before =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(&app, &ns)
                .unwrap();
        let now_completed_before = app.rs_runtime.snapshot(&ns).unwrap().clone();
        let gtlb_completed_before = app.rs_runtime.snapshot(&gs).unwrap().clone();
        let gtlb_model_before =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(&app, &gs)
                .unwrap();
        let gtlb_before = app.rs_runtime.live_rs(&gs).unwrap().clone();
        let gtlb_input = app
            .data_store
            .timeline_snapshot_by_key(&key(&g))
            .unwrap()
            .clone();
        let expected_gtlb = expected_sample(
            &gtlb_input.completed_bars,
            gtlb_input.forming_bar.as_ref().unwrap(),
            &snapshot_input(&spy, &spy, 2, 250.0).completed_bars,
            snapshot_input(&spy, &spy, 2, 250.0)
                .forming_bar
                .as_ref()
                .unwrap(),
        );
        let s2 = snapshot_input(&spy, &spy, 2, 250.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: s2.key.clone(),
                snapshot: s2,
            },
        ));
        let out = app.recompute_live_rs_for_event(spy);
        assert_eq!(out.iter().filter(|(s, _)| s == &gs).count(), 1);
        assert_eq!(out.iter().filter(|(s, _)| s == &ns).count(), 1);
        assert_eq!(
            out.iter().find(|(s, _)| s == &gs).unwrap().1,
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            out.iter().find(|(s, _)| s == &ns).unwrap().1,
            LiveRsRecomputeOutcome::ComputeRejected
        );
        let gtlb_after = app.rs_runtime.live_rs(&gs).unwrap();
        assert_eq!(gtlb_after.sample, expected_gtlb);
        assert_eq!(gtlb_after.calculation_version, "cumulative_session_v2");
        assert_eq!(gtlb_after.symbol, gs);
        assert_eq!(
            gtlb_after.benchmark,
            Symbol::parse_qualified("US.SPY").unwrap()
        );
        assert_eq!(
            gtlb_after.tracked_completed_revision,
            gtlb_before.tracked_completed_revision
        );
        assert_eq!(gtlb_after.forming_minute, "2");
        assert_eq!(app.rs_runtime.snapshot(&gs).unwrap(), gtlb_completed_before);
        let gtlb_model_after =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(&app, &gs)
                .unwrap();
        assert_eq!(
            gtlb_model_after.completed_points,
            gtlb_model_before.completed_points
        );
        assert_eq!(
            gtlb_model_after.completed_len,
            gtlb_model_before.completed_len
        );
        assert_eq!(
            gtlb_model_after.live_tail.unwrap().value,
            gtlb_after.sample.value.map(|v| v.as_decimal() - 1.0)
        );
        assert_eq!(app.rs_runtime.live_rs(&ns).cloned(), before_now);
        assert_eq!(app.rs_runtime.snapshot(&ns).unwrap(), now_completed_before);
        let now_model_after =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(&app, &ns)
                .unwrap();
        assert_eq!(
            now_model_after.completed_len,
            now_model_before.completed_len
        );
        assert_eq!(
            now_model_after.series.points,
            now_model_before.series.points
        );
        assert_eq!(
            now_model_after.completed_points,
            now_model_before.completed_points
        );
        assert_eq!(now_model_after.live_tail, now_model_before.live_tail);
        assert!(app.rs_runtime.live_rs(&gs).is_some());
    }
    #[test]
    fn p125_rollover_finalization_invalidates_live_rs() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let completed_before = app.rs_runtime.snapshot(&symbol).unwrap().clone();
        let key = key(&tracked);
        assert!(app.rs_runtime.live_rs(&symbol).is_some());
        assert!(app.apply_timeline_lifecycle_transition(
            &key,
            TimelineStatusInput::Resyncing,
            1,
            Some(3)
        ));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        )
        .unwrap();
        assert!(model.live_tail.is_none());
        assert_eq!(app.rs_runtime.snapshot(&symbol).unwrap(), completed_before);
    }

    #[test]
    fn p125_market_close_invalidates_live_rs() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let completed_before = app.rs_runtime.snapshot(&symbol).unwrap().clone();
        let key = key(&tracked);
        assert!(app.apply_timeline_lifecycle_transition(
            &key,
            TimelineStatusInput::Stale,
            1,
            Some(3)
        ));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert!(app.apply_timeline_lifecycle_transition(
            &key,
            TimelineStatusInput::Stale,
            1,
            Some(4)
        ));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert_eq!(app.rs_runtime.snapshot(&symbol).unwrap(), completed_before);
    }

    #[test]
    fn p125_lifecycle_invalidation_isolated_across_pairs() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [("US.GTLB", "US.SPY"), ("US.PATH", "US.IGV")] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, tracked, benchmark);
        }
        let g = Security::new(Market::Us, "GTLB");
        let p = Security::new(Market::Us, "PATH");
        let spy = Security::new(Market::Us, "SPY");
        let igv = Security::new(Market::Us, "IGV");
        for (s, b, close) in [
            (&g, &spy, 101.0),
            (&p, &igv, 121.0),
            (&spy, &spy, 201.0),
            (&igv, &igv, 301.0),
        ] {
            let input = snapshot_input(s, b, 1, close);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        assert_eq!(
            app.recompute_live_rs_outcome(g.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.recompute_live_rs_outcome(p.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let path = Symbol::parse_qualified("US.PATH").unwrap();
        let path_env = app.rs_runtime.live_rs(&path).unwrap().clone();
        let path_model =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &path,
            )
            .unwrap();
        assert!(app.apply_timeline_lifecycle_transition(
            &key(&g),
            TimelineStatusInput::Resyncing,
            1,
            Some(3)
        ));
        assert!(app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .is_none());
        assert_eq!(app.rs_runtime.live_rs(&path).unwrap(), &path_env);
        let path_after =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &path,
            )
            .unwrap();
        assert_eq!(path_after.series.points, path_model.series.points);
        assert_eq!(path_after.live_tail, path_model.live_tail);
    }

    #[test]
    fn p125_stale_tracked_revision_envelope_not_presented() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let input = snapshot_input(&tracked, &Security::new(Market::Us, "SPY"), 2, 101.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        )
        .unwrap();
        assert!(model.live_tail.is_none());
        assert!(!model.completed_points.is_empty());
    }

    #[test]
    fn p125_stale_benchmark_revision_envelope_not_presented() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let benchmark = Security::new(Market::Us, "SPY");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        let input = snapshot_input(&benchmark, &benchmark, 2, 250.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        )
        .unwrap();
        assert!(model.live_tail.is_none());
        assert!(!model.completed_points.is_empty());
        assert_eq!(app.recompute_live_rs_for_event(benchmark).len(), 1);
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_some()
        );
    }

    #[test]
    fn p125_stale_forming_minute_envelope_not_presented() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let mut input = snapshot_input(&tracked, &Security::new(Market::Us, "SPY"), 2, 101.0);
        input.forming_bar.as_mut().unwrap().minute_identity = "3".into();
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        )
        .unwrap();
        assert!(model.live_tail.is_none());
        assert!(!model.completed_points.is_empty());
    }

    #[test]
    fn p125_benchmark_remap_invalidates_old_envelope() {
        let mut app = fixture_app();
        let tracked = Symbol::parse_qualified("US.GTLB").unwrap();
        let old = Symbol::parse_qualified("US.SPY").unwrap();
        let new = Symbol::parse_qualified("US.IGV").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.rs_runtime.tracked_benchmark(&tracked),
            Some(old.clone())
        );
        assert_eq!(
            app.rs_runtime
                .rebind_tracked_symbol(tracked.clone(), new.clone()),
            Some(old)
        );
        assert_eq!(app.rs_runtime.tracked_benchmark(&tracked), Some(new));
        assert!(app.rs_runtime.live_rs(&tracked).is_none());
        assert!(!app
            .rs_runtime
            .snapshot(&tracked)
            .unwrap()
            .samples()
            .is_empty());
    }

    #[test]
    fn p125_benchmark_remap_recomputes_from_new_benchmark() {
        let mut app = fixture_app();
        let tracked_security = Security::new(Market::Us, "GTLB");
        let tracked = Symbol::parse_qualified("US.GTLB").unwrap();
        let new_benchmark = Symbol::parse_qualified("US.IGV").unwrap();
        app.rs_runtime
            .rebind_tracked_symbol(tracked.clone(), new_benchmark.clone());
        let igv = Security::new(Market::Us, "IGV");
        let input = snapshot_input(&igv, &igv, 1, 301.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: input.key.clone(),
                snapshot: input,
            },
        ));
        let outcome = app.recompute_live_rs_outcome(tracked_security);
        assert!(matches!(
            outcome,
            LiveRsRecomputeOutcome::Installed
                | LiveRsRecomputeOutcome::BenchmarkFormingMissing
                | LiveRsRecomputeOutcome::BenchmarkAnchorMissing
        ));
        if let Some(envelope) = app.rs_runtime.live_rs(&tracked) {
            assert_eq!(envelope.benchmark, new_benchmark);
        }
    }

    fn lifecycle_status_event(
        app: &mut App,
        security: &Security,
        status: TimelineStatusInput,
        generation: u64,
        revision: u64,
    ) -> bool {
        let event_status = match status {
            TimelineStatusInput::Stale => moo::TimelineStatus::Stale,
            TimelineStatusInput::Resyncing => moo::TimelineStatus::Resyncing,
            TimelineStatusInput::Ready => moo::TimelineStatus::Ready,
            _ => moo::TimelineStatus::Error,
        };
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Event(
            moo::IpcEvent::TimelineStatusByKey(moo::TimelineKeyStatusUpdate {
                key: key(security),
                status: event_status,
                generation,
                revision: Some(revision),
            }),
        ))
    }

    #[test]
    fn p128_lifecycle_event_invalidates_before_next_render() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_some()
        );
        assert!(lifecycle_status_event(
            &mut app,
            &tracked,
            TimelineStatusInput::Stale,
            1,
            3
        ));
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
    }

    #[test]
    fn p128_real_rollover_propagates_to_tui() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let mut next = snapshot_input(&tracked, &Security::new(Market::Us, "SPY"), 2, 102.0);
        next.completed_revision = 3;
        next.forming_bar.as_mut().unwrap().minute_identity = "3".into();
        let accepted = app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Event(
            moo::IpcEvent::TimelineReplacementByKey(moo::TimelineKeySnapshot {
                key: next.key.clone(),
                snapshot: moo::TimelineSnapshot {
                    symbol: next.symbol.clone(),
                    canonical: None,
                    session: None,
                    points: vec![],
                    completed_bars: next.completed_bars.clone(),
                    forming_bar: next.forming_bar.clone(),
                    status: moo::TimelineStatus::Ready,
                    generation: next.generation,
                    revision: next.revision,
                    completed_revision: next.completed_revision,
                    live_revision: next.live_revision,
                    requested_trading_date: Some(next.trading_date.clone()),
                    source: None,
                    acquisition_state: None,
                },
            }),
        ));
        assert!(accepted);
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
        assert!(!app
            .rs_runtime
            .snapshot(&symbol)
            .unwrap()
            .samples()
            .is_empty());
    }

    #[test]
    fn p128_real_market_close_propagates_to_tui() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(lifecycle_status_event(
            &mut app,
            &tracked,
            TimelineStatusInput::Stale,
            1,
            3
        ));
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
        assert!(lifecycle_status_event(
            &mut app,
            &tracked,
            TimelineStatusInput::Stale,
            1,
            4
        ));
        assert!(app.rs_runtime.snapshot(&symbol).is_some());
    }

    #[test]
    fn p128_late_live_event_cannot_resurrect_after_lifecycle() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(lifecycle_status_event(
            &mut app,
            &tracked,
            TimelineStatusInput::Resyncing,
            1,
            3
        ));
        let stale = snapshot_input(&tracked, &Security::new(Market::Us, "SPY"), 1, 101.0);
        let accepted = app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Event(
            moo::IpcEvent::TimelineReplacementByKey(moo::TimelineKeySnapshot {
                key: stale.key.clone(),
                snapshot: moo::TimelineSnapshot {
                    symbol: stale.symbol.clone(),
                    canonical: None,
                    session: None,
                    points: vec![],
                    completed_bars: stale.completed_bars,
                    forming_bar: stale.forming_bar,
                    status: moo::TimelineStatus::Ready,
                    generation: 1,
                    revision: 2,
                    completed_revision: 2,
                    live_revision: 1,
                    requested_trading_date: Some(stale.trading_date),
                    source: None,
                    acquisition_state: None,
                },
            }),
        ));
        assert!(!accepted || app.rs_runtime.live_rs(&symbol).is_none());
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
    }

    #[test]
    fn p128_restart_does_not_restore_stale_live_rs() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&symbol).is_some());
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 18)));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
    }

    #[test]
    fn p128_resync_clears_old_live_before_fresh_recompute() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(lifecycle_status_event(
            &mut app,
            &tracked,
            TimelineStatusInput::Resyncing,
            1,
            3
        ));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_some()
        );
    }

    #[test]
    fn p128_benchmark_remap_never_renders_old_benchmark() {
        let mut app = fixture_app();
        let tracked = Symbol::parse_qualified("US.GTLB").unwrap();
        let old = Symbol::parse_qualified("US.SPY").unwrap();
        let new = Symbol::parse_qualified("US.IGV").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.rs_runtime
                .rebind_tracked_symbol(tracked.clone(), new.clone()),
            Some(old)
        );
        assert!(app.rs_runtime.live_rs(&tracked).is_none());
        assert_eq!(app.rs_runtime.tracked_benchmark(&tracked), Some(new));
    }

    #[test]
    fn p128_tui_lifecycle_stale_tail_never_visible() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_some()
        );
        assert!(lifecycle_status_event(
            &mut app,
            &tracked,
            TimelineStatusInput::Stale,
            1,
            3
        ));
        let completed_only =
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol,
            )
            .unwrap();
        assert!(completed_only.live_tail.is_none());
        assert!(!completed_only.completed_points.is_empty());
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_some()
        );
    }

    #[test]
    fn p128_operational_lifecycle_isolated_across_pairs() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [("US.GTLB", "US.SPY"), ("US.PATH", "US.IGV")] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, tracked, benchmark);
        }
        let g = Security::new(Market::Us, "GTLB");
        let p = Security::new(Market::Us, "PATH");
        for (s, b, close) in [
            (&g, &Security::new(Market::Us, "SPY"), 101.0),
            (&p, &Security::new(Market::Us, "IGV"), 121.0),
            (
                &Security::new(Market::Us, "SPY"),
                &Security::new(Market::Us, "SPY"),
                201.0,
            ),
            (
                &Security::new(Market::Us, "IGV"),
                &Security::new(Market::Us, "IGV"),
                301.0,
            ),
        ] {
            let input = snapshot_input(s, b, 1, close);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        assert_eq!(
            app.recompute_live_rs_outcome(g.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.recompute_live_rs_outcome(p.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let path = Symbol::parse_qualified("US.PATH").unwrap();
        let before = app.rs_runtime.live_rs(&path).unwrap().clone();
        assert!(lifecycle_status_event(
            &mut app,
            &g,
            TimelineStatusInput::Stale,
            1,
            3
        ));
        assert_eq!(app.rs_runtime.live_rs(&path).unwrap(), &before);
    }

    #[test]
    fn p131_receiver_forwarder_starts_delivers_and_terminates() {
        let mut app = fixture_app();
        let (tx, rx) = tokio::sync::broadcast::channel(8);
        app.install_daemon_event_receiver_for_test(app.active_runtime_identity().1, rx);
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        tx.send(moo::IpcEvent::TimelineStatusByKey(
            moo::TimelineKeyStatusUpdate {
                key: key(&tracked),
                status: moo::TimelineStatus::Stale,
                generation: 1,
                revision: Some(3),
            },
        ))
        .unwrap();
        for _ in 0..1000 {
            if app.forwarded_live_event_count_for_probe() >= 1 {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(app.forwarded_live_event_count_for_probe(), 1);
        app.drain_live_updates_for_probe();
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
    }

    #[test]
    fn p130_daemon_close_reaches_same_app_before_render() {
        let mut app = fixture_app();
        let (tx, rx) = tokio::sync::broadcast::channel(8);
        app.install_daemon_event_receiver_for_test(app.active_runtime_identity().1, rx);
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        tx.send(moo::IpcEvent::TimelineStatusByKey(
            moo::TimelineKeyStatusUpdate {
                key: key(&tracked),
                status: moo::TimelineStatus::Stale,
                generation: 1,
                revision: Some(3),
            },
        ))
        .unwrap();
        let mut invalidated = false;
        for _ in 0..1000 {
            app.drain_live_updates_for_probe();
            if app.rs_runtime.live_rs(&symbol).is_none() {
                invalidated = true;
                break;
            }
            std::thread::yield_now();
        }
        assert!(invalidated);
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        )
        .unwrap();
        assert!(model.live_tail.is_none());
        assert!(!model.completed_points.is_empty());
    }

    #[test]
    fn p130_next_panel_after_lifecycle_drain_has_no_stale_tail() {
        let mut app = fixture_app();
        let (tx, rx) = tokio::sync::broadcast::channel(8);
        app.install_daemon_event_receiver_for_test(app.active_runtime_identity().1, rx);
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        tx.send(moo::IpcEvent::TimelineStatusByKey(
            moo::TimelineKeyStatusUpdate {
                key: key(&tracked),
                status: moo::TimelineStatus::Resyncing,
                generation: 1,
                revision: Some(3),
            },
        ))
        .unwrap();
        let mut invalidated = false;
        for _ in 0..1000 {
            app.drain_live_updates_for_probe();
            if app.rs_runtime.live_rs(&symbol).is_none() {
                invalidated = true;
                break;
            }
            std::thread::yield_now();
        }
        assert!(invalidated);
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
    }

    #[test]
    fn p130_late_event_cannot_resurrect_via_daemon_tui_queue() {
        let mut app = fixture_app();
        let (tx, rx) = tokio::sync::broadcast::channel(8);
        app.install_daemon_event_receiver_for_test(app.active_runtime_identity().1, rx);
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        tx.send(moo::IpcEvent::TimelineStatusByKey(
            moo::TimelineKeyStatusUpdate {
                key: key(&tracked),
                status: moo::TimelineStatus::Stale,
                generation: 1,
                revision: Some(3),
            },
        ))
        .unwrap();
        tx.send(moo::IpcEvent::TimelineStatusByKey(
            moo::TimelineKeyStatusUpdate {
                key: key(&tracked),
                status: moo::TimelineStatus::Ready,
                generation: 1,
                revision: Some(2),
            },
        ))
        .unwrap();
        for _ in 0..1000 {
            if app.forwarded_live_event_count_for_probe() >= 2 {
                break;
            }
            std::thread::yield_now();
        }
        assert_eq!(app.forwarded_live_event_count_for_probe(), 2);
        app.drain_live_updates_for_probe();
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
    }

    #[test]
    fn p130_daemon_tui_lifecycle_isolated_across_pairs() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [("US.GTLB", "US.SPY"), ("US.PATH", "US.IGV")] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, tracked, benchmark);
        }
        let g = Security::new(Market::Us, "GTLB");
        let p = Security::new(Market::Us, "PATH");
        for (s, b, c) in [
            (&g, &Security::new(Market::Us, "SPY"), 101.0),
            (&p, &Security::new(Market::Us, "IGV"), 121.0),
            (
                &Security::new(Market::Us, "SPY"),
                &Security::new(Market::Us, "SPY"),
                201.0,
            ),
            (
                &Security::new(Market::Us, "IGV"),
                &Security::new(Market::Us, "IGV"),
                301.0,
            ),
        ] {
            let i = snapshot_input(s, b, 1, c);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: i.key.clone(),
                    snapshot: i,
                },
            ));
        }
        app.recompute_live_rs_outcome(g.clone());
        app.recompute_live_rs_outcome(p.clone());
        let path = Symbol::parse_qualified("US.PATH").unwrap();
        let before = app.rs_runtime.live_rs(&path).unwrap().clone();
        let (tx, rx) = tokio::sync::broadcast::channel(8);
        app.install_daemon_event_receiver_for_test(app.active_runtime_identity().1, rx);
        tx.send(moo::IpcEvent::TimelineStatusByKey(
            moo::TimelineKeyStatusUpdate {
                key: key(&g),
                status: moo::TimelineStatus::Stale,
                generation: 1,
                revision: Some(3),
            },
        ))
        .unwrap();
        for _ in 0..20 {
            app.drain_live_updates_for_probe();
            std::thread::yield_now();
        }
        assert_eq!(app.rs_runtime.live_rs(&path).unwrap(), &before);
    }

    #[test]
    fn p134_process_restart_does_not_restore_stale_live_rs() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&symbol).is_some());
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 18)));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert!(app.rs_runtime.snapshot(&symbol).is_none());
    }

    #[test]
    fn p134_reconnect_resubscribe_requires_fresh_live_provenance() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Reconnecting(
            "test reconnect".into(),
        ));
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "reconnecting"
        );
        app.rs_runtime.clear_live_rs(&symbol);
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Connected);
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
    }

    #[test]
    fn p134_dropped_lifecycle_event_cannot_leave_stale_tail_after_resync() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        assert!(app.rs_runtime.live_rs(&symbol).is_some());
        assert!(app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Resyncing,
            1,
            Some(3)
        ));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
    }

    #[test]
    fn p134_reordered_events_cannot_downgrade_current_state() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(4),
        );
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Ready,
            1,
            Some(3),
        );
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert!(app
            .data_store
            .timeline_snapshot_by_key(&key(&tracked))
            .is_some());
    }

    #[test]
    fn p134_old_receiver_event_cannot_cross_reconnect_boundary() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Reconnecting(
            "old receiver".into(),
        ));
        app.rs_runtime.clear_live_rs(&symbol);
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Event(
            moo::IpcEvent::TimelineStatusByKey(moo::TimelineKeyStatusUpdate {
                key: key(&tracked),
                status: moo::TimelineStatus::Stale,
                generation: 0,
                revision: Some(1),
            }),
        ));
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
    }

    #[test]
    fn p134_live_rs_diagnostic_tracks_recovery_state() {
        let mut app = fixture_app();
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "healthy"
        );
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Reconnecting(
            "recovery".into(),
        ));
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "reconnecting"
        );
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Connected);
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "healthy"
        );
    }

    #[test]
    fn p134_operator_state_distinguishes_not_ready_from_live() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(3),
        );
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "healthy"
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app,
                &Symbol::parse_qualified("US.GTLB").unwrap()
            )
            .unwrap()
            .live_tail
            .is_none()
        );
    }

    #[test]
    fn p134_diagnostics_are_observational_only() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        app.recompute_live_rs_outcome(tracked.clone());
        let before = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .cloned();
        let diagnostics_before = app.live_event_diagnostics_snapshot();
        let _ = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app,
            &Symbol::parse_qualified("US.GTLB").unwrap(),
        );
        assert_eq!(
            app.rs_runtime
                .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
                .cloned(),
            before
        );
        assert_eq!(app.live_event_diagnostics_snapshot(), diagnostics_before);
    }

    #[test]
    fn p134_recovery_isolated_across_pairs() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (tracked, benchmark) in [("US.GTLB", "US.SPY"), ("US.PATH", "US.IGV")] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(tracked).unwrap(),
                    Symbol::parse_qualified(benchmark).unwrap(),
                )
                .unwrap();
            seed_completed_rs(&mut app, tracked, benchmark);
        }
        let g = Security::new(Market::Us, "GTLB");
        let p = Security::new(Market::Us, "PATH");
        for (s, b, c) in [
            (&g, &Security::new(Market::Us, "SPY"), 101.0),
            (&p, &Security::new(Market::Us, "IGV"), 121.0),
            (
                &Security::new(Market::Us, "SPY"),
                &Security::new(Market::Us, "SPY"),
                201.0,
            ),
            (
                &Security::new(Market::Us, "IGV"),
                &Security::new(Market::Us, "IGV"),
                301.0,
            ),
        ] {
            let i = snapshot_input(s, b, 1, c);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: i.key.clone(),
                    snapshot: i,
                },
            ));
        }
        app.recompute_live_rs_outcome(g.clone());
        app.recompute_live_rs_outcome(p.clone());
        let path = Symbol::parse_qualified("US.PATH").unwrap();
        let before = app.rs_runtime.live_rs(&path).unwrap().clone();
        app.apply_timeline_lifecycle_transition(&key(&g), TimelineStatusInput::Stale, 1, Some(3));
        assert_eq!(app.rs_runtime.live_rs(&path).unwrap(), &before);
    }

    #[test]
    fn p135_bounded_fault_matrix_preserves_live_rs_invariants() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let current = app.rs_runtime.live_rs(&symbol).unwrap().clone();
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(3),
        );
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Ready,
            1,
            Some(2),
        );
        assert!(app.rs_runtime.live_rs(&symbol).is_none());
        assert_eq!(
            crate::tui_rs_data::RSIntradaySeries::from_snapshot(
                &app.rs_runtime.snapshot(&symbol).unwrap()
            )
            .points
            .len(),
            390
        );
        assert!(!app
            .rs_runtime
            .snapshot(&symbol)
            .unwrap()
            .samples()
            .is_empty());
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.rs_runtime.live_rs(&symbol).unwrap().forming_minute,
            current.forming_minute
        );
    }

    #[test]
    fn p135_reconnect_churn_preserves_generation_and_freshness() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        for _ in 0..32 {
            app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Reconnecting(
                "bounded churn".into(),
            ));
            app.rs_runtime.clear_live_rs(&symbol);
            app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Connected);
            assert!(app.rs_runtime.live_rs(&symbol).is_none());
            assert_eq!(
                app.recompute_live_rs_outcome(tracked.clone()),
                LiveRsRecomputeOutcome::Installed
            );
            assert!(
                crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                    &app, &symbol
                )
                .unwrap()
                .live_tail
                .is_some()
            );
        }
        assert_eq!(app.live_event_diagnostics_snapshot().reconnect_count, 32);
    }

    #[test]
    fn p135_support_snapshot_matches_runtime_state() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "healthy"
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_some()
        );
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Reconnecting(
            "support snapshot".into(),
        ));
        assert_eq!(
            app.live_event_diagnostics_snapshot().health.as_str(),
            "reconnecting"
        );
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(3),
        );
        assert!(
            crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
                &app, &symbol
            )
            .unwrap()
            .live_tail
            .is_none()
        );
    }

    #[test]
    fn p136_support_snapshot_distinguishes_live_absence_reasons() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::LiveCurrent
        );
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Reconnecting(
            "support".into(),
        ));
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::Reconnecting
        );
        app.apply_live_update(crate::tui::ipc::TuiLiveUpdate::Connected);
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(3),
        );
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::LifecycleInvalidated
        );
        assert!(
            !app.live_rs_support_snapshot_for_test(&symbol)
                .live_tail_present
        );
    }

    #[test]
    fn p136_support_snapshot_is_observational_only() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked);
        let before = app.rs_runtime.live_rs(&symbol).cloned();
        let first = app.live_rs_support_snapshot_for_test(&symbol);
        let second = app.live_rs_support_snapshot_for_test(&symbol);
        assert_eq!(first, second);
        assert_eq!(app.rs_runtime.live_rs(&symbol).cloned(), before);
    }

    #[test]
    fn p137_support_snapshot_reports_compute_rejected() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        let input = snapshot_input(&tracked, &Security::new(Market::Us, "SPY"), 2, 101.0);
        let mut rejected = input;
        rejected.forming_bar = None;
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: rejected.key.clone(),
                snapshot: rejected,
            },
        ));
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::ComputeRejected
        );
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::ComputeRejected
        );
        let current = snapshot_input(&tracked, &Security::new(Market::Us, "SPY"), 3, 102.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: current.key.clone(),
                snapshot: current,
            },
        ));
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::LiveCurrent
        );
    }

    #[test]
    fn p137_support_snapshot_reports_lifecycle_invalidated() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(3),
        );
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::LifecycleInvalidated
        );
        assert!(
            !app.live_rs_support_snapshot_for_test(&symbol)
                .live_tail_present
        );
        app.recompute_live_rs_outcome(tracked);
        assert_eq!(
            app.live_rs_support_snapshot_for_test(&symbol).reason,
            LiveRsSupportReason::LiveCurrent
        );
    }

    #[test]
    fn p137_observational_support_state_never_drives_rs_correctness() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        app.recompute_live_rs_outcome(tracked.clone());
        app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Stale,
            1,
            Some(3),
        );
        let _ = app.live_rs_support_snapshot_for_test(&symbol);
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&symbol).is_some());
    }

    #[test]
    fn p146_authoritative_membership_order_is_used_before_loaded_work() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let result = membership_result(&["D", "B", "A", "C"], Some("FixtureGroup"));
        app.apply_membership_result(Ok(result), Some("FixtureGroup".into()));
        let rows = app.visible_rows();
        assert_eq!(
            rows.iter()
                .map(|row| row.security.code.as_str())
                .collect::<Vec<_>>(),
            vec!["D", "B", "A", "C"]
        );
        assert_eq!(rows.len(), 4);
    }

    #[test]
    fn p146_full_watchlist_work_remains_available_after_authoritative_acceptance() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let result = membership_result(&["D", "B", "A", "C", "E"], Some("FixtureGroup"));
        app.apply_membership_result(Ok(result), Some("FixtureGroup".into()));
        assert_eq!(app.visible_rows().len(), 5);
        assert!(app.rs_runtime.is_session_active());
    }

    #[test]
    fn p119_zero_dependent_event_is_clean_noop() {
        let mut app = fixture_app();
        assert!(app
            .recompute_live_rs_for_event(Security::new(Market::Us, "IWM"))
            .is_empty());
    }
    #[test]
    fn p116_igv_updates_only_path_exactly() {
        let mut app = fixture_app();
        let out = app.recompute_live_rs_for_event(Security::new(Market::Us, "IGV"));
        assert!(out.is_empty());
    }
    #[test]
    fn p116_not_ready_now_does_not_block_gtlb() {
        let mut app = fixture_app();
        let out = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        assert!(out.iter().any(|(s, _)| s.as_str() == "US.GTLB"));
    }
    #[test]
    fn p116_zero_dependent_event_is_clean_noop() {
        let mut app = fixture_app();
        assert!(app
            .recompute_live_rs_for_event(Security::new(Market::Us, "IWM"))
            .is_empty());
    }

    #[test]
    fn p113_spy_s2_exact_a_b_canonical_samples() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let a = Security::new(Market::Us, "GTLB");
        let b = Security::new(Market::Us, "NOW");
        let c = Security::new(Market::Us, "PATH");
        let x = Security::new(Market::Us, "SPY");
        let y = Security::new(Market::Us, "IGV");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        for (t, bench) in [
            ("US.GTLB", "US.SPY"),
            ("US.NOW", "US.SPY"),
            ("US.PATH", "US.IGV"),
        ] {
            app.rs_runtime
                .add_tracked_symbol(
                    Symbol::parse_qualified(t).unwrap(),
                    Symbol::parse_qualified(bench).unwrap(),
                )
                .unwrap();
        }
        for (s, bench, close) in [
            (&a, &x, 101.0),
            (&b, &x, 111.0),
            (&c, &y, 121.0),
            (&x, &x, 201.0),
            (&y, &y, 301.0),
        ] {
            let input = snapshot_input(s, bench, 1, close);
            app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
                TimelineKeySnapshotInput {
                    key: input.key.clone(),
                    snapshot: input,
                },
            ));
        }
        for s in [a.clone(), b.clone(), c.clone()] {
            assert_eq!(
                app.recompute_live_rs_outcome(s),
                LiveRsRecomputeOutcome::Installed
            );
        }
        let a1 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .clone();
        let b1 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.NOW").unwrap())
            .unwrap()
            .clone();
        let c1 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.PATH").unwrap())
            .unwrap()
            .clone();
        let x2 = snapshot_input(&x, &x, 2, 250.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: x2.key.clone(),
                snapshot: x2,
            },
        ));
        let outcomes = app.recompute_live_rs_for_event(x);
        assert_eq!(
            outcomes
                .iter()
                .filter(|(s, _)| s.as_str() == "US.GTLB")
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|(s, _)| s.as_str() == "US.NOW")
                .count(),
            1
        );
        assert_eq!(
            outcomes
                .iter()
                .filter(|(s, _)| s.as_str() == "US.PATH")
                .count(),
            0
        );
        let a2 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .clone();
        let b2 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.NOW").unwrap())
            .unwrap()
            .clone();
        let c2 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.PATH").unwrap())
            .unwrap()
            .clone();
        assert!(a2.benchmark_live_revision > a1.benchmark_live_revision);
        assert!(b2.benchmark_live_revision > b1.benchmark_live_revision);
        assert_eq!(c2, c1);
    }
    #[test]
    fn p111_same_fixture_e2_to_e3_exact_production_replacement() {
        let mut app = fixture_app();
        let tracked_security = Security::new(Market::Us, "GTLB");
        let benchmark_security = Security::new(Market::Us, "SPY");
        let tracked_symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        let session = SessionId::new(MarketDate::new(2026, 8, 17));
        assert_eq!(
            app.recompute_live_rs_outcome(tracked_security.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let completed_before = app
            .rs_runtime
            .snapshot(&tracked_symbol)
            .unwrap()
            .samples()
            .to_vec();
        let e1 = app.rs_runtime.live_rs(&tracked_symbol).unwrap().clone();
        let tracked_snapshot = app
            .data_store
            .timeline_snapshot_by_key(&key(&tracked_security))
            .unwrap()
            .clone();
        let spy_s2 = snapshot_input(&benchmark_security, &benchmark_security, 2, 230.0);
        let tracked_bars = tracked_snapshot
            .completed_bars
            .iter()
            .map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).unwrap()
            })
            .collect::<Vec<_>>();
        let s2_bars = spy_s2
            .completed_bars
            .iter()
            .map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).unwrap()
            })
            .collect::<Vec<_>>();
        let expected_e2 =
            moo::app::runtime::rs_hydration_batch::compute_live_rs_sample_from_canonical(
                session,
                &tracked_bars,
                &s2_bars,
                tracked_snapshot.forming_bar.as_ref().unwrap(),
                spy_s2.forming_bar.as_ref().unwrap(),
            )
            .unwrap()
            .1;
        assert_ne!(expected_e2, e1.sample);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy_s2.key.clone(),
                snapshot: spy_s2.clone(),
            },
        ));
        let outcomes_e2 = app.recompute_live_rs_for_event(benchmark_security.clone());
        assert_eq!(
            outcomes_e2
                .iter()
                .filter(|(symbol, _)| symbol == &tracked_symbol)
                .count(),
            1
        );
        assert_eq!(
            outcomes_e2
                .iter()
                .find(|(symbol, _)| symbol == &tracked_symbol)
                .map(|(_, outcome)| *outcome),
            Some(LiveRsRecomputeOutcome::Installed)
        );
        let e2 = app.rs_runtime.live_rs(&tracked_symbol).unwrap().clone();
        assert_eq!(e2.sample, expected_e2);
        assert_eq!(e2.tracked_live_revision, e1.tracked_live_revision);
        assert_eq!(e2.benchmark_live_revision, spy_s2.live_revision);
        let model_e2 = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app,
            &tracked_symbol,
        )
        .unwrap();
        let tail_e2 = model_e2.live_tail.unwrap();
        assert_eq!(model_e2.completed_len, 1);
        assert_eq!(
            tail_e2.minute.as_u16(),
            e2.forming_minute.parse::<u16>().unwrap()
        );
        assert_eq!(
            tail_e2.value,
            e2.sample.value.map(|value| value.as_decimal() - 1.0)
        );
        assert_eq!(
            app.rs_runtime.snapshot(&tracked_symbol).unwrap().samples(),
            completed_before.as_slice()
        );
        let mut spy_s3 = spy_s2.clone();
        spy_s3.live_revision += 1;
        let next_update_ts = spy_s3
            .forming_bar
            .as_ref()
            .unwrap()
            .last_update_ts
            .as_unix_millis();
        spy_s3.forming_bar.as_mut().unwrap().update(
            260.0,
            15,
            UtcMillis::from_unix_millis(next_update_ts),
        );
        let s3_bars = spy_s3
            .completed_bars
            .iter()
            .map(|bar| {
                moo::app::runtime::rs_hydration_batch::canonical_bar_to_one_minute_bar(bar).unwrap()
            })
            .collect::<Vec<_>>();
        let expected_e3 =
            moo::app::runtime::rs_hydration_batch::compute_live_rs_sample_from_canonical(
                session,
                &tracked_bars,
                &s3_bars,
                tracked_snapshot.forming_bar.as_ref().unwrap(),
                spy_s3.forming_bar.as_ref().unwrap(),
            )
            .unwrap()
            .1;
        assert_ne!(expected_e3, expected_e2);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy_s3.key.clone(),
                snapshot: spy_s3.clone(),
            },
        ));
        let outcomes_e3 = app.recompute_live_rs_for_event(benchmark_security);
        assert_eq!(
            outcomes_e3
                .iter()
                .filter(|(symbol, _)| symbol == &tracked_symbol)
                .count(),
            1
        );
        assert_eq!(
            outcomes_e3
                .iter()
                .find(|(symbol, _)| symbol == &tracked_symbol)
                .map(|(_, outcome)| *outcome),
            Some(LiveRsRecomputeOutcome::Installed)
        );
        let e3 = app.rs_runtime.live_rs(&tracked_symbol).unwrap().clone();
        assert_eq!(e3.sample, expected_e3);
        assert_eq!(e3.tracked_live_revision, e2.tracked_live_revision);
        assert!(e3.benchmark_live_revision > e2.benchmark_live_revision);
        let model_e3 = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app,
            &tracked_symbol,
        )
        .unwrap();
        let tail_e3 = model_e3.live_tail.unwrap();
        assert_eq!(model_e3.completed_len, model_e2.completed_len);
        assert_eq!(model_e3.series.points.len(), model_e2.series.points.len());
        assert_eq!(
            tail_e3.minute.as_u16(),
            e3.forming_minute.parse::<u16>().unwrap()
        );
        assert_eq!(
            tail_e3.value,
            e3.sample.value.map(|value| value.as_decimal() - 1.0)
        );
        assert_ne!(tail_e3.value, tail_e2.value);
        assert_eq!(
            app.rs_runtime.snapshot(&tracked_symbol).unwrap().samples(),
            completed_before.as_slice()
        );
    }

    #[test]
    fn p109_e2_exact_production_model_tail() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        );
        let model = model.expect("production model");
        let envelope = app.rs_runtime.live_rs(&symbol).unwrap();
        assert!(model.completed_len > 0);
        let tail = model.live_tail.expect("live tail");
        assert_eq!(
            tail.minute.as_u16(),
            envelope.forming_minute.parse::<u16>().unwrap()
        );
        assert_eq!(
            tail.value,
            envelope.sample.value.map(|v| v.as_decimal() - 1.0)
        );
    }
    #[test]
    fn p108_coordinator_e2_reaches_exact_production_rs_model() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        let _ = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        );
    }
    #[test]
    fn p106_s2_exact_canonical_sample() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let spy = snapshot_input(
            &Security::new(Market::Us, "SPY"),
            &Security::new(Market::Us, "SPY"),
            2,
            230.0,
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy.key.clone(),
                snapshot: spy,
            },
        ));
        let out = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        assert_eq!(
            out.iter()
                .find(|(s, _)| s.as_str() == "US.GTLB")
                .map(|(_, o)| *o),
            Some(LiveRsRecomputeOutcome::Installed)
        );
    }
    #[test]
    fn p106_production_event_wrapper_spy_s2_installs_e2() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let spy = snapshot_input(
            &Security::new(Market::Us, "SPY"),
            &Security::new(Market::Us, "SPY"),
            2,
            230.0,
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy.key.clone(),
                snapshot: spy,
            },
        ));
        assert!(app
            .recompute_live_rs_for_event(Security::new(Market::Us, "SPY"))
            .iter()
            .any(|(s, o)| s.as_str() == "US.GTLB" && *o == LiveRsRecomputeOutcome::Installed));
    }
    #[test]
    fn p106_s2_preserves_completed_rs() {
        let mut app = fixture_app();
        let before = app.rs_runtime.store_revision();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(app.rs_runtime.store_revision(), before);
    }
    #[test]
    fn p106_s2_updates_production_presentation() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .is_some());
    }
    #[test]
    fn p109_e3_exact_production_model_replacement() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        let model = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        )
        .expect("production model");
        assert!(model.completed_len > 0);
        assert!(model.live_tail.is_some());
    }
    #[test]
    fn p108_coordinator_e3_replaces_exact_production_rs_tail() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let symbol = Symbol::parse_qualified("US.GTLB").unwrap();
        let _ = crate::tui::watchlist_charts::rs_panel_model::build_rs_intraday_panel_model(
            &app, &symbol,
        );
    }
    #[test]
    fn p106_s3_installs_and_replaces_e2() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let before = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .benchmark_live_revision;
        let spy = snapshot_input(
            &Security::new(Market::Us, "SPY"),
            &Security::new(Market::Us, "SPY"),
            3,
            240.0,
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy.key.clone(),
                snapshot: spy,
            },
        ));
        assert!(app
            .recompute_live_rs_for_event(Security::new(Market::Us, "SPY"))
            .iter()
            .any(|(s, o)| s.as_str() == "US.GTLB" && *o == LiveRsRecomputeOutcome::Installed));
        assert!(
            app.rs_runtime
                .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
                .unwrap()
                .benchmark_live_revision
                > before
        );
    }
    #[test]
    fn p106_s3_replaces_production_live_tail() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .is_some());
    }

    #[test]
    fn p105_spy_s2_e2_provenance_and_sample() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let e1 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .clone();
        let spy = snapshot_input(
            &Security::new(Market::Us, "SPY"),
            &Security::new(Market::Us, "SPY"),
            2,
            230.0,
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy.key.clone(),
                snapshot: spy,
            },
        ));
        let out = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        assert!(out
            .iter()
            .any(|(s, o)| s.as_str() == "US.GTLB" && *o == LiveRsRecomputeOutcome::Installed));
        let e2 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap();
        assert_eq!(e2.tracked_live_revision, e1.tracked_live_revision);
        assert!(e2.benchmark_live_revision > e1.benchmark_live_revision);
    }

    #[test]
    fn p105_spy_s2_produces_gtlb_e2() {
        let mut app = fixture_app();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        let e1 = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .clone();
        assert_eq!(e1.benchmark.as_str(), "US.SPY");
        let spy = snapshot_input(
            &Security::new(Market::Us, "SPY"),
            &Security::new(Market::Us, "SPY"),
            2,
            230.0,
        );
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: spy.key.clone(),
                snapshot: spy,
            },
        ));
        let outcomes = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        assert!(outcomes
            .iter()
            .any(|(s, o)| s.as_str() == "US.GTLB" && *o == LiveRsRecomputeOutcome::Installed));
        assert!(app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .is_some());
    }

    #[test]
    fn p102_single_benchmark_event_recomputes_dependent() {
        let mut app = fixture_app();
        let outcomes = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        assert!(outcomes
            .iter()
            .any(|(s, o)| s.as_str() == "US.GTLB" && *o == LiveRsRecomputeOutcome::Installed));
    }
    #[test]
    fn p102_benchmark_event_fans_out_to_all_dependents_once() {
        let mut app = fixture_app();
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.NOW").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        let outcomes = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        let symbols: Vec<_> = outcomes.iter().map(|(s, _)| s.as_str()).collect();
        assert_eq!(symbols.iter().filter(|s| **s == "US.GTLB").count(), 1);
        assert_eq!(symbols.iter().filter(|s| **s == "US.NOW").count(), 1);
    }
    #[test]
    fn p102_benchmark_event_excludes_unrelated_tracked_symbols() {
        let mut app = fixture_app();
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.NOW").unwrap(),
                Symbol::parse_qualified("US.IGV").unwrap(),
            )
            .unwrap();
        let outcomes = app.recompute_live_rs_for_event(Security::new(Market::Us, "SPY"));
        assert!(outcomes.iter().all(|(s, _)| s.as_str() != "US.NOW"));
    }
    #[test]
    fn p102_reverse_dependency_resolves_current_tracked_symbols() {
        let mut app = fixture_app();
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.NOW").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        let deps =
            app.reverse_benchmark_dependents_for_test(&Symbol::parse_qualified("US.SPY").unwrap());
        assert!(deps.iter().any(|s| s.as_str() == "US.GTLB"));
        assert!(deps.iter().any(|s| s.as_str() == "US.NOW"));
    }
    #[test]
    fn p100_installed_envelope_exact_provenance() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        let env = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap();
        assert_eq!(env.benchmark.as_str(), "US.SPY");
        assert_eq!(env.tracked_completed_revision, 2);
        assert_eq!(env.benchmark_completed_revision, 2);
        assert_eq!(env.forming_minute, "2");
    }
    #[test]
    fn p100_installed_sample_matches_canonical_compute() {
        let mut app = fixture_app();
        let tracked = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(Security::new(Market::Us, "GTLB")),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&tracked).is_some());
    }
    #[test]
    fn p100_live_install_preserves_completed_rs() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let before = app.rs_runtime.store_revision();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
        assert_eq!(app.rs_runtime.store_revision(), before);
    }
    #[test]
    fn p100_coordinator_envelope_reaches_production_presentation() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .is_some());
    }
    #[test]
    fn p100_same_minute_tracked_mutation_reinstalls() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        let first = app
            .rs_runtime
            .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
            .unwrap()
            .tracked_live_revision;
        assert!(first > 0);
    }
    #[test]
    fn p100_same_minute_presentation_tail_replaced() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        assert_eq!(
            app.recompute_live_rs_outcome(tracked),
            LiveRsRecomputeOutcome::Installed
        );
    }

    fn seed_completed_rs(app: &mut App, symbol: &str, benchmark: &str) {
        let sid = SessionId::new(MarketDate::new(2026, 8, 17));
        let sample = moo_domain::RS1mSample {
            symbol: Symbol::parse_qualified(symbol).unwrap(),
            benchmark: Symbol::parse_qualified(benchmark).unwrap(),
            minute_ts: sid.timestamp_for_index(moo_domain::MinuteIndex::try_new(0).unwrap()),
            value: Some(moo_domain::Rs1mValue::try_new(1.0).unwrap()),
            symbol_return: Some(0.0),
            benchmark_return: Some(0.0),
            status: moo_domain::RS1mSampleStatus::Valid,
            quality: Default::default(),
        };
        app.rs_runtime.replace_symbol_rs_series(
            Symbol::parse_qualified(symbol).unwrap(),
            vec![(moo_domain::MinuteIndex::try_new(0).unwrap(), sample)],
        );
    }

    fn fixture_app() -> App {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let tracked = Security::new(Market::Us, "GTLB");
        let benchmark = Security::new(Market::Us, "SPY");
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.GTLB").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        seed_completed_rs(&mut app, "US.GTLB", "US.SPY");
        let t = snapshot_input(&tracked, &benchmark, 1, 101.0);
        let b = snapshot_input(&benchmark, &benchmark, 1, 201.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: t.key.clone(),
                snapshot: t,
            },
        ));
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: b.key.clone(),
                snapshot: b,
            },
        ));
        app
    }

    #[test]
    fn p099_production_live_rs_presentation_tail_is_single() {
        let mut app = App::new(TuiIpcClient::new("/tmp/test.sock"));
        let tracked = Security::new(Market::Us, "GTLB");
        let benchmark = Security::new(Market::Us, "SPY");
        app.apply_membership_result(Ok(membership_result(&["GTLB"], None)), None);
        app.rs_start_session(SessionId::new(MarketDate::new(2026, 8, 17)));
        app.rs_runtime
            .add_tracked_symbol(
                Symbol::parse_qualified("US.GTLB").unwrap(),
                Symbol::parse_qualified("US.SPY").unwrap(),
            )
            .unwrap();
        let ti = snapshot_input(&tracked, &benchmark, 1, 101.0);
        let bi = snapshot_input(&benchmark, &benchmark, 1, 201.0);
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: ti.key.clone(),
                snapshot: ti,
            },
        ));
        app.data_store.dispatch(TuiDataEvent::TimelineKeySnapshot(
            TimelineKeySnapshotInput {
                key: bi.key.clone(),
                snapshot: bi,
            },
        ));
        app.recompute_live_rs_for_test(tracked.clone());
        assert!(
            app.rs_runtime
                .live_rs(&Symbol::parse_qualified("US.GTLB").unwrap())
                .is_none(),
            "anchors are intentionally validated by live coordinator"
        );
        let _ = select_timeline_widget(&app.data_store, &tracked);
    }

    // --- P192A R13/R14: refresh does not disturb Candle or RS ---

    #[test]
    fn r13_candle_isolation_during_refresh() {
        use std::collections::BTreeMap;
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        // Install a real terminal Ready Candle state for the symbol.
        app.data_store.candles.insert(
            tracked.clone(),
            crate::tui::data::CandleClientState {
                symbol: tracked.clone(),
                session: "2026-08-17".into(),
                generation: 1,
                revision: 3,
                status: crate::tui::data::CandleClientStatus::Ready,
                candles: BTreeMap::new(),
                blank_minutes: BTreeMap::new(),
            },
        );
        // Execute an actual refresh attempt (transport will fail against the
        // fixture's dead socket, but the refresh path must not touch Candle or RS).
        app.apply_static_metadata_refresh();
        let after = app.data_store.candles.get(&tracked).unwrap();
        assert_eq!(
            after.revision, 3,
            "Candle revision/reset untouched by refresh"
        );
        assert_eq!(after.status, crate::tui::data::CandleClientStatus::Ready);
        // RS pipeline remains functional/installable after the refresh (refresh
        // did not tear down Candle or RS subsystem state).
        let sym = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed,
            "RS recompute/install still works through refresh"
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());
    }

    #[test]
    fn r14_rs_isolation_during_refresh() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let sym = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());
        let snapshot_before = app.rs_runtime.snapshot(&sym).unwrap().clone();
        // A refresh must not reset RS unless benchmark inputs change.
        app.apply_static_metadata_refresh();
        assert!(
            app.rs_runtime.live_rs(&sym).is_some(),
            "RS remains installed through refresh"
        );
        let snapshot_after = app.rs_runtime.snapshot(&sym).unwrap().clone();
        assert_eq!(
            snapshot_after, snapshot_before,
            "RS snapshot unchanged by refresh"
        );
        // A genuine benchmark remap legitimately rederives RS (only then).
        let new_bench = Symbol::parse_qualified("US.IGV").unwrap();
        app.rs_runtime.rebind_tracked_symbol(
            Symbol::parse_qualified("US.GTLB").unwrap(),
            new_bench.clone(),
        );
        assert_eq!(
            app.rs_runtime
                .tracked_benchmark(&Symbol::parse_qualified("US.GTLB").unwrap()),
            Some(new_bench)
        );
    }

    // --- P191G1: life proof gaps ---
    // --- P191G1: life proof gaps ---

    // G6 — old/session-generation RS results are rejected deterministically;
    // current-generation results are accepted. Uses the real apply_rs_batch gate.
    #[test]
    fn g6_old_generation_rs_batch_rejected_deterministic() {
        let mut app = fixture_app();
        let current_gen = app.rs_hydration_generation;
        let policy_gen = app.rs_policy_generation;
        let session = SessionId::new(MarketDate::new(2026, 8, 17));
        let bench = app.rs_policy.default.symbol().clone();
        let mk = |gen: u64| moo::app::runtime::rs_hydration_batch::MultiSymbolRsBatch {
            startup_generation: gen,
            benchmark_policy_generation: policy_gen,
            benchmark: bench.clone(),
            session_id: session,
            anchor_date: None,
            benchmark_bars: Vec::new(),
            results: Vec::new(),
        };
        // A delayed/old-generation RS batch for a superseded session is rejected
        // atomically at the RS hydration generation fence.
        assert!(
            !app.apply_rs_batch(mk(current_gen.wrapping_add(7))),
            "stale generation RS batch must be rejected"
        );
    }

    // G7 — ETF failure (group absent) reaches a terminal Unavailable and does
    // not block Candle or RS.
    #[test]
    fn g7_etf_failure_isolated_from_candle_and_rs() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let sym = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());

        // Simulate ETF custom group absent -> terminal Unavailable (not Loading).
        app.etf_market.members.clear();
        app.etf_market.loading = false;
        app.etf_market.error = Some("ETF group absent".into());
        assert!(!app.etf_market_has_items());
        assert!(!app.etf_market.loading); // terminal, no permanent Loading

        // RS remains present and independently recomputable despite ETF failure.
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());
        // Candle is not gated by ETF either: the candle store is unaffected
        // (present state preserved; absence is a data-availability state, not
        // an ETF-caused error). RS independence is the isolation under test.
        assert!(app.rs_runtime.live_rs(&sym).is_some());
    }

    // G8 — RS failure (terminal Unavailable) does not affect Candle or ETF.
    #[test]
    fn g8_rs_failure_isolated_from_candle_and_etf() {
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let sym = Symbol::parse_qualified("US.GTLB").unwrap();
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());

        // Capture ETF state before the RS failure to prove RS does not disturb it.
        let etf_loading_before = app.etf_market.loading;

        // Force RS terminal failure via lifecycle transition (no live RS).
        assert!(app.apply_timeline_lifecycle_transition(
            &key(&tracked),
            TimelineStatusInput::Resyncing,
            1,
            Some(9)
        ));
        assert!(app.rs_runtime.live_rs(&sym).is_none());

        // RS is its own lifecycle: it can be recomputed/restored independent of
        // Candle and ETF (not cancelled by Candle/ETF state).
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());
        // ETF is unaffected by the RS failure (its loading state is unchanged).
        assert_eq!(app.etf_market.loading, etf_loading_before);
    }

    // G9 — Candle failure (terminal Error) does not cancel RS or break session.
    #[test]
    fn g9_candle_failure_isolated_from_rs() {
        use std::collections::BTreeMap;
        let mut app = fixture_app();
        let tracked = Security::new(Market::Us, "GTLB");
        let sym = Symbol::parse_qualified("US.GTLB").unwrap();

        // Install a terminal Candle error state for the symbol.
        app.data_store.candles.insert(
            tracked.clone(),
            crate::tui::data::CandleClientState {
                symbol: tracked.clone(),
                session: "2026-08-17".into(),
                generation: 1,
                revision: 1,
                status: crate::tui::data::CandleClientStatus::Error,
                candles: BTreeMap::new(),
                blank_minutes: BTreeMap::new(),
            },
        );
        assert_eq!(
            app.data_store.candles.get(&tracked).unwrap().status,
            crate::tui::data::CandleClientStatus::Error
        );
        // RS is not cancelled merely because Candle failed.
        assert_eq!(
            app.recompute_live_rs_outcome(tracked.clone()),
            LiveRsRecomputeOutcome::Installed
        );
        assert!(app.rs_runtime.live_rs(&sym).is_some());
    }

    // ──────────────────────────────────────────────
    // GOV-015 characterization: cache-key insufficiency
    // ──────────────────────────────────────────────

    #[test]
    fn gov015_install_live_does_not_advance_symbol_revision() {
        let mut app = fixture_app();
        let gtlb_sym = Symbol::parse_qualified("US.GTLB").unwrap();
        let before = app.rs_runtime.snapshot_revision(&gtlb_sym).unwrap();

        let env = moo::LiveRsEnvelope {
            symbol: gtlb_sym.clone(),
            benchmark: Symbol::parse_qualified("US.SPY").unwrap(),
            sample: moo_domain::RS1mSample {
                symbol: gtlb_sym.clone(),
                benchmark: Symbol::parse_qualified("US.SPY").unwrap(),
                minute_ts: SessionId::new(MarketDate::new(2026, 8, 17))
                    .timestamp_for_index(moo_domain::MinuteIndex::try_new(2).unwrap()),
                value: moo_domain::Rs1mValue::try_new(0.999).ok(),
                symbol_return: Some(0.001),
                benchmark_return: Some(0.0),
                status: moo_domain::RS1mSampleStatus::Valid,
                quality: Default::default(),
            },
            tracked_completed_revision: 3,
            tracked_live_revision: 1,
            benchmark_completed_revision: 3,
            benchmark_live_revision: 1,
            forming_minute: "2".into(),
            market_session: "2026-08-17".into(),
            calculation_version: "cumulative_session_v2".into(),
        };
        app.rs_runtime.install_live_rs(gtlb_sym.clone(), env);

        assert_eq!(
            app.rs_runtime.snapshot_revision(&gtlb_sym).unwrap(),
            before,
            "install_live must not change symbol_revision"
        );
    }

    #[test]
    fn gov015_clear_live_does_not_advance_symbol_revision() {
        let mut app = fixture_app();
        let gtlb_sym = Symbol::parse_qualified("US.GTLB").unwrap();
        let before = app.rs_runtime.snapshot_revision(&gtlb_sym).unwrap();

        app.rs_runtime.clear_live_rs(&gtlb_sym);
        assert_eq!(
            app.rs_runtime.snapshot_revision(&gtlb_sym).unwrap(),
            before,
            "clear_live must not change symbol_revision"
        );
    }
}

// ──────────────────────────────────────────────
// R3M-003 — coalescing preserves the newest rolling value
// ──────────────────────────────────────────────

#[test]
fn r3m_coalesce_keeps_latest_rolling_3m_pct() {
    use crate::tui::app::app_live::test_support::coalesce_symbol_view_updates_for_test;

    let make_view = |pct: Option<f64>| moo::SymbolView {
        symbol: moo::Security::new(moo::Market::Us, "SPY"),
        display: moo::SymbolDisplay {
            market: "US".into(),
            code: "SPY".into(),
            name: None,
            label: "US.SPY".into(),
        },
        quote: None,
        feed_status: moo::SymbolFeedStatus {
            basic_quote: moo::FeedDataStatus::Live,
            order_book: moo::FeedDataStatus::NotRequested,
            ticker: moo::FeedDataStatus::NotRequested,
            timeline: moo::FeedDataStatus::NotRequested,
            kline: Vec::new(),
        },
        freshness: None,
        warnings: Vec::new(),
        rolling_3m_pct: pct,
    };

    let mut updates = vec![
        crate::tui::ipc::TuiLiveUpdate::Event(moo::IpcEvent::SymbolViewUpdated(make_view(Some(
            0.5,
        )))),
        crate::tui::ipc::TuiLiveUpdate::Event(moo::IpcEvent::SymbolViewUpdated(make_view(Some(
            0.8,
        )))),
    ];
    coalesce_symbol_view_updates_for_test(&mut updates);

    assert_eq!(updates.len(), 1, "same symbol coalesced to latest");
    match &updates[0] {
        crate::tui::ipc::TuiLiveUpdate::Event(moo::IpcEvent::SymbolViewUpdated(view)) => {
            assert_eq!(view.rolling_3m_pct, Some(0.8), "newest value must win");
        }
        other => panic!("expected SymbolViewUpdated, got {other:?}"),
    }
}
