//! #891, label-only: a cross-file `free_single` hit from a JS-family caller reports NameOnly,
//! while the data-flow builder decides exactly as main does for the site (Step 5b and its
//! guards, rest and literal transfers, Step 5c and the walk's shortcut suppression). Each row
//! is a review finding of PR #1095 whose fixture main builds as asserted here.
use super::*;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;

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

/// The framed walk (return flow on) frames a descent through the hit's `call_nameonly` edge
/// as main framed its Exact edge: the frame follows the binding grade. A NameOnly binding
/// (two candidates, `free_multi`) still gets no frame.
#[test]
fn a_descent_through_the_hit_frames_as_on_main() {
    let lib = "function id(v) {\n  return v;\n}\n";
    let app = "function main() {\n  const a = source();\n  const x = id(a);\n  sink(x);\n}\n";
    for (other, framed) in [(None, true), (Some(("dup.js", lib)), false)] {
        let mut files = vec![("lib.js", lib), ("app.js", app)];
        files.extend(other);
        let parsed = files
            .iter()
            .map(|&(path, src)| {
                (
                    path.to_string(),
                    ParsedFile::parse(path, src, Language::JavaScript).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>();
        let cpg = CodePropertyGraph::build(&parsed);
        let order = crate::reasoning::order::AstOrderView::new(&cpg, &parsed);
        let view = Some(&order as &dyn SameLineOrderView);
        let descents: Vec<_> = cpg
            .nodes_at("app.js", 3)
            .into_iter()
            .flat_map(|from| {
                cpg.taint_neighbors(from, ReturnFlowMode::On)
                    .into_iter()
                    .filter(|&(to, relation, _, _)| {
                        relation != Relation::ReturnFlow
                            && matches!(cpg.node(to), CpgNode::Variable { file, access: VarAccess::Def, .. } if file != "app.js")
                    })
                    .map(move |(to, _, label, _)| (from, to, label))
            })
            .collect();
        assert_eq!(descents.len(), 1 + usize::from(!framed), "{descents:?}");
        for edge in descents {
            assert_eq!(
                edge.2,
                Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly)),
                "{other:?}"
            );
            let frame = super::trace_frames::frame_for_descent(&cpg, view, edge);
            assert_eq!(frame.is_some(), framed, "{other:?}: {frame:?}");
        }
    }
}
