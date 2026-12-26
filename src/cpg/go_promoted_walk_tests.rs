//! A value walks into a promoted method that is named for a call (#1257) and back, and into
//! none for a call that names none.

use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::reasoning::order::AstOrderView;

const CALLER: &str = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\ntype A struct{ *q.D }\n\ntype B struct{ *q.D }\n\ntype T struct {\n\tA\n\tB\n}\n\nfunc sink(string) {}\n\nfunc named(s *S) {\n\tv := \"seed\"\n\tw := s.Echo(v)\n\tsink(w)\n}\n\nfunc refused(t *T) {\n\tv := \"seed\"\n\tw := t.Echo(v)\n\tsink(w)\n}\n";
const CALLEE: &str =
    "package q\n\ntype D struct{}\n\nfunc (*D) Echo(x string) string {\n\ty := x\n\treturn y\n}\n";

/// The `(file, line)` of every variable the value of `v` in `function` reaches.
fn reached(function: &str) -> Vec<(String, usize)> {
    let root = tempfile::tempdir().expect("temporary Go module");
    for (path, source) in [
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("a/a.go", CALLER),
        ("q/q.go", CALLEE),
    ] {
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
fn value_walks_into_the_promoted_method_and_back() {
    let reached = reached("named");
    // `y := x` of the method, and `sink(w)` in the caller.
    assert!(reached.contains(&("q/q.go".to_string(), 6)), "{reached:?}");
    assert!(reached.contains(&("a/a.go".to_string(), 21)), "{reached:?}");
}

/// Two paths to one `q.D` do not compile: the call names no method.
#[test]
fn value_walks_into_no_method_of_a_refused_call() {
    let reached = reached("refused");
    assert!(
        reached.iter().all(|(file, _)| file != "q/q.go"),
        "{reached:?}"
    );
}
