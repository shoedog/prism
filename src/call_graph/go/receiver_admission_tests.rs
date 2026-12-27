use super::*;
use crate::call_graph::FunctionId;
use crate::resolution::ResolutionKind;

fn method(file: &str) -> FunctionId {
    FunctionId {
        file: file.to_string(),
        name: "M".to_string(),
        start_line: 3,
        end_line: 4,
    }
}

fn hit(target: &FunctionId, confidence: ResolutionConfidence) -> ResolvedCallee<'_> {
    ResolvedCallee {
        target,
        confidence,
        kind: ResolutionKind::EmbeddedPromotion,
    }
}

#[test]
fn the_published_target_has_to_be_the_proved_declaration() {
    let proved = method("p/proved.go");
    let other = method("p/other.go");
    let selector = GoLastSelector::Method(proved.clone());
    let published =
        |after: &[ResolvedCallee<'_>]| answer_is_proved(&selector, &[], after, |_| true);
    assert!(published(&[hit(&proved, ResolutionConfidence::Exact)]));
    // Both the proof and the published receiver found one certain method, not the same one:
    // the gate publishes nothing and the call keeps its whole earlier answer.
    assert!(!published(&[hit(&other, ResolutionConfidence::Exact)]));
    assert!(!published(&[hit(&proved, ResolutionConfidence::NameOnly)]));
    assert!(!published(&[
        hit(&proved, ResolutionConfidence::Exact),
        hit(&other, ResolutionConfidence::Exact),
    ]));
    assert!(!published(&[]));
    // The method's file has to be compiled by every build of the caller.
    let exact = [hit(&proved, ResolutionConfidence::Exact)];
    assert!(!answer_is_proved(&selector, &[], &exact, |_| false));
}

#[test]
fn an_interface_keeps_every_target_of_before() {
    let one = method("p/one.go");
    let two = method("p/two.go");
    let selector = GoLastSelector::Interface;
    let before = [hit(&two, ResolutionConfidence::NameOnly)];
    let certain_one = [hit(&one, ResolutionConfidence::Exact)];
    assert!(!answer_is_proved(&selector, &before, &certain_one, |_| {
        true
    }));
    let both = [
        hit(&one, ResolutionConfidence::Exact),
        hit(&two, ResolutionConfidence::Exact),
    ];
    assert!(answer_is_proved(&selector, &before, &both, |_| true));
    assert!(!answer_is_proved(&selector, &[], &[], |_| true));
}
