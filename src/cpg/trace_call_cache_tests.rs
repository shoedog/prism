//! One trace asks about several calls, and keeps what each of them resolves to: the certain
//! targets (`DescentGates`), the target whose result the call takes (`ReturnTargets`) and the
//! frame (`SiteFrames`). Every case asks about two calls with different answers, so an answer that
//! is given for another call fails. The expected values are written out, and a fresh cache for each
//! question must agree.

use super::trace_descent::{DescentGates, LossReason};
use super::trace_frames_tests::Case;
use super::walk_proofs::{prove_return_flow, ProofCache, Verdict};
use super::{CodePropertyGraph, FlowConfidence};
use crate::reasoning::order::AstOrderView;
use crate::repo_loader::load_repo;

const GO: &str = r#"package a

type Taker interface{ Take(string) string }

type A struct{}

func (*A) Take(pa string) string { return pa }

type B struct{}

func (B) Take(pb string) string { return pb }

func dispatched(t Taker, b B) {
	x := "x"
	y := "y"
	t.Take(x)
	b.Take(y)
}

func chain(a *A, b B) {
	v := "v"
	w := "w"
	first := a.Take(v)
	second := b.Take(first)
	third := b.Take(w)
	println(first)
	println(second)
	println(third)
}
"#;

/// Loaded as a repository: a method of a written Go type needs a package that was read.
fn go() -> Case {
    let root = tempfile::tempdir().unwrap();
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").unwrap();
    std::fs::write(root.path().join("a.go"), GO).unwrap();
    let repo = load_repo(root.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref();
    let cpg = CodePropertyGraph::build_enriched_with_scope_graph_inputs(&repo.files, None, inputs);
    let files = repo.files;
    Case { files, cpg }
}

#[test]
fn the_gate_keeps_the_targets_of_each_call() {
    let case = go();
    let hop = |argument: &str, parameter: &str, gates: &mut DescentGates| {
        let from = case.use_(GO, argument, 5);
        let to = case.def(GO, parameter, 0);
        case.cpg
            .descend_target(from, to, Some(FlowConfidence::Exact), gates)
    };
    let expected = [
        ("Take(x)", "pa string", Ok(())),
        ("Take(x)", "pb string", Ok(())),
        ("Take(y)", "pb string", Ok(())),
        ("Take(y)", "pa string", Err(LossReason::NotExact)),
    ];
    // Both orders: whichever call is asked first must not answer for the other.
    for turned in [false, true] {
        let mut rows = expected;
        if turned {
            rows.reverse();
        }
        let mut gates = DescentGates::default();
        for (argument, parameter, is) in rows {
            let asked = format!("{argument} -> {parameter}");
            assert_eq!(hop(argument, parameter, &mut gates), is, "{asked}");
            let fresh = hop(argument, parameter, &mut DescentGates::default());
            assert_eq!(fresh, is, "{asked}, alone");
        }
        // Four hops, and each of the two calls was resolved once.
        assert_eq!((gates.hops.len(), gates.targets.len()), (4, 2));
    }
}

#[test]
fn the_certificate_keeps_the_target_of_each_call() {
    let case = go();
    let view = AstOrderView::new(&case.cpg, &case.files);
    let mut proofs = ProofCache::default();
    for (result, receiver, proved) in [
        ("return pa", "first :=", true),
        ("return pb", "first :=", false),
        ("return pb", "second :=", true),
        ("return pa", "second :=", false),
        ("return pa", "third :=", false),
        ("return pb", "third :=", true),
    ] {
        let from = case.use_(GO, result, 7);
        let to = case.def(GO, receiver, 0);
        let kept = proofs.go_return_certificate(&case.cpg, &view, from, to);
        assert_eq!(kept.is_ok(), proved, "{result} -> {receiver}: {kept:?}");
        let fresh = prove_return_flow(&case.cpg, &view, from, to);
        match (kept, fresh) {
            (Ok((kept, _)), Verdict::Proved(fresh)) => assert_eq!(*kept, fresh),
            (Err(kept), Verdict::Unknown(fresh)) => assert_eq!(kept, fresh),
            other => panic!("{result} -> {receiver}: {other:?}"),
        }
    }
}

const JS: &str = r#"function f(p) {
  return p;
}
function g(q) {
  return q;
}
function chain() {
  const v = acquire();
  const w = acquire();
  const first = f(v);
  const second = g(v);
  const third = g(w);
  sink(first);
  sink(second);
  sink(third);
}
"#;

/// The value goes through two calls: in Go one after the other, in JavaScript side by side, since
/// a third crossing ends the walk there. A frame of the first call for the second one would
/// lose `second`; no frame at all would let the value out at `third`.
#[test]
fn a_walk_leaves_each_call_by_its_own_frame() {
    let go = go();
    let js = Case::js(&[("a", JS)]);
    for (case, source, root, print) in [(&go, GO, "v := ", "println("), (&js, JS, "v = ", "sink(")]
    {
        let from = case.def(source, root, 0);
        let trace = case.walk(true, true, &[from]);
        for (name, reached) in [("first", true), ("second", true), ("third", false)] {
            let read = case.use_(source, &format!("{print}{name})"), print.len());
            assert_eq!(trace.in_frontier(read), reached, "{print}: {name}");
        }
    }
}
