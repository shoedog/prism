use petgraph::graph::NodeIndex;

use super::trace_descent_tests::occurrence;
use super::trace_proofs::{with_walk_proofs, WalkProofs};
use super::walk_proofs::{prove_version, ProofCache, ProofCtx, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::{LossReason, Relation, VarAccess};

const L07: &str = include_str!("../../tests/taint_parity/l07/a.js");
const REBIND: &str = include_str!("../../tests/taint_parity/tr2-js-rebind/a.js");

#[test]
fn l07_version_refines_an_existing_refusal() {
    let case = Case::js(L07);
    let root = occurrence(&case.cpg, 80, VarAccess::Def);
    let to = occurrence(&case.cpg, L07.find("a, b").unwrap(), VarAccess::Def);
    let off = case.walk(None, root);
    let on = case.walk(Some("v"), root);
    assert_eq!(off.frontier_by_root, on.frontier_by_root);
    assert!(!on.frontier_by_root[&root].contains(&to));
    let reasons = |trace: &super::Trace| {
        trace
            .boundary
            .iter()
            .filter(|hop| hop.to == to)
            .map(|hop| hop.reason)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        reasons(&off),
        [LossReason::AmbiguousSite],
        "{:?}",
        off.boundary
    );
    assert_eq!(
        reasons(&on),
        [LossReason::NoMatchingSite],
        "l07 refined boundary: {:?}",
        on.boundary
    );
}

#[test]
fn rebind_first_occurrence_is_proved() {
    let case = Case::js(REBIND);
    let root = occurrence(&case.cpg, 100, VarAccess::Def);
    let read = |byte| occurrence(&case.cpg, byte, VarAccess::Use);
    let first = read(REBIND.find("run(t)").unwrap() + 4);
    let last = read(REBIND.rfind("run(t)").unwrap() + 4);
    let view = case.view();
    assert_eq!(
        prove_version(&case.cpg, &view, first, root).describe(),
        ("proved", "-".to_owned(), "same_seed_version")
    );
    assert_eq!(
        prove_version(&case.cpg, &view, last, root),
        Verdict::Refused(LossReason::NoMatchingSite, "intervening_write")
    );
}

fn hop(middle: &str) -> (Case, NodeIndex, NodeIndex, NodeIndex) {
    let source = format!(
        "function g(p) {{ sink(p); }}\nfunction f(flag) {{\n  let t = acquire();\n  {middle}\n  g(t);\n}}\n"
    );
    let case = Case::js(&source);
    let root = occurrence(
        &case.cpg,
        source.find("t = acquire").unwrap(),
        VarAccess::Def,
    );
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    let to = occurrence(&case.cpg, source.find("g(p)").unwrap() + 2, VarAccess::Def);
    (case, from, to, root)
}

fn unknown_with_strict_control(middle: &str, family: &'static str) {
    let (case, from, to, root) = hop(middle);
    assert_eq!(
        prove_version(&case.cpg, &case.view(), from, root),
        Verdict::Unknown(family)
    );
    assert!(case.walk(Some("v"), from).frontier_by_root[&from].contains(&to));
    let strict = case.walk(Some("v+unknown"), from);
    assert!(!strict.frontier_by_root[&from].contains(&to));
    assert!(strict
        .boundary
        .iter()
        .any(|hop| hop.from == from && hop.to == to && hop.reason == LossReason::NoMatchingSite));
    let (control, from, to, root) = hop("");
    assert!(control.walk(Some("v+unknown"), root).frontier_by_root[&root].contains(&to));
    assert_eq!(
        prove_version(&control.cpg, &control.view(), from, root)
            .describe()
            .0,
        "proved"
    );
}

#[test]
fn conditional_write_is_unknown_and_only_strict_refuses() {
    unknown_with_strict_control("if (flag) t = 'fixed';", "conditional_write");
}

#[test]
fn loop_scope_is_unknown_and_only_strict_refuses() {
    unknown_with_strict_control("for (; flag;) t = 'fixed';", "scope_or_control");
}

#[test]
fn constant_write_kills_only_the_earlier_root() {
    let (case, from, to, root) = hop("t = 'fixed';");
    let view = case.view();
    assert_eq!(
        prove_version(&case.cpg, &view, from, root),
        Verdict::Refused(LossReason::NoMatchingSite, "intervening_write")
    );
    // Same hop and proof cache, different seed identity.
    let mut cache = ProofCache::default();
    let mut ctx = ProofCtx {
        view: Some(&view),
        label: None,
        cache: &mut cache,
    };
    let later = occurrence(
        &case.cpg,
        case.files["a.js"].source.find("t = 'fixed'").unwrap(),
        VarAccess::Def,
    );
    let proofs = WalkProofs::from_parts_real(None, None, Some("v+unknown"), false).unwrap();
    with_walk_proofs(proofs, || {
        for (seed, expected) in [
            (root, Some(LossReason::NoMatchingSite)),
            (later, None),
            (root, Some(LossReason::NoMatchingSite)),
        ] {
            assert_eq!(
                case.cpg
                    .walk_proof_verdicts(&mut ctx, Relation::CallDescent, from, to, seed),
                expected
            );
        }
    });
}

#[test]
fn a_compound_assignment_is_not_a_constant_kill() {
    unknown_with_strict_control("t += \"!\";", "kill_not_straight_line");
}

#[test]
fn a_short_circuited_assignment_is_not_a_kill() {
    unknown_with_strict_control("flag && (t = \"fixed\");", "kill_not_straight_line");
    unknown_with_strict_control("flag ? (t = \"fixed\") : 0;", "conditional_write");
}

#[test]
fn a_plain_constant_assignment_still_kills() {
    let (case, from, _to, root) = hop("t = \"fixed\";");
    assert_eq!(
        prove_version(&case.cpg, &case.view(), from, root),
        Verdict::Refused(LossReason::NoMatchingSite, "intervening_write")
    );
}

#[test]
fn a_closure_that_writes_the_name_makes_the_kill_unknown() {
    let (case, from, _to, root) = hop(
        "const saved = t;\n  const restore = () => { t = saved; };\n  t = \"fixed\";\n  restore();",
    );
    assert_eq!(
        prove_version(&case.cpg, &case.view(), from, root),
        Verdict::Unknown("kill_not_straight_line")
    );
}
