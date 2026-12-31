//! The passes of a walk with frames of pools (#1382): the projection cache, and the second walk of a
//! root that falls back.
use super::pool_frames::program;
use super::*;

#[test]
fn a_projection_answers_the_same_whichever_depth_asks_first() {
    use crate::cpg::go_returns::{GoVariant, ProjectionCache};
    use crate::cpg::trace_frames::FramedRun;
    use crate::cpg::trace_walk::{Hop, WalkState};
    let source = program(1, "got := x.M(s)");
    let case = go(&source);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let (from, to) = (
        case.use_(&source, "M(s)", 2),
        case.def(&source, "v string", 0),
    );
    let functions = case.cpg.call_graph.functions.values().flatten();
    let puts: Vec<_> = functions.filter(|f| f.name == "Put").cloned().collect();
    // The projection keeps one `Put`, so it does not restrict the call of `M`.
    let variant = || GoVariant {
        kept: puts[0].clone(),
        removed: puts[1..].to_vec(),
        singleton_site: None,
        cache: std::rc::Rc::new(ProjectionCache::default()),
        cfg: Default::default(),
    };
    for depths in [[0, 1], [1, 0]] {
        let variant = variant();
        assert!(!variant.restricts_descent(&case.cpg, from, to));
        let mut run = FramedRun::default();
        for depth in depths {
            let state = FramedState {
                node: from,
                depth,
                stack: Stacks::ROOT,
            };
            let next = state.advance(
                &mut run,
                &Hop {
                    cpg: &case.cpg,
                    go_variant: Some(&variant),
                    view: Some(&view),
                    from,
                    to,
                    relation: CD,
                    label: Some(FlowConfidence::Exact),
                    crossed: true,
                    pools: true,
                    storeless: &Default::default(),
                    ret: None,
                    zero_gate: &|_| true,
                },
            );
            let framed = next.stack != Stacks::UNKNOWN;
            assert_eq!(framed, depth == 0, "depth {depth} in {depths:?}");
        }
    }
}

/// `walk` as it was before #1382; the switch goes back also when `walk` panics.
pub(super) fn without_pools<T>(walk: impl FnOnce() -> T) -> T {
    use crate::cpg::trace_vetoes::NO_POOLS;
    struct Back;
    impl Drop for Back {
        fn drop(&mut self) {
            NO_POOLS.with(|off| off.set(false));
        }
    }
    let _back = Back;
    NO_POOLS.with(|off| off.set(true));
    walk()
}

/// The walk from `root` as it is, as it was before #1382, and how often `root` was walked again.
fn both(case: &Case, root: NodeIndex) -> (Trace, Trace, usize) {
    use crate::cpg::trace_vetoes::SECOND_WALKS;
    SECOND_WALKS.with(|n| n.set(0));
    let new = case.walk(true, true, &[root]);
    let again = SECOND_WALKS.with(|n| n.get());
    let old = without_pools(|| case.walk(true, true, &[root]));
    (new, old, again)
}

#[test]
fn a_root_that_falls_back_keeps_the_answer_it_had() {
    let source = include_str!("../../tests/fixtures/go_interface_returns/p13.go");
    let case = go(source);
    let root = case.def(source, "x := source", 0);
    let (new, old, again) = both(&case, root);
    assert_eq!(again, 1);
    let print = case.use_(source, "println(r)", 8);
    // `x` to `x5`, then `g(x5)` and `h(q)`: two descents and no return.
    let hops = new.witness_hops(root, print);
    let kinds: Vec<_> = hops.iter().map(|hop| hop.2).collect();
    assert_eq!(kinds.iter().filter(|&&kind| kind == CD).count(), 2);
    assert!(!kinds.contains(&RF));
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
}

#[test]
fn only_a_root_with_a_pool_frame_is_walked_again() {
    // It completes with the frame.
    let source = program(1, "got := x.M(s)");
    let case = go(&source);
    assert_eq!(both(&case, case.use_(&source, "M(s)", 2)).2, 0);
    // It falls back, but the call has one target.
    let source = include_str!("../../tests/fixtures/go_interface_returns/p13.go")
        .replace("func (B) Get(", "func (B) Got(")
        .replace("    use(B{})\n", "");
    let case = go(&source);
    let (new, old, again) = both(&case, case.def(&source, "x := source", 0));
    assert_eq!(again, 0);
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
    let print = case.use_(&source, "println(r)", 8);
    assert!(
        !new.in_frontier(print),
        "the replay of today's walk loses it"
    );
}

#[test]
fn a_root_gains_nothing_and_a_second_walk_is_the_old_one() {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/go_interface_returns"
    );
    let mut second = 0;
    for file in std::fs::read_dir(dir).unwrap() {
        let path = file.unwrap().path();
        let case = go(&std::fs::read_to_string(&path).unwrap());
        for root in case.cpg.graph.node_indices() {
            if !matches!(case.cpg.node(root), CpgNode::Variable { .. }) {
                continue;
            }
            let (new, old, again) = both(&case, root);
            assert!(
                new.frontier().is_subset(&old.frontier()),
                "{path:?} {root:?}"
            );
            if again > 0 {
                second += 1;
                assert_eq!(format!("{new:?}"), format!("{old:?}"), "{path:?} {root:?}");
            }
        }
    }
    assert_ne!(second, 0);
}

#[test]
fn what_follows_a_second_walk_uses_no_pool_frames_either() {
    // The value also goes through a map. That read is the next stage's (`trace_feeds`), and it
    // enters a pool too: the stage has to go on as main does.
    let source = include_str!("../../tests/fixtures/go_interface_returns/p13.go")
        .replace("Get(k string) string }", "Get(k string) string; Take(p map[string]string) map[string]string }")
        .replace(
            "func source()",
            "func (A) Take(p map[string]string) map[string]string { return p }\nfunc (B) Take(q map[string]string) map[string]string { return nil }\n\nfunc source()",
        )
        .replace(
            "\tprintln(a, b)\n",
            "\tprintln(a, b)\n\tm := map[string]string{}\n\tm[\"k\"] = x\n\town := s.Take(m)\n\tfar := c.Take(nil)\n\tprintln(own, far)\n",
        );
    let case = go(&source);
    let (new, old, again) = both(&case, case.def(&source, "x := source", 0));
    assert_eq!(again, 1);
    assert!(
        old.in_frontier(case.def(&source, "far :=", 0)),
        "main's false place"
    );
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
}
