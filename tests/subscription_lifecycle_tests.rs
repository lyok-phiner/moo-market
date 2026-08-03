use moo::Market;
use moo_daemon_core::subscription::{
    ExponentialBackoffRetry, FakeClock, FakeSubscriptionExecutor, RecordingSubscriptionExecutor,
    ResubscriptionPlanner, RetryDecision, RetryPolicy, RetryState, SubscriptionError,
    SubscriptionExecutor, SubscriptionOutcome, SubscriptionRegistry, SubscriptionRequest,
    SubscriptionRequestQueue, SubscriptionSnapshot, TestEventRecorder,
};

fn sec(code: &str) -> moo::Security {
    moo::Security::new(Market::Us, code)
}

#[test]
fn deterministic_execution() {
    let mut registry = SubscriptionRegistry::new();
    let mut queue = SubscriptionRequestQueue::new();
    let executor = RecordingSubscriptionExecutor::always(SubscriptionOutcome::Subscribed);

    queue.enqueue(&mut registry, sec("AAPL")).unwrap();
    queue.enqueue(&mut registry, sec("QQQ")).unwrap();

    while let Some(req) = queue.dequeue() {
        let outcome = executor.execute(&req);
        if outcome == SubscriptionOutcome::Subscribed {
            registry.activate(&req.security).unwrap();
        }
    }

    assert!(registry.is_active(&sec("AAPL")));
    assert!(registry.is_active(&sec("QQQ")));
    let snap = SubscriptionSnapshot::capture(&registry);
    assert_eq!(snap.len(), 2);
}

#[test]
fn retry_sequence() {
    let policy = ExponentialBackoffRetry::new(3, 100, 1000);
    let mut state = RetryState::new();
    let err = SubscriptionError::Transient {
        message: "timeout".into(),
        code: None,
    };

    assert!(state.record_attempt(&err, &policy).should_retry());
    assert!(state.record_attempt(&err, &policy).should_retry());
    assert!(state.record_attempt(&err, &policy).should_retry());
    assert_eq!(
        state.record_attempt(&err, &policy),
        RetryDecision::PermanentFailure
    );
}

#[test]
fn planner_execution() {
    let mut reg = SubscriptionRegistry::new();
    reg.subscribe_request(sec("AAPL")).unwrap();
    reg.activate(&sec("AAPL")).unwrap();
    let snapshot = SubscriptionSnapshot::capture(&reg);

    let mut fresh_reg = SubscriptionRegistry::new();
    let mut queue = SubscriptionRequestQueue::new();
    let planner = ResubscriptionPlanner;

    let plan = planner.plan(&snapshot, &fresh_reg);
    assert_eq!(plan.to_restore.len(), 1);
    let enqueued = planner.execute(&plan, &mut fresh_reg, &mut queue);
    assert_eq!(enqueued, 1);

    let executor = RecordingSubscriptionExecutor::always(SubscriptionOutcome::Subscribed);
    while let Some(req) = queue.dequeue() {
        let outcome = executor.execute(&req);
        if outcome == SubscriptionOutcome::Subscribed {
            fresh_reg.activate(&req.security).unwrap();
        }
    }

    assert!(fresh_reg.is_active(&sec("AAPL")));
}

#[test]
fn queue_replay() {
    let mut registry = SubscriptionRegistry::new();
    let mut queue = SubscriptionRequestQueue::new();

    let r1 = queue.enqueue(&mut registry, sec("AAPL")).unwrap();
    let r2 = queue.enqueue(&mut registry, sec("QQQ")).unwrap();

    let d1 = queue.dequeue().unwrap();
    let d2 = queue.dequeue().unwrap();
    assert_eq!(d1.id, r1.id);
    assert_eq!(d2.id, r2.id);
    assert!(queue.is_empty());

    registry.activate(&sec("AAPL")).unwrap();
    registry.activate(&sec("QQQ")).unwrap();

    assert!(queue.enqueue(&mut registry, sec("SPY")).is_ok());
    assert_eq!(queue.dequeue().unwrap().security.code, "SPY");
}

#[test]
fn duplicate_suppression() {
    let mut registry = SubscriptionRegistry::new();
    let mut queue = SubscriptionRequestQueue::new();

    assert!(queue.enqueue(&mut registry, sec("AAPL")).is_ok());
    assert!(queue.enqueue(&mut registry, sec("AAPL")).is_err());
    assert_eq!(queue.len(), 1);
}

#[test]
fn fake_clock_advance_integration() {
    let mut clock = FakeClock::new(0);
    let policy = ExponentialBackoffRetry::new(5, 1000, 30000);
    let err = SubscriptionError::RateLimited {
        message: "slow down".into(),
        wait_ms: 5000,
    };

    clock.advance(0);
    assert!(policy.decide(&err, 1).should_retry());
    clock.advance(5000);
    assert!(policy.decide(&err, 2).should_retry());
}

#[test]
fn multi_symbol_isolation_with_executor() {
    let mut registry = SubscriptionRegistry::new();
    let mut queue = SubscriptionRequestQueue::new();
    let executor = RecordingSubscriptionExecutor::new(vec![
        SubscriptionOutcome::Subscribed,
        SubscriptionOutcome::Failed,
        SubscriptionOutcome::Subscribed,
    ]);

    queue.enqueue(&mut registry, sec("AAPL")).unwrap();
    queue.enqueue(&mut registry, sec("QQQ")).unwrap();
    queue.enqueue(&mut registry, sec("SPY")).unwrap();

    while let Some(req) = queue.dequeue() {
        let outcome = executor.execute(&req);
        if outcome == SubscriptionOutcome::Subscribed {
            registry.activate(&req.security).unwrap();
        }
    }

    assert!(registry.is_active(&sec("AAPL")));
    assert!(!registry.is_active(&sec("QQQ")));
    assert!(registry.is_active(&sec("SPY")));
}

#[test]
fn test_event_recorder_integration() {
    let recorder = TestEventRecorder::new();
    let executor = FakeSubscriptionExecutor::with_recorder(recorder.clone());

    let req = SubscriptionRequest::new(sec("AAPL"));
    executor.execute(&req);
    executor.execute(&req);

    let events = recorder.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0], "execute_attempt=1");
    assert_eq!(events[1], "execute_attempt=2");

    recorder.clear();
    assert!(recorder.is_empty());
}
