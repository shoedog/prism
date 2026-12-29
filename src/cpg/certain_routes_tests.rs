//! Which way a flat walk shows for a place that several ways reach.

use super::*;
use crate::ast::ParsedFile;
use crate::cpg::flow_evidence::FlowWalk;
use crate::cpg::taint_policy_tests::{files, flow, loc, var, EXACT, WEAK};
use crate::cpg::{CrossingCeiling, TaintCrossingPolicy, VarAccess};
use crate::finding_confidence::{EvidenceHop, EvidencePath};
use crate::languages::Language;

/// The way shown for `to`, as the review reads it.
fn shown(
    cpg: &CodePropertyGraph,
    from: NodeIndex,
    to: NodeIndex,
    policy: Option<&TaintCrossingPolicy<'_>>,
) -> EvidencePath {
    let source = [("a.py".to_string(), cpg.node(from).line())];
    let (_, evidence) = cpg.taint_forward_labeled_with_ledger(&source, policy, None);
    let witness = evidence.get(&loc(cpg, from), &loc(cpg, to));
    witness.expect("a reached place").path()
}

fn lines(path: &EvidencePath) -> Vec<usize> {
    let to = |hop: &EvidenceHop| match hop {
        EvidenceHop::DataFlow { to, .. } => to.line,
        EvidenceHop::Call { .. } => unreachable!(),
    };
    path.hops.iter().map(to).collect()
}

fn exact(path: &EvidencePath) -> bool {
    !path.crossed_unlabeled && !path.hops.is_empty() && path.hops.iter().all(EvidenceHop::is_exact)
}

/// `n` places on lines 1 to n and the edges between them.
fn graph(
    n: usize,
    edges: &[(usize, usize, FlowConfidence)],
) -> (CodePropertyGraph, Vec<NodeIndex>) {
    let mut cpg = CodePropertyGraph::empty();
    let at: Vec<_> = (1..=n)
        .map(|line| var(&mut cpg, "a.py", line, "x", VarAccess::Def))
        .collect();
    for &(from, to, label) in edges {
        flow(&mut cpg, at[from - 1], at[to - 1], label);
    }
    (cpg, at)
}

/// 1 -> 2 -> 3 -> 4 is certain, 1 -> 4 is not, and 5 is behind 4.
const BESIDE: [(usize, usize, FlowConfidence); 4] =
    [(1, 2, EXACT), (2, 3, EXACT), (3, 4, EXACT), (1, 4, WEAK)];

#[test]
fn a_longer_certain_way_is_shown_instead_of_a_shorter_doubtful_one() {
    let (cpg, at) = graph(4, &BESIDE);
    let path = shown(&cpg, at[0], at[3], None);
    assert!(exact(&path));
    assert_eq!(lines(&path), [2, 3, 4]);
}

/// Without constructors: of several certain ways the one with the fewest steps, although a step into the longer one is
/// seen first: 1 -> 2 leads over 3, 4 and 5 to 6; 1 -> 7 leads over 8 to 6.
#[test]
fn the_shortest_certain_way_is_shown() {
    let long = [(1, 2), (2, 3), (3, 4), (4, 5), (5, 6)];
    let short = [(1, 7), (7, 8), (8, 6)];
    let doubtful = [(1, 6, WEAK), (1, 8, WEAK)];
    for (first, second) in [(&long[..], &short[..]), (&short[..], &long[..])] {
        let exact_edges = first.iter().chain(second).map(|&(a, b)| (a, b, EXACT));
        let edges: Vec<_> = exact_edges.chain(doubtful).collect();
        let (cpg, at) = graph(8, &edges);
        let path = shown(&cpg, at[0], at[5], None);
        assert!(exact(&path));
        assert_eq!(lines(&path), [7, 8, 6]);
    }
}

#[test]
fn a_certain_way_goes_on_behind_the_place_where_the_ways_meet() {
    let (cpg, at) = graph(6, &[&BESIDE[..], &[(4, 5, EXACT), (5, 6, EXACT)]].concat());
    let path = shown(&cpg, at[0], at[5], None);
    assert!(exact(&path));
    assert_eq!(lines(&path), [2, 3, 4, 5, 6]);
}

/// Without a certain way to it a place keeps the way of the walk, also behind a place that has one.
#[test]
fn a_place_without_a_certain_way_keeps_its_own() {
    let (cpg, at) = graph(5, &[&BESIDE[..], &[(4, 5, WEAK)]].concat());
    assert_eq!(lines(&shown(&cpg, at[0], at[4], None)), [4, 5]);
    assert_eq!(lines(&shown(&cpg, at[0], at[3], None)), [2, 3, 4]);
    let (cpg, at) = graph(
        4,
        &[(1, 2, EXACT), (2, 3, WEAK), (3, 4, EXACT), (1, 4, WEAK)],
    );
    let path = shown(&cpg, at[0], at[3], None);
    assert!(!exact(&path));
    assert_eq!(lines(&path), [4]);
}

/// Two certain ways: the walk's own stays, the one with fewer steps.
#[test]
fn a_certain_way_of_the_walk_stays() {
    let (cpg, at) = graph(4, &[&BESIDE[..3], &[(1, 4, EXACT)]].concat());
    assert_eq!(lines(&shown(&cpg, at[0], at[3], None)), [4]);
}

#[test]
fn a_step_with_a_weaker_edge_beside_the_exact_one_is_not_certain() {
    let (cpg, at) = graph(4, &[&BESIDE[..], &[(3, 4, WEAK)]].concat());
    let path = shown(&cpg, at[0], at[3], None);
    assert!(!exact(&path));
    assert_eq!(lines(&path), [4]);
}

/// The way through an assignment on one line has no label and is not certain.
#[test]
fn an_assignment_is_no_certain_step() {
    let (mut cpg, at) = graph(4, &[(1, 2, EXACT), (1, 4, WEAK)]);
    let read = var(&mut cpg, "a.py", 3, "y", VarAccess::Use);
    let written = var(&mut cpg, "a.py", 3, "z", VarAccess::Def);
    flow(&mut cpg, at[1], read, EXACT);
    flow(&mut cpg, written, at[3], EXACT);
    assert_eq!(lines(&shown(&cpg, at[0], at[3], None)), [4]);
    assert!(shown(&cpg, at[0], written, None).crossed_unlabeled);
}

/// A run with context files keeps the way of the walk: whether that passes one of them decides if a
/// finding counts. Without any, a policy changes nothing.
#[test]
fn a_run_with_context_files_keeps_the_way_of_the_walk() {
    let (cpg, at) = graph(4, &BESIDE);
    let context = files(&["b.py"]);
    let policy = TaintCrossingPolicy::new(&context, CrossingCeiling::NameOnly);
    assert_eq!(lines(&shown(&cpg, at[0], at[3], Some(&policy))), [4]);
    let none = BTreeSet::new();
    let policy = TaintCrossingPolicy::new(&none, CrossingCeiling::Exact);
    let without = shown(&cpg, at[0], at[3], None);
    let with = shown(&cpg, at[0], at[3], Some(&policy));
    assert_eq!(lines(&with), lines(&without));
    assert_ne!(lines(&with), [4]);
}

/// What an earlier stage reached takes no way through constructor continuation.
#[test]
fn a_place_of_an_earlier_stage_takes_no_way_through_a_constructed_one() {
    let (cpg, at) = graph(3, &[(1, 2, EXACT), (2, 3, EXACT), (1, 3, WEAK)]);
    let finish = |constructed: &[NodeIndex]| {
        let mut routes = CertainRoutes::new(at[0]);
        routes.first(at[1], (at[0], Some(EXACT)));
        routes.first(at[2], (at[0], Some(WEAK)));
        routes.again(at[2], (at[1], Some(EXACT)));
        routes.finish(&cpg, &constructed.iter().copied().collect())
    };
    let certain = BTreeMap::from([(at[2], at[1])]);
    assert_eq!(finish(&[]), certain);
    assert_eq!(finish(&[at[1], at[2]]), certain);
    assert_eq!(finish(&[at[1]]), BTreeMap::new());
}

/// The constructor step itself is no way to a parameter that the walk reached without it.
#[test]
fn a_parameter_of_an_earlier_stage_takes_no_constructor_step() {
    let text = "class C:\n    def __init__(self, p):\n        print(p)\n\n\ndef run():\n    \
                s = input()\n    C(s)\n";
    let parsed = ParsedFile::parse("a.py", text, Language::Python).unwrap();
    let mut cpg = CodePropertyGraph::build(&BTreeMap::from([("a.py".to_string(), parsed)]));
    let def = |name: &str| {
        let at = cpg.all_defs_of("a.py", name).into_iter().next();
        cpg.var_node_for_location(&at.unwrap()).unwrap()
    };
    let (source, parameter) = (def("s"), def("p"));
    let alone = shown(&cpg, source, parameter, None);
    assert!(
        exact(&alone),
        "the control: only the constructor leads there"
    );
    flow(&mut cpg, source, parameter, WEAK);
    let both = shown(&cpg, source, parameter, None);
    assert_eq!((both.hops.len(), exact(&both)), (1, false));
}

/// Every edge of the shown way is in the graph with its label.
fn is_a_way(cpg: &CodePropertyGraph, walk: &FlowWalk, start: NodeIndex, node: NodeIndex) -> usize {
    let (mut at, mut steps) = (node, 0);
    while let Some(&from) = walk.certain.get(&at) {
        assert_eq!(cpg.admitted_data_flow_label(None, from, at), Some(EXACT));
        at = from;
        steps += 1;
        assert!(steps <= walk.reached.len(), "a way does not come back");
    }
    while at != start {
        let (from, label) = walk.parents[&at];
        assert_eq!(label, Some(EXACT));
        let mut edges = cpg.graph.edges_connecting(from, at);
        assert!(edges.any(|edge| matches!(edge.weight(), CpgEdge::DataFlow(l) if l.is_exact())));
        at = from;
        steps += 1;
    }
    steps
}

/// Over many small graphs with cycles, parallel edges and assignments, without constructors: exactly
/// the places that exact steps alone reach have a certain way, it is a way of the graph, none is
/// shorter, and nothing else changes.
#[test]
fn certain_ways_are_those_of_a_search_over_exact_steps_alone() {
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut random = |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as usize
    };
    let (mut late, mut doubtful) = (0, 0);
    for _ in 0..600 {
        let mut cpg = CodePropertyGraph::empty();
        let names = ["p", "q", "r"];
        let access = [VarAccess::Def, VarAccess::Use];
        let at: Vec<_> = (0..12)
            .map(|i| {
                var(
                    &mut cpg,
                    "a.py",
                    1 + i / 2,
                    names[i % 3],
                    access[random(2)].clone(),
                )
            })
            .collect();
        for _ in 0..22 {
            let label = [EXACT, EXACT, WEAK][random(3)];
            flow(&mut cpg, at[random(12)], at[random(12)], label);
        }
        let start = at[0];
        let walk = cpg.flow_walk(&loc(&cpg, start), None, None);
        let mut sure = BTreeMap::from([(start, 0)]);
        let mut queue = VecDeque::from([start]);
        while let Some(node) = queue.pop_front() {
            for &to in &at {
                let label = cpg.admitted_data_flow_label(None, node, to);
                if label == Some(EXACT) && !sure.contains_key(&to) {
                    sure.insert(to, sure[&node] + 1);
                    queue.push_back(to);
                }
            }
        }
        for &node in &walk.reached {
            let certain = |mut at: NodeIndex| loop {
                match walk.parents.get(&at) {
                    Some(&(from, Some(FlowConfidence::Exact))) => at = from,
                    Some(_) => break false,
                    None => break true,
                }
            };
            let (own, other) = (certain(node), walk.certain.contains_key(&node));
            assert!(!(own && other), "a certain way of the walk stays");
            // The walk itself may take the exact one of two parallel edges.
            assert!(own || !sure.contains_key(&node) || other);
            if other {
                let steps = is_a_way(&cpg, &walk, start, node);
                assert!(sure.get(&node).is_none_or(|least| steps <= *least));
            }
            late += usize::from(other);
            doubtful += usize::from(!own && !other);
        }
        assert!(sure.keys().all(|n| *n == start || walk.reached.contains(n)));
        let again = cpg.flow_walk(&loc(&cpg, start), None, None);
        assert_eq!(again.certain, walk.certain);
    }
    assert!(late > 100 && doubtful > 100, "{late} {doubtful}");
}
