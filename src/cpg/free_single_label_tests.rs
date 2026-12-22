//! #891, label-only: a cross-file `free_single` hit from a JS-family caller reports NameOnly,
//! while the data-flow builder decides exactly as main does for the site (Step 5b and its
//! guards, rest and literal transfers, Step 5c and the walk's shortcut suppression). Each row
//! is a review finding of PR #1095 whose fixture main builds as asserted here.
use super::trace_frames_tests::Case;
use super::*;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;
use petgraph::graph::{DiGraph, NodeIndex};

fn build(files: &[(&str, &str)]) -> CodePropertyGraph {
    let parsed = files
        .iter()
        .map(|&(path, src)| {
            (
                path.to_string(),
                ParsedFile::parse(path, src, Language::from_path(path).unwrap()).unwrap(),
            )
        })
        .collect::<BTreeMap<_, _>>();
    CodePropertyGraph::build(&parsed)
}

/// The reported grade of the one call of `callee` in `caller_file`.
fn reported(cpg: &CodePropertyGraph, caller_file: &str, callee: &str) -> ResolutionConfidence {
    let site = cpg
        .call_graph
        .calls
        .values()
        .flatten()
        .find(|s| s.caller.file == caller_file && s.callee_name == callee)
        .expect("call site");
    let resolved = cpg.call_graph.resolve_call_site_full(site).resolved;
    assert_eq!(resolved.len(), 1, "{resolved:?}");
    assert_eq!(
        resolved[0].kind,
        crate::resolution::ResolutionKind::FreeSingle
    );
    resolved[0].confidence
}

/// DataFlow edges from `from_file` into `to_file`, as `path@line->path@line label`.
fn cross_file(cpg: &CodePropertyGraph, from_file: &str, to_file: &str) -> Vec<String> {
    let mut out = Vec::new();
    for e in cpg.graph.edge_indices() {
        let CpgEdge::DataFlow(label) = cpg.graph[e] else {
            continue;
        };
        let (a, b) = cpg.graph.edge_endpoints(e).unwrap();
        if let (
            CpgNode::Variable {
                file: ff,
                path: fp,
                line: fl,
                ..
            },
            CpgNode::Variable {
                file: tf,
                path: tp,
                line: tl,
                ..
            },
        ) = (cpg.node(a), cpg.node(b))
        {
            if ff == from_file && tf == to_file {
                let label = label.doubt_spelling().unwrap_or("exact");
                out.push(format!("{fp}@{fl}->{tp}@{tl} {label}"));
            }
        }
    }
    out.sort();
    out
}

/// The one Variable node of `path` with `access` on `file:line`.
fn var(
    cpg: &CodePropertyGraph,
    file: &str,
    line: usize,
    path: &str,
    access: VarAccess,
) -> NodeIndex {
    let mut nodes = cpg.graph.node_indices().filter(|&n| {
        matches!(cpg.node(n), CpgNode::Variable { file: f, line: l, path: p, access: a, .. }
            if f == file && *l == line && p.to_string() == path && *a == access)
    });
    let node = nodes
        .next()
        .unwrap_or_else(|| panic!("no {path} {access:?} at {file}:{line}"));
    assert!(
        nodes.next().is_none(),
        "two {path} {access:?} at {file}:{line}"
    );
    node
}

fn no_boundary(trace: &Trace, reason: LossReason) -> bool {
    trace.boundary.iter().all(|edge| edge.reason != reason)
}

/// Finding 1: main grades a call from an anonymous callback NameOnly at anonymous admission
/// and binds its rest formal (the TypeScript `import theory = Utils.theory` census shape); the
/// call stays NameOnly and the rest edge stays.
#[test]
fn an_anonymous_same_realm_callback_keeps_its_rest_edge() {
    let cpg = build(&[
        (
            "lib.ts",
            "export function collect(...items: unknown[]) {\n  use(items);\n}\n",
        ),
        (
            "app.ts",
            "import * as Utils from \"./utils.js\";\nimport collect = Utils.collect;\nrun(function (x) {\n  collect(x);\n});\n",
        ),
    ]);
    assert_eq!(
        reported(&cpg, "app.ts", "collect"),
        ResolutionConfidence::NameOnly
    );
    assert_eq!(
        cross_file(&cpg, "app.ts", "lib.ts"),
        ["x@4->items@1 call_nameonly"]
    );
}

/// Finding 2: main models the constant return (Step 5c), which suppresses the caller-local
/// shortcut from `input` to `result` in a return-flow walk. The hit reports NameOnly and the
/// return flow, its certificate and the suppression stay.
#[test]
fn a_constant_return_keeps_step5c_and_the_shortcut_suppression() {
    let cpg = build(&[
        (
            "lib.js",
            "function constant(ignored) {\n  log(ignored);\n  return 0;\n}\n",
        ),
        (
            "app.js",
            "function main(input) {\n  const result = constant(input);\n  sink(result);\n}\n",
        ),
    ]);
    assert_eq!(
        reported(&cpg, "app.js", "constant"),
        ResolutionConfidence::NameOnly
    );
    assert_eq!(
        cross_file(&cpg, "app.js", "lib.js"),
        ["input@2->ignored@1 call_nameonly"]
    );
    assert_eq!(cpg.return_flow_stats.return_flow_edges, 1);
    assert_eq!(cpg.return_flow_stats.return_flow_suppression_certified, 1);
    let trace = cpg.taint_trace_with_mode(&[("app.js".into(), 1)], ReturnFlowMode::On);
    let result = cpg
        .nodes_at("app.js", 3)
        .into_iter()
        .filter(|&n| matches!(cpg.node(n), CpgNode::Variable { path, .. } if path.to_string() == "result"))
        .collect::<Vec<_>>();
    assert!(
        !result.is_empty(),
        "inadmissible precondition: a `result` node on line 3"
    );
    assert!(
        result.iter().all(|&n| !trace.in_frontier(n)),
        "the suppressed shortcut made `result` depend on `input`"
    );
    // The walk itself is main's: it descends through the hit into `constant` (main reaches
    // `lib.js:1` and `lib.js:2`) and leaves no `not_exact` boundary at the call.
    for (line, access) in [(1, VarAccess::Def), (2, VarAccess::Use)] {
        let node = var(&cpg, "lib.js", line, "ignored", access);
        assert!(
            trace.in_frontier(node),
            "the walk did not reach lib.js:{line}"
        );
    }
    assert!(
        no_boundary(&trace, LossReason::NotExact),
        "{:?}",
        trace.boundary
    );
}

/// Finding 3: main transfers the literal leaf `type` into the callee's `opts.type` read (the
/// Excalidraw and cal.com rows). The transfer stays, at the call's NameOnly label.
#[test]
fn a_literal_leaf_transfer_stays_at_the_call_label() {
    let cpg = build(&[
        (
            "lib.js",
            "function exportToClipboard(opts) {\n  use(opts.type);\n}\n",
        ),
        (
            "app.js",
            "function main(type) {\n  exportToClipboard({ type });\n}\n",
        ),
    ]);
    assert_eq!(
        reported(&cpg, "app.js", "exportToClipboard"),
        ResolutionConfidence::NameOnly
    );
    assert_eq!(
        cross_file(&cpg, "app.js", "lib.js"),
        ["type@2->opts.type@2 call_nameonly"]
    );
}

const ID_LIB: &str = "function id(v) {\n  return v;\n}\n";
const ID_APP: &str = "function main() {\n  const a = source();\n  const x = id(a);\n  sink(x);\n  const b = clean();\n  const y = id(b);\n  log(y);\n}\n";

/// The walk from `a` (app.js:2) of `case`, node-keyed or framed, through the production entry.
fn walk_from_a(case: &Case, framed: bool) -> (NodeIndex, Trace) {
    let root = var(&case.cpg, "app.js", 2, "a", VarAccess::Def);
    (root, case.walk(framed, true, &[root]))
}

/// Finding 1 of round 4: the walk's descent and frame decisions at a demoted hit are main's.
/// Main crosses `a -> v` (its label was Exact): the node-keyed walk returns to both calls of
/// `id`, while the framed walk enters the frame of the call on line 3 and cuts the return into
/// the other call (`return_not_entered_site`). The anonymous-caller fixture of round 3
/// (`r2_w2d_0`) descends in both modes too.
#[test]
fn a_demoted_descent_reaches_the_callee_and_enters_its_frame() {
    let case = Case::js(&[("lib", ID_LIB), ("app", ID_APP)]);
    assert_eq!(
        reported(&case.cpg, "app.js", "id"),
        ResolutionConfidence::NameOnly
    );
    let cpg = &case.cpg;
    let (v_def, v_use) = (
        var(cpg, "lib.js", 1, "v", VarAccess::Def),
        var(cpg, "lib.js", 2, "v", VarAccess::Use),
    );
    let (x, y) = (
        var(cpg, "app.js", 3, "x", VarAccess::Def),
        var(cpg, "app.js", 6, "y", VarAccess::Def),
    );
    let (_, plain) = walk_from_a(&case, false);
    for node in [v_def, v_use, x, y] {
        assert!(plain.in_frontier(node), "node-keyed: {node:?} not reached");
    }
    assert!(
        no_boundary(&plain, LossReason::NotExact),
        "{:?}",
        plain.boundary
    );
    let (_, framed) = walk_from_a(&case, true);
    for node in [v_def, v_use, x] {
        assert!(framed.in_frontier(node), "framed: {node:?} not reached");
    }
    assert!(
        !framed.in_frontier(y),
        "framed: the return left the entered frame"
    );
    assert!(
        framed.cuts.iter().any(|cut| cut.from == v_use
            && cut.to == y
            && cut.reason == LossReason::ReturnNotEnteredSite),
        "framed: no frame was entered at the call on line 3: {:?}",
        framed.cuts
    );

    let callee = "export function escape(s) {\n sink(s);\n}";
    let input = "export const entry = input =>\n escape(input);";
    let case = Case::js(&[("callee", callee), ("input", input)]);
    assert_eq!(
        reported(&case.cpg, "input.js", "escape"),
        ResolutionConfidence::NameOnly
    );
    let root = var(&case.cpg, "input.js", 2, "input", VarAccess::Use);
    let s = var(&case.cpg, "callee.js", 2, "s", VarAccess::Use);
    for framed in [false, true] {
        let trace = case.walk(framed, true, &[root]);
        assert!(
            trace.in_frontier(s),
            "r2_w2d_0 framed={framed}: callee not reached"
        );
    }
}

/// A genuinely NameOnly call (two candidates, `free_multi`) keeps today's cut in both walks:
/// no descent, a `not_exact` boundary, and `x` reached only through the caller-local shortcut,
/// as on main.
#[test]
fn a_genuinely_nameonly_descent_still_cuts() {
    let case = Case::js(&[("lib", ID_LIB), ("dup", ID_LIB), ("app", ID_APP)]);
    for framed in [false, true] {
        let (_, trace) = walk_from_a(&case, framed);
        for file in ["lib.js", "dup.js"] {
            let v = var(&case.cpg, file, 1, "v", VarAccess::Def);
            assert!(
                !trace.in_frontier(v),
                "framed={framed}: descended into {file}"
            );
            assert!(
                trace
                    .boundary
                    .iter()
                    .any(|edge| edge.to == v && edge.reason == LossReason::NotExact),
                "framed={framed}: {file}: {:?}",
                trace.boundary
            );
        }
        assert!(trace.in_frontier(var(&case.cpg, "app.js", 3, "x", VarAccess::Def)));
    }
}

/// The explicit Exact context ceiling (`--taint-context-edges exact`) admits a context entry
/// by the edge's own published label: the demoted hop into the context file `lib.js` reports
/// `call_nameonly`, so the ceiling cuts it (`policy_ceiling`, after the descent gate admitted
/// it). The NameOnly ceiling admits it and the walk descends.
#[test]
fn an_explicit_exact_ceiling_still_cuts_the_demoted_descent() {
    let case = Case::js(&[("lib", ID_LIB), ("app", ID_APP)]);
    let v = var(&case.cpg, "lib.js", 1, "v", VarAccess::Def);
    let context = BTreeSet::from(["lib.js".to_string()]);
    for (ceiling, admitted) in [
        (CrossingCeiling::Exact, false),
        (CrossingCeiling::NameOnly, true),
    ] {
        let policy = TaintCrossingPolicy::new(&context, ceiling);
        let trace = super::trace_proofs::with_walk_proofs(None, || {
            case.cpg.taint_trace_with_mode_policy(
                &[("app.js".into(), 2)],
                ReturnFlowMode::On,
                Some(&policy),
            )
        });
        assert_eq!(trace.in_frontier(v), admitted, "{ceiling:?}");
        let ceiling_cut = trace
            .boundary
            .iter()
            .any(|edge| edge.to == v && edge.reason == LossReason::PolicyCeiling);
        assert_eq!(ceiling_cut, !admitted, "{ceiling:?}: {:?}", trace.boundary);
        assert!(
            no_boundary(&trace, LossReason::NotExact),
            "{:?}",
            trace.boundary
        );
    }
}

/// Sonnet round 4, finding 4: CHA expansion is seeded from the binding grade, so a demoted
/// hit seeds it as main's Exact edge did; the minted override edge reports the seed's grade
/// (NameOnly), since its only evidence is the spelling-only hit.
#[test]
fn a_cha_seed_reads_the_binding_grade() {
    use crate::type_db::{RecordInfo, RecordKind, TypeDatabase};
    let files = [
        ("lib.js", "function draw(x) {\n  use(x);\n}\n"),
        ("app.js", "function main() {\n  draw(1);\n}\n"),
        (
            "shape.cpp",
            "struct Circle {\n  virtual void draw(int x) {\n    use(x);\n  }\n};\n",
        ),
    ]
    .iter()
    .map(|&(path, src)| {
        (
            path.to_string(),
            ParsedFile::parse(path, src, Language::from_path(path).unwrap()).unwrap(),
        )
    })
    .collect::<BTreeMap<_, _>>();
    let mut type_db = TypeDatabase::default();
    type_db.records.insert(
        "Shape".to_string(),
        RecordInfo {
            name: "Shape".to_string(),
            kind: RecordKind::Class,
            fields: vec![],
            bases: vec![],
            virtual_methods: BTreeMap::from([("draw".to_string(), "void (int)".to_string())]),
            size: None,
            file: String::new(),
        },
    );
    let cpg = CodePropertyGraph::build_enriched(&files, Some(&type_db));
    assert_eq!(
        reported(&cpg, "app.js", "draw"),
        ResolutionConfidence::NameOnly
    );
    let function = |file: &str, line| cpg.func_index[&(file.to_string(), "draw".to_string(), line)];
    let main = cpg.func_index[&("app.js".to_string(), "main".to_string(), 1)];
    let weights = |to| {
        cpg.graph
            .edges_connecting(main, to)
            .map(|edge| edge.weight().clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        weights(function("lib.js", 1)),
        [CpgEdge::Call(ResolutionConfidence::NameOnly)]
    );
    assert_eq!(
        weights(function("shape.cpp", 2)),
        [CpgEdge::Call(ResolutionConfidence::NameOnly)],
        "the CHA override edge main minted from the hit"
    );
}

/// `walk_label` reads Exact only at an edge a demoted hit transfers: a published Exact label,
/// a `call_nameonly` label inside one owner, one with no candidate call site and one into a
/// Function node keep their own label.
#[test]
fn the_walk_label_is_exact_only_at_a_demoted_transfer() {
    let case = Case::js(&[("lib", ID_LIB), ("app", ID_APP)]);
    let cpg = &case.cpg;
    let call = Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly));
    let a_use = var(cpg, "app.js", 3, "a", VarAccess::Use);
    let v_def = var(cpg, "lib.js", 1, "v", VarAccess::Def);
    let v_use = var(cpg, "lib.js", 2, "v", VarAccess::Use);
    let x_use = var(cpg, "app.js", 4, "x", VarAccess::Use);
    let id_fn = cpg.func_index[&("lib.js".to_string(), "id".to_string(), 1)];
    assert_eq!(
        cpg.walk_label(a_use, v_def, call),
        Some(FlowConfidence::Exact)
    );
    let exact = Some(FlowConfidence::Exact);
    let killed = Some(FlowConfidence::NameOnly(FlowDoubt::SameLine));
    assert_eq!(cpg.walk_label(a_use, v_def, killed), killed);
    assert_eq!(cpg.walk_label(a_use, v_def, exact), exact);
    assert_eq!(cpg.walk_label(v_def, v_use, call), call, "one owner");
    assert_eq!(cpg.walk_label(x_use, v_def, call), call, "no call site");
    assert_eq!(cpg.walk_label(a_use, id_fn, call), call, "not a variable");
    assert_eq!(cpg.walk_label(id_fn, v_def, call), call, "not a variable");
}

/// The CHA helpers on a synthetic graph: a demoted NameOnly Call edge seeds as many times as
/// it was counted, and an override pair is added once, skipped when main had an Exact edge
/// (directly or as a demoted hit's edge), and reports Exact when an Exact seed reaches it.
#[test]
fn the_cha_helpers_follow_mains_seeds_and_guard() {
    use super::free_single_walk::{cha_edges, cha_seeds, DemotedCalls};
    use ResolutionConfidence::{Exact, NameOnly};
    let mut graph = DiGraph::new();
    let [a, b, c, d, e] = ["a", "b", "c", "d", "e"].map(|name| {
        graph.add_node(CpgNode::Function {
            name: name.to_string(),
            file: "f.js".to_string(),
            start_line: 1,
            end_line: 1,
            start_byte: 0,
            end_byte: 0,
        })
    });
    graph.add_edge(a, b, CpgEdge::Call(Exact));
    graph.add_edge(a, c, CpgEdge::Call(NameOnly));
    graph.add_edge(a, c, CpgEdge::Call(NameOnly));
    graph.add_edge(a, e, CpgEdge::Call(NameOnly));
    let demoted = DemotedCalls::from([((a, c), 1)]);
    let mut remaining = demoted.clone();
    let mut seeds = cha_seeds(&graph, a, &mut remaining);
    seeds.sort();
    assert_eq!(seeds, [(b, Exact), (c, NameOnly)]);
    assert_eq!(remaining[&(a, c)], 0);
    let virtual_edges = [
        (a, b, Exact),
        (a, c, Exact),
        (a, d, NameOnly),
        (a, d, Exact),
        (a, d, Exact),
        (a, e, NameOnly),
    ];
    assert_eq!(
        cha_edges(&graph, &virtual_edges, &demoted),
        [(a, d, Exact), (a, e, NameOnly)]
    );
}
