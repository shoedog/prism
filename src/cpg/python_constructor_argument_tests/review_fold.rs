use super::*;
use crate::cpg::{CpgNode, Relation};

const FALLBACK: &str = include_str!("fallback.py");
const CHAIN: &str = "
class D:
    def __init__(self, q):
        print(q)
class C:
    def __init__(self, p):
        holder = (
            p + p
        )
        D(holder)
def run(t):
    C(t)
";

#[test]
fn constructor_stage_preserves_every_baseline_root_and_witness() {
    let cases = rows().into_iter().map(|row| (row.id, row.source)).chain([
        ("fallback".into(), FALLBACK.into()),
        (
            "constructor, wrapped assignment, constructor".into(),
            CHAIN.into(),
        ),
    ]);
    for (name, source) in cases {
        let files = files(&source);
        let mut cpg = CodePropertyGraph::build(&files);
        let roots: Vec<_> = cpg
            .graph
            .node_indices()
            .filter(|&node| matches!(cpg.node(node), CpgNode::Variable { .. }))
            .collect();
        let walk = |graph: &CodePropertyGraph, (mode, frames)| {
            let view = AstOrderView::new(graph, &files);
            let proofs = WalkProofs::from_parts_real(None, None, Some(frames), false).unwrap();
            with_walk_proofs(proofs, || {
                graph.taint_trace_nodes_with_mode(&roots, Some(&view), mode)
            })
        };
        let modes = [
            (ReturnFlowMode::Off, "return_flow"),
            (ReturnFlowMode::On, "off"),
            (ReturnFlowMode::On, "return_flow"),
        ];
        let enabled = modes.map(|mode| walk(&cpg, mode));
        let edges: Vec<_> = cpg
            .graph
            .edge_references()
            .filter_map(|edge| {
                cpg.constructor_argument(edge.source(), edge.target())
                    .is_some()
                    .then_some(edge.id())
            })
            .collect();
        for edge in edges.into_iter().rev() {
            cpg.graph.remove_edge(edge);
        }
        cpg.constructor_arguments = Default::default();
        for (mode, full) in modes.into_iter().zip(enabled) {
            let baseline = walk(&cpg, mode);
            assert_eq!(baseline.parents_by_root, full.parents_by_root, "{name}");
            assert_eq!(baseline.boundary, full.boundary, "{name}");
            assert!(baseline.cuts.is_subset(&full.cuts), "{name}");
            assert_eq!(baseline.ordering_warnings, full.ordering_warnings, "{name}");
            assert_eq!(baseline.warnings, full.warnings, "{name}");
            for (&key, evidence) in &baseline.data_flow_hops {
                assert_eq!(
                    format!("{evidence:?}"),
                    format!("{:?}", full.data_flow_hops[&key]),
                    "{name}"
                );
            }
            for (&root, before) in &baseline.frontier_by_root {
                let after = &full.frontier_by_root[&root];
                assert!(before.is_subset(after), "{name} {root:?}");
                for &node in before {
                    assert_eq!(
                        baseline.witness_hops(root, node),
                        full.witness_hops(root, node),
                        "{name}"
                    );
                }
                for &node in after.difference(before) {
                    assert!(full.added.constructor(root, node), "{name}");
                    assert_eq!(
                        full.witness_hops(root, node).last().unwrap().0,
                        root,
                        "{name}"
                    );
                }
            }
            if name == "fallback" || name.starts_with("constructor,") {
                let seed = cpg.all_defs_of("app.py", "t").into_iter().next().unwrap();
                let root = cpg.var_node_for_location(&seed).unwrap();
                let target_line = if name == "fallback" { 3 } else { 4 };
                let target = full.frontier_by_root[&root]
                    .iter()
                    .copied()
                    .find(|&node| cpg.node(node).line() == target_line);
                assert!(target.is_some(), "{name} {mode:?}: no line {target_line}");
                if name.starts_with("constructor,") {
                    let hops = full.witness_hops(root, target.unwrap());
                    assert_eq!(
                        hops.iter()
                            .filter(|hop| hop.2 == Relation::CallDescent)
                            .count(),
                        2
                    );
                    assert!(hops
                        .iter()
                        .any(|hop| hop.2 == Relation::AssignmentPropagation));
                }
            }
        }
    }
}

#[test]
fn projected_constructor_uses_its_base_bytes_and_ordinary_pairs_keep_their_site() {
    for projection in ["t", "t.a"] {
        for (ordinary, template) in [
            (true, "    r = c.__init__(\n        1, t, BASE[\n            C(0, 0, t)\n        ]\n    )\n"),
            (false, "    C(0, t, BASE[\n        C(0, 0, t)\n    ])\n"),
        ] {
            let header = "class C:\n    def __init__(self, flag, a, b):\n        if flag:\n            return b\n        print(a, b)\ndef run(t):\n    c = C(0, 0, 0)\n";
            let source = header.to_owned() + &template.replace("BASE", projection);
            let files = files(&source);
            let cpg = CodePropertyGraph::build(&files);
            let inner = source.find("C(0, 0, t)").unwrap();
            let incoming: Vec<_> = cpg.graph.edge_references().filter(|edge| {
                matches!(edge.weight(), CpgEdge::DataFlow(_))
                    && cpg.to_var_location(edge.source()).is_some_and(|from| from.start_byte == inner + 8)
                    && cpg.to_var_location(edge.target()).is_some_and(|to| to.function == "__init__" && to.path.base == "b" && to.kind == VarAccessKind::Def)
            }).collect();
            assert_eq!(incoming.len(), 1, "{template} {projection}");
            let edge = incoming[0];
            let binding = cpg.constructor_argument(edge.source(), edge.target());
            assert_eq!(binding.is_none(), ordinary, "{template} {projection}");
            if let Some(binding) = binding {
                assert_eq!(binding.site.start_byte, inner, "{template} {projection}");
            }
        }
    }
}

#[test]
fn private_keyword_refusal_leaves_positional_calls() {
    let files = files("class C:\n    def __init__(self, p, __flag=True):\n        print(p)\ndef run(t):\n    C(t, __flag=True)\n    C(t, _C__flag=True)\n    C(t, True)\n    C(t)\n");
    let cpg = CodePropertyGraph::build(&files);
    let sites: BTreeSet<_> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| {
            cpg.constructor_argument(edge.source(), edge.target())
                .map(|binding| binding.site.line)
        })
        .collect();
    assert_eq!(sites, BTreeSet::from([7, 8]));
}
