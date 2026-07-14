use super::*;
use crate::Market;
fn s(code: &str) -> Security {
    Security::new(Market::Us, code)
}
#[test]
fn remote_state_classification_covers_failure_shapes() {
    let o = vec![s("A"), s("B"), s("C")];
    let t = vec![s("B"), s("A"), s("C")];
    assert_eq!(classify(&o, &o, &t), RemoteState::ExactOriginal);
    assert_eq!(classify(&t, &o, &t), RemoteState::ExactTarget);
    assert_eq!(classify(&[], &o, &t), RemoteState::Empty);
    assert_eq!(classify(&o[..2], &o, &t), RemoteState::PartialSubset);
    assert_eq!(
        classify(&[s("A"), s("A")], &o, &t),
        RemoteState::DuplicateOrMalformed
    );
    assert_eq!(
        classify(&[s("A"), s("B"), s("X")], &o, &t),
        RemoteState::UnexpectedMembership
    );
    assert_eq!(
        classify(&[s("C"), s("B"), s("A")], &o, &t),
        RemoteState::UnexpectedOrder
    );
}
