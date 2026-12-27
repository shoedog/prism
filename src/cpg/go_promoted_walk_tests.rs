//! A value walks into a promoted method that is named for a call (#1257) and back, and into
//! none for a call that names none.

use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::reasoning::order::AstOrderView;

const CALLER: &str = "package a\n\nimport \"example/q\"\n\ntype S struct{ *q.D }\n\ntype A struct{ *q.D }\n\ntype B struct{ *q.D }\n\ntype T struct {\n\tA\n\tB\n}\n\nfunc sink(string) {}\n\nfunc named(s *S) {\n\tv := \"seed\"\n\tw := s.Echo(v)\n\tsink(w)\n}\n\nfunc refused(t *T) {\n\tv := \"seed\"\n\tw := t.Echo(v)\n\tsink(w)\n}\n";
const CALLEE: &str =
    "package q\n\ntype D struct{}\n\nfunc (*D) Echo(x string) string {\n\ty := x\n\treturn y\n}\n";

/// The `(file, line)` of every variable the value of `v` in `function` reaches.
fn reached(function: &str, sources: &[(&str, &str)]) -> Vec<(String, usize)> {
    let root = tempfile::tempdir().expect("temporary Go module");
    std::fs::write(root.path().join("go.mod"), "module example\n\ngo 1.22\n").expect("go.mod");
    for (path, source) in sources {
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
    let reached = reached("named", &[("a/a.go", CALLER), ("q/q.go", CALLEE)]);
    // `y := x` of the method, and `sink(w)` in the caller.
    assert!(reached.contains(&("q/q.go".to_string(), 6)), "{reached:?}");
    assert!(reached.contains(&("a/a.go".to_string(), 21)), "{reached:?}");
}

/// Two paths to one `q.D` do not compile: the call names no method.
#[test]
fn value_walks_into_no_method_of_a_refused_call() {
    let reached = reached("refused", &[("a/a.go", CALLER), ("q/q.go", CALLEE)]);
    assert!(
        reached.iter().all(|(file, _)| file != "q/q.go"),
        "{reached:?}"
    );
}

#[test]
fn repair_r1_value_walks_into_base_beside_partial_interface_and_back() {
    let reached = reached("use", &[
        ("u/u.go", "//go:build x || y\n\npackage u\n\nimport \"example/v\"\n\nfunc sink(string) {}\nfunc use(w v.W) {\n\tv := \"seed\"\n\ty := w.M(v)\n\tsink(y)\n}\n"),
        ("v/v.go", "package v\n\ntype Leaf interface{ Extra() }\ntype Outer interface{ Mid }\ntype Base struct{}\nfunc (Base) M(x string) string {\n\ty := x\n\treturn y\n}\ntype W struct{ Outer; Base }\n"),
        ("v/mid_x.go", "//go:build x\n\npackage v\n\ntype Mid interface{ Leaf }\n"),
        ("v/mid_y.go", "//go:build y && !x\n\npackage v\n\ntype Mid interface{ Leaf }\n"),
        ("z/z.go", "package z\n\ntype W struct{}\nfunc (W) M(x string) string { return x }\n"),
    ]);
    assert!(reached.contains(&("v/v.go".to_string(), 7)), "{reached:?}");
    assert!(reached.contains(&("u/u.go".to_string(), 11)), "{reached:?}");
}

#[test]
fn repair_r9_value_does_not_walk_into_leaf_behind_interface() {
    let reached = reached("use", &[
        ("a/a.go", "package a\n\nimport \"example/q\"\n\ntype Leaf struct{}\nfunc (Leaf) M(x string) string {\n\ty := x\n\treturn y\n}\ntype In struct{ Leaf }\ntype B struct{ In; q.I }\ntype S struct{ *B }\nfunc use(s S) {\n\tv := \"seed\"\n\t_ = s.B.M(v)\n}\n"),
        ("q/q.go", "package q\n\ntype I interface{ M(string) string }\n"),
        ("z/z.go", "package z\n\ntype Other struct{}\nfunc (Other) M(x string) string { return x }\n"),
    ]);
    assert!(
        !reached
            .iter()
            .any(|(file, line)| file == "a/a.go" && (6..=8).contains(line)),
        "{reached:?}"
    );
}

/// `s.h.M(x)` is a promoted method on a field of the method's own receiver (#1257). `W` has a
/// method of the name too.
const FIELD_CALLER: &str = "package a\n\nimport \"example/q\"\n\ntype H struct{ *q.D }\n\ntype S struct{ h H }\n\ntype W struct{}\n\nfunc (W) Echo(x string) string { return x }\n\nfunc sink(string) {}\n\nfunc (s *S) named() {\n\tv := \"seed\"\n\tw := s.h.Echo(v)\n\tsink(w)\n}\n";

#[test]
fn value_walks_into_the_method_promoted_into_a_field_and_back() {
    let reached = reached("named", &[("a/a.go", FIELD_CALLER), ("q/q.go", CALLEE)]);
    // `y := x` of the method, and `sink(w)` in the caller; `W.Echo` is not entered.
    assert!(reached.contains(&("q/q.go".to_string(), 6)), "{reached:?}");
    assert!(reached.contains(&("a/a.go".to_string(), 18)), "{reached:?}");
    assert!(
        !reached.contains(&("a/a.go".to_string(), 11)),
        "{reached:?}"
    );
}

/// Two paths to one `q.D` do not compile: the field's type is not used, and no method is.
#[test]
fn value_walks_into_no_method_of_a_refused_field_call() {
    let caller = FIELD_CALLER.replace(
        "type H struct{ *q.D }",
        "type H struct {\n\tA\n\tB\n}\n\ntype A struct{ *q.D }\n\ntype B struct{ *q.D }",
    );
    let reached = reached("named", &[("a/a.go", &caller), ("q/q.go", CALLEE)]);
    assert!(
        reached.iter().all(|(file, _)| file != "q/q.go"),
        "{reached:?}"
    );
}
