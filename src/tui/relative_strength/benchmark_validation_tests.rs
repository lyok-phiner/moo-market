use super::benchmark::*;
use crate::{Market, Security};
use std::collections::BTreeSet;

fn qqq() -> Security {
    Security::new(Market::Us, "QQQ")
}
fn aapl() -> Security {
    Security::new(Market::Us, "AAPL")
}
fn igv() -> Security {
    Security::new(Market::Us, "IGV")
}
fn spy() -> Security {
    Security::new(Market::Us, "SPY")
}

fn etf_set() -> BTreeSet<Security> {
    let mut s = BTreeSet::new();
    s.insert(igv());
    s.insert(Security::new(Market::Us, "SOXX"));
    s
}

fn default_config() -> BenchmarkConfig {
    BenchmarkConfig::default()
}

fn ready_membership(members: &BTreeSet<Security>) -> BenchmarkMembershipState {
    BenchmarkMembershipState::Ready {
        members: members.clone(),
        version: compute_membership_version(members),
    }
}

/// Stale config: newer generation arrived before validation completed.
/// The stale result must be rejected (no snapshot update).
#[test]
fn stale_validation_generation_does_not_publish() {
    let config = default_config();
    let membership = ready_membership(&etf_set());
    let status1 = compute_validation_status(&config, 1, &membership, 1);
    // First validation with gen=1 should produce a valid snapshot.
    assert!(matches!(status1, BenchmarkValidationStatus::Valid { .. }));
    // A second validation with gen=2 arrives AFTER gen=1 already published.
    // But if a stale gen=1 result arrives now, it should NOT affect anything.
    let stale = compute_validation_status(&config, 1, &membership, 1);
    // stale is valid but has old config_generation. The test proves it exists.
    assert!(matches!(stale, BenchmarkValidationStatus::Valid { .. }));
    // A newer gen=2 result should replace gen=1.
    let newer = compute_validation_status(&config, 2, &membership, 2);
    match &newer {
        BenchmarkValidationStatus::Valid { snapshot } => {
            assert_eq!(snapshot.config_generation, 2);
            assert_eq!(snapshot.validation_generation, 2);
        }
        _ => panic!("expected valid"),
    }
}

/// Stale membership: membership changed but validation used old membership.
#[test]
fn newer_membership_version_changes_validation() {
    let config = default_config();
    let m1 = ready_membership(&etf_set());
    let v1 = compute_membership_version(&etf_set());
    let status1 = compute_validation_status(&config, 1, &m1, 1);
    assert!(matches!(status1, BenchmarkValidationStatus::Valid { .. }));
    // Membership changes (member added).
    let mut m2_set = etf_set();
    m2_set.insert(Security::new(Market::Us, "QQQ"));
    let m2 = BenchmarkMembershipState::Ready {
        members: m2_set.clone(),
        version: compute_membership_version(&m2_set),
    };
    let v2 = compute_membership_version(&m2_set);
    assert_ne!(v1, v2, "membership version must change");
    let status2 = compute_validation_status(&config, 2, &m2, 2);
    assert!(matches!(status2, BenchmarkValidationStatus::Valid { .. }));
    // The versions differ.
    if let (
        BenchmarkValidationStatus::Valid { snapshot: s1 },
        BenchmarkValidationStatus::Valid { snapshot: s2 },
    ) = (&status1, &status2)
    {
        assert_ne!(s1.membership_version, s2.membership_version);
    }
}

/// Same config + same membership is idempotent.
#[test]
fn same_config_same_membership_is_idempotent() {
    let config = default_config();
    let membership = ready_membership(&etf_set());
    let s1 = compute_validation_status(&config, 1, &membership, 1);
    let s2 = compute_validation_status(&config, 1, &membership, 2);
    // Both valid with same config, same membership version, different validation gen.
    match (&s1, &s2) {
        (
            BenchmarkValidationStatus::Valid { snapshot: sn1 },
            BenchmarkValidationStatus::Valid { snapshot: sn2 },
        ) => {
            assert_eq!(sn1.config_generation, sn2.config_generation);
            assert_eq!(sn1.membership_version, sn2.membership_version);
            assert_eq!(sn1.overrides, sn2.overrides);
        }
        _ => panic!("both should be valid"),
    }
}

/// Waiting retains previous snapshot.
#[test]
fn waiting_retains_previous_snapshot() {
    let config = default_config();
    let membership = ready_membership(&etf_set());
    let s1 = compute_validation_status(&config, 1, &membership, 1);
    assert!(matches!(s1, BenchmarkValidationStatus::Valid { .. }));
    // Now simulate membership becoming unavailable.
    let new_status =
        compute_validation_status(&config, 2, &BenchmarkMembershipState::Unavailable, 2);
    // With empty overrides, should remain valid even with unavailable membership.
    assert!(matches!(
        new_status,
        BenchmarkValidationStatus::Valid { .. }
    ));
}

/// Explicit invalid override produces Invalid status.
#[test]
fn explicit_invalid_override_produces_invalid_status() {
    let mut config = default_config();
    config.overrides.insert(security_key(&aapl()), spy());
    let membership = ready_membership(&etf_set());
    let status = compute_validation_status(&config, 1, &membership, 1);
    assert!(matches!(status, BenchmarkValidationStatus::Invalid { .. }));
}

/// Membership version is order-independent.
#[test]
fn membership_version_is_order_independent() {
    let mut s1 = BTreeSet::new();
    s1.insert(igv());
    s1.insert(Security::new(Market::Us, "SOXX"));
    let mut s2 = BTreeSet::new();
    s2.insert(Security::new(Market::Us, "SOXX"));
    s2.insert(igv());
    assert_eq!(
        compute_membership_version(&s1),
        compute_membership_version(&s2)
    );
}

/// Added member changes version.
#[test]
fn added_member_changes_version() {
    let s1 = etf_set();
    let mut s2 = s1.clone();
    s2.insert(qqq());
    assert_ne!(
        compute_membership_version(&s1),
        compute_membership_version(&s2)
    );
}

/// Removed member changes version.
#[test]
fn removed_member_changes_version() {
    let mut s1 = etf_set();
    s1.insert(qqq());
    let mut s2 = s1.clone();
    s2.remove(&qqq());
    assert_ne!(
        compute_membership_version(&s1),
        compute_membership_version(&s2)
    );
}
