//! Build alternatives on the Go route (#1088 PR 1g): a proved directory that declares `F` in
//! several files, one of which each build compiles. The caller's own build excludes the files
//! that never compile with it; what is left is one target, or a pool that is NameOnly throughout.
//!
//! A test named `control_` passes on the base too and must stay.

use super::route_review_tests::{diff, repo as review_repo};
use super::route_tests::edges;
use super::tests::{load_graph, write_files};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use crate::call_graph::CallGraph;
use crate::cpg::{CodePropertyGraph, CpgEdge, CpgNode, LossReason, VarAccess};
use crate::resolution::ResolutionKind;

const MODULE: &str = "module example.test/m\n\ngo 1.22\n";
/// The directory's name is the ladder's own spelling of the import, so main binds every member.
const IMPORT: &str = "import \"example.test/m/plat\"";
const F: &str = "package plat\n\nfunc F() {}\n";

fn graph(files: &[(&str, &str)]) -> CallGraph {
    let temp = tempfile::tempdir().unwrap();
    write_files(temp.path(), &[("go.mod", MODULE)]);
    write_files(temp.path(), files);
    load_graph(temp.path())
}

fn tagged(line: &str, text: &str) -> String {
    format!("//go:build {line}\n\n{text}")
}

/// The edges of `plat.F()` in a caller file `name` under `line` (empty: no build line).
fn from(name: &str, line: &str, plat: &[(&str, &str)]) -> Vec<String> {
    let mut caller = format!("package app\n\n{IMPORT}\n\nfunc A() {{\n\tplat.F()\n}}\n");
    if !line.is_empty() {
        caller = tagged(line, &caller);
    }
    let mut files = vec![(name, caller.as_str())];
    files.extend(plat);
    edges(&graph(&files), name, "plat.F")
}

/// linux, windows and everything else, `F` on line 3, 3 and 5.
fn platforms() -> (String, [&'static str; 3]) {
    let other = tagged("!linux && !windows", F);
    let names = ["plat/f_linux.go", "plat/f_windows.go", "plat/f_other.go"];
    (other, names)
}

#[test]
fn every_build_alternative_is_nameonly_under_its_own_kind() {
    let (x, not_x) = (tagged("x", F), tagged("!x", F));
    let cgo = tagged("cgo", "package plat\n\nimport \"C\"\n\nfunc F() {}\n");
    let pure = tagged("!cgo", F);
    let stub = "package plat\n\nfunc F()\n";
    let generic = tagged("!amd64", F);
    let typed = tagged("x", "package plat\n\nfunc F[T any](_ ...T) {}\n");
    let shapes: [(&str, [(&str, &str); 2]); 5] = [
        ("suffixes", [("f_linux.go", F), ("f_windows.go", F)]),
        ("build lines", [("a.go", &x), ("b.go", &not_x)]),
        ("cgo", [("a.go", &cgo), ("b.go", &pure)]),
        ("assembly stub", [("a_amd64.go", stub), ("b.go", &generic)]),
        ("generic", [("a.go", &typed), ("b.go", &not_x)]),
    ];
    for (shape, files) in shapes {
        // The directory `plat` is the ladder's spelling; under `q` it names no candidate.
        for dir in ["plat", "other"] {
            let files = files.map(|(name, text)| (format!("{dir}/{name}"), text));
            let caller = format!(
                "package app\n\nimport \"example.test/m/{dir}\"\n\nfunc A() {{\n\tplat.F()\n}}\n"
            );
            let mut all = vec![("app/app.go", caller.as_str())];
            all.extend(files.iter().map(|(name, text)| (name.as_str(), *text)));
            let cg = graph(&all);
            let site = cg.calls.values().flatten().next().unwrap();
            let resolved = cg.resolve_call_site_full(site).resolved;
            assert_eq!(resolved.len(), 2, "{shape}, {dir}: {resolved:?}");
            let kinds = resolved.iter().map(|r| r.kind.as_str());
            let kinds: Vec<_> = kinds.collect();
            assert_eq!(kinds, ["build_alternative"; 2], "{shape}, {dir}");
            let got = edges(&cg, "app/app.go", "plat.F");
            assert!(
                got.iter().all(|e| e.ends_with(" nameonly")),
                "{shape}, {dir}: {got:?}"
            );
        }
    }
}

#[test]
fn the_callers_build_picks_its_alternative() {
    let (other, [linux, windows, rest]) = platforms();
    let plat = [(linux, F), (windows, F), (rest, other.as_str())];
    let one = [
        ("app/a_linux.go", "", linux),
        ("app/a_android_arm64.go", "", linux),
        ("app/a_windows_test.go", "", windows),
        ("app/a.go", "windows && amd64", windows),
        ("app/a.go", "ios || illumos", rest),
        ("app/a.go", "linux && x", linux),
    ];
    for (name, line, target) in one {
        let at = if target == rest { 5 } else { 3 };
        assert_eq!(
            from(name, line, &plat),
            [format!("{target}:{at} exact")],
            "{name} {line}"
        );
    }
    let several = [
        ("app/a.go", "", vec![linux, rest, windows]),
        ("app/a.go", "unix", vec![linux, rest]),
        ("app/a.go", "!linux", vec![rest, windows]),
        // It compiles with none of them: no alternative is preferred.
        ("app/a.go", "linux && !linux", vec![linux, rest, windows]),
    ];
    for (name, line, targets) in several {
        let grade = |t: &&str| format!("{t}:{} nameonly", if *t == rest { 5 } else { 3 });
        let want: Vec<String> = targets.iter().map(grade).collect();
        assert_eq!(from(name, line, &plat), want, "{name} {line}");
    }
}

#[test]
fn a_constraint_that_was_not_read_excludes_nothing() {
    let (other, [linux, windows, rest]) = platforms();
    let plat = [(linux, F), (windows, F), (rest, other.as_str())];
    let all = [
        "plat/f_linux.go:3 nameonly",
        "plat/f_other.go:5 nameonly",
        "plat/f_windows.go:3 nameonly",
    ];
    // Go refuses a second line; a line below the package clause is a comment.
    assert_eq!(from("app/a.go", "linux\n//go:build linux", &plat), all);
    let caller =
        format!("package app\n\n//go:build linux\n\n{IMPORT}\n\nfunc A() {{\n\tplat.F()\n}}\n");
    let mut files = vec![("app/a.go", caller.as_str())];
    files.extend(plat);
    assert_eq!(edges(&graph(&files), "app/a.go", "plat.F"), all);
    // More free tags than the reader enumerates.
    let many = "linux && a1 && a2 && a3 && a4 && a5 && a6 && a7 && a8 && a9";
    assert_eq!(from("app/a.go", many, &plat), all);
}

#[test]
fn a_file_of_another_build_adds_neither_a_member_nor_a_clause() {
    let var = tagged("!linux", "package plat\n\nvar F = func() {}\n");
    let member = [("plat/a_linux.go", F), ("plat/b.go", var.as_str())];
    let exact = ["plat/a_linux.go:3 exact"];
    assert_eq!(from("app/a_linux.go", "", &member), exact);
    // Its own build declares the variable, which is no function to call into.
    assert!(from("app/a_windows.go", "", &member).is_empty());
    let sentinel = tagged("!linux", "package unsupported\n");
    let clause = [("plat/a_linux.go", F), ("plat/b.go", sentinel.as_str())];
    assert_eq!(from("app/a_linux.go", "", &clause), exact);
    let doubted = ["plat/a_linux.go:3 nameonly"];
    assert_eq!(from("app/a.go", "", &member), doubted, "control: member");
    assert_eq!(from("app/a.go", "", &clause), doubted, "control: clause");
}

#[test]
fn control_a_single_declaration_is_kept_whatever_its_build() {
    let exact = ["plat/f_linux.go:3 exact"];
    for name in ["app/a.go", "app/a_linux.go", "app/a_windows.go"] {
        assert_eq!(from(name, "", &[("plat/f_linux.go", F)]), exact, "{name}");
    }
}

#[test]
fn a_file_name_is_constrained_as_go_reads_it() {
    let not_linux = tagged("!linux", F);
    // Go cuts the name at its first dot: `v1.x_linux.go` compiles everywhere,
    // `f_linux.pb.go` on linux only.
    let linux = "plat/f_linux.pb.go";
    let plat = [(linux, F), ("plat/g.go", not_linux.as_str())];
    let of_linux = ["plat/f_linux.pb.go:3 exact"];
    assert_eq!(from("app/a_linux.go", "", &plat), of_linux);
    assert_eq!(from("app/a_linux.x.go", "", &plat), of_linux);
    let of_windows = ["plat/g.go:5 exact"];
    assert_eq!(from("app/a_windows.go", "", &plat), of_windows);
    let both = ["plat/f_linux.pb.go:3 nameonly", "plat/g.go:5 nameonly"];
    assert_eq!(from("app/v1.x_linux.go", "", &plat), both);
}

/// `PR 1c`'s reason stays the doubt of a review that did not load one alternative.
#[test]
fn control_an_alternative_outside_the_review_leaves_the_loaded_one_nameonly() {
    let app = format!("package app\n\n{IMPORT}\n\nfunc A() {{\n\tplat.F()\n}}\n");
    let temp = review_repo(&[
        ("go.mod", MODULE),
        ("app/app.go", &app),
        ("plat/f_linux.go", F),
        ("plat/f_windows.go", F),
    ]);
    let opts = ReviewOptions::new(temp.path());
    let changed = diff(&["app/app.go", "plat/f_linux.go"]);
    let inputs = load_review_inputs(&opts, &changed).unwrap();
    let built = build_context(&inputs, &opts).unwrap();
    let cg = &built.ctx.cpg.call_graph;
    assert_eq!(
        edges(cg, "app/app.go", "plat.F"),
        ["plat/f_linux.go:3 nameonly"]
    );
    let site = cg.calls.values().flatten().next().unwrap();
    let kind = cg.resolve_call_site_full(site).resolved[0].kind;
    assert_eq!(
        kind,
        ResolutionKind::ImportQualified,
        "not a pool of this graph"
    );
}

/// What the graph publishes at a pool, and where the trace stops (m1e TR01, TR02).
#[test]
fn a_pool_publishes_nameonly_edges_and_the_trace_ends_at_the_call() {
    let app = "package app\n\nimport (\n\t\"example.test/m/one\"\n\t\"example.test/m/plat\"\n)\n\nfunc A(c, d string) {\n\tx := plat.Run(c)\n\ty := one.Run(d)\n\tuse(x, y)\n}\n";
    let run = |package: &str| {
        format!("package {package}\n\nfunc Run(cmd string) string {{ return cmd }}\n")
    };
    let (a, b, one) = (
        tagged("x", &run("plat")),
        tagged("!x", &run("plat")),
        run("one"),
    );
    let temp = tempfile::tempdir().unwrap();
    write_files(
        temp.path(),
        &[
            ("go.mod", MODULE),
            ("app/app.go", app),
            ("plat/a.go", &a),
            ("plat/b.go", &b),
            ("one/one.go", &one),
        ],
    );
    let repo = crate::repo_loader::load_repo(temp.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref();
    let cpg = CodePropertyGraph::build_enriched_with_scope_graph_inputs(&repo.files, None, inputs);
    let node = |file: &str, name: &str, access: VarAccess| {
        let mut nodes = cpg.graph.node_indices().filter(|&n| {
            matches!(cpg.node(n), CpgNode::Variable { file: f, path, access: a, line, .. }
                if f == file && path.to_string() == name && *a == access && (file != "app/app.go" || *line > 8))
        });
        let node = nodes
            .next()
            .unwrap_or_else(|| panic!("no {name} in {file}"));
        assert!(nodes.next().is_none(), "two {name} in {file}");
        node
    };
    let label = |from, to| {
        let edge = cpg.graph.find_edge(from, to).map(|e| &cpg.graph[e]);
        match edge {
            Some(CpgEdge::DataFlow(label)) => label.doubt_spelling().unwrap_or("exact"),
            other => panic!("{other:?}"),
        }
    };
    let (c, d) = (
        node("app/app.go", "c", VarAccess::Use),
        node("app/app.go", "d", VarAccess::Use),
    );
    let formal = |file| node(file, "cmd", VarAccess::Def);
    let pool = [formal("plat/a.go"), formal("plat/b.go")];
    assert_eq!(pool.map(|to| label(c, to)), ["call_nameonly"; 2]);
    assert_eq!(label(d, formal("one/one.go")), "exact", "control");
    let trace = cpg.taint_trace_nodes(&[c, d], None);
    for to in pool {
        assert!(!trace.in_frontier(to), "the trace enters no alternative");
        let refused = trace.boundary.iter().find(|e| e.from == c && e.to == to);
        assert_eq!(refused.unwrap().reason, LossReason::NotExact);
    }
    assert!(trace.in_frontier(formal("one/one.go")), "control");
    let mut calls: Vec<String> = Vec::new();
    for e in cpg.graph.edge_indices() {
        let (from, to) = cpg.graph.edge_endpoints(e).unwrap();
        let (way, grade, end) = match &cpg.graph[e] {
            CpgEdge::Call(grade) => ("call", grade, to),
            CpgEdge::Return(grade) => ("return", grade, from),
            _ => continue,
        };
        if let CpgNode::Function { file, .. } = cpg.node(end) {
            calls.push(format!("{way} {file} {grade:?}"));
        }
    }
    calls.sort();
    assert_eq!(
        calls,
        [
            "call one/one.go Exact",
            "call plat/a.go NameOnly",
            "call plat/b.go NameOnly",
            "return one/one.go Exact",
            "return plat/a.go NameOnly",
            "return plat/b.go NameOnly",
        ]
    );
}

/// The bare-call rung reads the same profiles: a declaration in `v1.x_linux.go` is every build's.
#[test]
fn a_bare_call_reads_the_same_file_names() {
    let caller = "package plat\n\nfunc A() {\n\tG()\n}\n";
    let g = "package plat\n\nfunc G() {}\n";
    let bare = |name: &str| {
        let cg = graph(&[("plat/a_windows.go", caller), (name, g)]);
        let site = cg.calls.values().flatten().next().unwrap();
        let resolved = cg.resolve_call_site_full(site).resolved;
        resolved
            .iter()
            .map(|r| r.target.file.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(bare("plat/v1.x_linux.go"), ["plat/v1.x_linux.go"]);
    assert!(bare("plat/z_linux.pb.go").is_empty(), "linux only");
    assert!(bare("plat/z_linux.go").is_empty(), "control");
}

/// The kind says "one of these per build" of one proved directory, whatever else is in doubt.
#[test]
fn alternatives_of_two_clauses_or_beside_a_variable_have_the_same_kind() {
    let kinds = |files: &[(&str, &str)]| {
        let app = "package app\n\nimport p \"example.test/m/plat\"\n\nfunc A() {\n\tp.F()\n}\n";
        let mut all = vec![("app/app.go", app)];
        all.extend(files);
        let cg = graph(&all);
        let site = cg.calls.values().flatten().next().unwrap();
        let resolved = cg.resolve_call_site_full(site).resolved;
        let got = edges(&cg, "app/app.go", "p.F");
        assert!(got.iter().all(|e| e.ends_with(" nameonly")), "{got:?}");
        resolved.iter().map(|r| r.kind.as_str()).collect::<Vec<_>>()
    };
    let renamed = "package other\n\nfunc F() {}\n";
    let two = [("plat/a_linux.go", F), ("plat/b_windows.go", renamed)];
    assert_eq!(kinds(&two), ["build_alternative"; 2], "two clauses");
    let var = tagged("!linux && !windows", "package plat\n\nvar F = func() {}\n");
    let beside = [
        ("plat/a_linux.go", F),
        ("plat/b_windows.go", F),
        ("plat/c.go", var.as_str()),
    ];
    assert_eq!(kinds(&beside), ["build_alternative"; 2], "a variable");
    let one = [("plat/a_linux.go", F), ("plat/c.go", var.as_str())];
    assert_eq!(kinds(&one), ["import_qualified"], "control: one function");
}
