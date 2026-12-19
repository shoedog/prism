//! Unit tests of `ReturnVetoes`: a hop is vetoed only when some arrival answered a mismatch and
//! no arrival answered anything else.

use super::super::trace_frames::Stacks;
use super::*;

fn hop(to: usize) -> (NodeIndex, NodeIndex) {
    (NodeIndex::new(1), NodeIndex::new(to))
}

#[test]
fn a_hop_only_ever_answered_with_a_mismatch_is_vetoed() {
    let mut vetoes = ReturnVetoes::default();
    vetoes.record(hop(2), ReturnStep::Mismatch);
    vetoes.record(hop(2), ReturnStep::Mismatch);
    assert!(vetoes.vetoes(hop(2)));
    assert_eq!(vetoes.certified(), BTreeSet::from([hop(2)]));
    assert_eq!(vetoes.mixed(), 0);
    assert!(!vetoes.vetoes(hop(3)), "a hop no arrival asked about");
}

#[test]
fn a_mismatch_and_a_matching_pop_keep_the_hop_in_either_order() {
    for steps in [
        [ReturnStep::Mismatch, ReturnStep::Next(Stacks::ROOT)],
        [ReturnStep::Next(Stacks::ROOT), ReturnStep::Mismatch],
    ] {
        let mut vetoes = ReturnVetoes::default();
        for step in steps {
            vetoes.record(hop(2), step);
        }
        assert!(!vetoes.vetoes(hop(2)), "{steps:?}");
        assert!(vetoes.certified().is_empty());
        assert_eq!(vetoes.mixed(), 1);
    }
}

#[test]
fn an_undecided_arrival_alone_keeps_the_hop() {
    let mut vetoes = ReturnVetoes::default();
    vetoes.record(hop(2), ReturnStep::Next(Stacks::UNKNOWN));
    assert!(!vetoes.vetoes(hop(2)));
    assert!(vetoes.certified().is_empty());
    assert_eq!(vetoes.mixed(), 0);
}

#[test]
fn an_empty_set_vetoes_nothing() {
    let vetoes = ReturnVetoes::default();
    assert!(vetoes.certified().is_empty());
    assert_eq!(vetoes.mixed(), 0);
    assert!(!vetoes.vetoes(hop(2)));
}

#[test]
fn hops_are_judged_one_by_one() {
    let mut vetoes = ReturnVetoes::default();
    vetoes.record(hop(2), ReturnStep::Mismatch);
    vetoes.record(hop(3), ReturnStep::Mismatch);
    vetoes.record(hop(3), ReturnStep::Next(Stacks::ROOT));
    assert_eq!(vetoes.certified(), BTreeSet::from([hop(2)]));
    assert_eq!(vetoes.mixed(), 1);
}
