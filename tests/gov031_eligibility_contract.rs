//! GOV-031 — shared live-eligibility predicate contract (EL1/EL2).
//!
//! These predicates live in `moo::app::runtime::rs_hydration_batch` and form
//! the GOV-011 shared eligibility contract consumed by Path B and the RS
//! panel model. Direct unit coverage is kept here (root integration tests are
//! outside the src line-count governance).

use moo::app::runtime::rs_hydration_batch::{
    live_envelope_revisions_match_current, live_pair_alignment_ok,
};
use moo::Market;
use moo::Security;
use moo_domain::{CanonicalFormingBar, UtcMillis};

fn forming(code: &str, session: &str, minute: &str) -> CanonicalFormingBar {
    CanonicalFormingBar::first(
        Security::new(Market::Us, code),
        session,
        minute,
        100.0,
        100,
        UtcMillis::from_unix_millis(0),
    )
}

#[test]
fn el1_pair_alignment_accepts_matching_and_rejects_mismatch() {
    let tracked = forming("GTLB", "2026-08-17", "10:31");
    let matching = forming("SPY", "2026-08-17", "10:31");
    assert!(live_pair_alignment_ok(&tracked, &matching));

    let other_session = forming("SPY", "2026-08-18", "10:31");
    assert!(
        !live_pair_alignment_ok(&tracked, &other_session),
        "session mismatch"
    );

    let other_minute = forming("SPY", "2026-08-17", "10:32");
    assert!(
        !live_pair_alignment_ok(&tracked, &other_minute),
        "minute mismatch"
    );
}

#[test]
fn el2_revision_echo_accepts_current_and_rejects_stale() {
    assert!(live_envelope_revisions_match_current(
        1, 2, 3, 4, // envelope
        1, 2, 3, 4, // current
    ));

    assert!(
        !live_envelope_revisions_match_current(
            1, 2, 3, 4, // envelope
            5, 2, 3, 4, // tracked completed stale
        ),
        "stale tracked completed"
    );

    assert!(
        !live_envelope_revisions_match_current(
            1, 2, 3, 4, // envelope
            1, 9, 3, 4, // tracked live stale
        ),
        "stale tracked live"
    );

    assert!(
        !live_envelope_revisions_match_current(
            1, 2, 3, 4, // envelope
            1, 2, 7, 4, // benchmark completed stale
        ),
        "stale benchmark completed"
    );

    assert!(
        !live_envelope_revisions_match_current(
            1, 2, 3, 4, // envelope
            1, 2, 3, 9, // benchmark live stale
        ),
        "stale benchmark live"
    );
}
