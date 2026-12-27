//! A value walks into the method called on a local taken from a field (#1257) and back, and into
//! none for a call that names none.

use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::reasoning::order::AstOrderView;

/// `z.W` has a `Take` too, so only the type of `t` picks one. `t := e.t` reads a promoted field,
/// which is not typed.
const CALLER: &str = "package a\n\nimport \"example/q\"\n\ntype S struct{ t *q.D }\n\ntype E struct{ S }\n\nfunc sink(string) {}\n\nfunc named(s *S) {\n\tv := \"seed\"\n\tt := s.t\n\tw := t.Take(v)\n\tsink(w)\n}\n\nfunc refused(e *E) {\n\tv := \"seed\"\n\tt := e.t\n\tw := t.Take(v)\n\tsink(w)\n}\n";
const CALLEE: &str =
    "package q\n\ntype D struct{}\n\nfunc (*D) Take(x string) string {\n\ty := x\n\treturn y\n}\n";
const NAMESAKE: &str =
    "package z\n\ntype W struct{}\n\nfunc (W) Take(x string) string { return x }\n";

/// The `(file, line)` of every variable the value of `v` in `function` reaches.
fn reached(function: &str) -> Vec<(String, usize)> {
    let root = tempfile::tempdir().expect("temporary Go module");
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").expect("go.mod");
    for (path, source) in [("a/a.go", CALLER), ("q/q.go", CALLEE), ("z/z.go", NAMESAKE)] {
        let path = root.path().join(path);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("fixture directory");
        std::fs::write(path, source).expect("fixture");
    }
    let repo = crate::repo_loader::load_repo(root.path()).expect("load fixture");
    let cpg = CodePropertyGraph::build_enriched_with_scope_graph_inputs(
        &repo.files,
        None,
        repo.scope_graph_inputs.as_ref(),
    );
    let seed = cpg
        .graph
        .node_indices()
        .find(|&id| {
            matches!(cpg.node(id), CpgNode::Variable { path, function: inside, access, .. }
                if path.to_string() == "v" && inside == function && *access == VarAccess::Def)
        })
        .expect("the definition of v");
    let view = AstOrderView::new(&cpg, &repo.files);
    let trace = cpg.taint_trace_nodes(&[seed], Some(&view));
    trace.frontier_by_root[&seed]
        .iter()
        .filter_map(|&id| match cpg.node(id) {
            CpgNode::Variable { file, line, .. } => Some((file.clone(), *line)),
            _ => None,
        })
        .collect()
}

#[test]
fn value_walks_into_the_method_of_a_local_and_back() {
    let reached = reached("named");
    // `y := x` of the method, and `sink(w)` in the caller.
    assert!(reached.contains(&("q/q.go".to_string(), 6)), "{reached:?}");
    assert!(reached.contains(&("a/a.go".to_string(), 15)), "{reached:?}");
}

#[test]
fn value_walks_into_no_method_of_a_refused_local() {
    let reached = reached("refused");
    assert!(
        reached.iter().all(|(file, _)| file == "a/a.go"),
        "{reached:?}"
    );
}
