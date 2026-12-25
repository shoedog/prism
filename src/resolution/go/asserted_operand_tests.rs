//! `x.(T).M()` reaches only what `x` can hold (#1155). `tests/fixtures/go_asserted_operand`
//! compiles for linux and for windows; go/types gives the methods marked `// target` for an
//! operand of type `api.Peer`, and those marked `// no Close` too for any other one.

use super::route_review_tests::{diff, repo};
use super::tests::{load_graph, write_files};
use crate::api::{build_context, load_review_inputs, ReviewOptions};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// The marked lines of the implementers, and the targets of every asserted call by its caller.
fn read() -> (BTreeMap<String, bool>, BTreeMap<String, BTreeSet<String>>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_asserted_operand");
    let mut marks = BTreeMap::new();
    for file in std::fs::read_dir(root.join("impl")).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        for (line, text) in (1..).zip(std::fs::read_to_string(&path).unwrap().lines()) {
            let closes = text.ends_with("// target");
            if closes || text.ends_with("// no Close") {
                marks.insert(format!("impl/{name}:{line}"), closes);
            }
        }
    }
    let graph = load_graph(&root);
    let mut calls = BTreeMap::new();
    for site in graph.calls.values().flatten() {
        if site.callee_name == "Name" {
            let hits = graph.resolve_call_site_full(site).resolved;
            let targets = hits.iter().map(|hit| {
                assert_eq!(format!("{:?}", hit.confidence), "Exact");
                format!("{}:{}", hit.target.file, hit.target.start_line)
            });
            let targets: BTreeSet<_> = targets.collect();
            assert!(calls.insert(site.caller.name.clone(), targets).is_none());
        }
    }
    (marks, calls)
}

#[test]
fn an_asserted_call_reaches_only_types_that_have_the_methods_of_the_operand() {
    let (marks, calls) = read();
    let want: BTreeSet<_> = marks.iter().filter(|m| *m.1).map(|m| m.0.clone()).collect();
    assert_eq!((want.len(), marks.len()), (8, 11));
    let known: Vec<_> = calls.iter().filter(|c| c.0.starts_with("Known")).collect();
    assert_eq!(known.len(), 11);
    let wrong: Vec<String> = known
        .iter()
        .filter(|(_, got)| **got != want)
        .map(|(caller, got)| {
            let extra: Vec<_> = got.difference(&want).collect();
            let missing: Vec<_> = want.difference(got).collect();
            format!("{caller}: extra {extra:?} missing {missing:?}")
        })
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Control: nothing here writes the type of the operand, or it is `any`.
#[test]
fn an_operand_without_a_known_type_leaves_every_implementer() {
    let (marks, calls) = read();
    let all: BTreeSet<_> = marks.into_keys().collect();
    let open: Vec<_> = calls.iter().filter(|c| c.0.starts_with("Open")).collect();
    assert_eq!(open.len(), 5);
    for (caller, got) in open {
        assert_eq!(*got, all, "{caller}");
    }
}

/// Two structs that embed each other end the search, and neither has the operand's `Close`.
#[test]
fn structs_that_embed_each_other_have_no_method_that_neither_declares() {
    let app = "package app\n\ntype Peer interface{ Close() error }\n\ntype Named interface{ Name() string }\n\n\
               func Run(p Peer) { p.(Named).Name() }\n\n\
               type a struct{ *b }\n\nfunc (a) Name() string { return \"\" }\n\ntype b struct{ *a }\n\n\
               type both struct{}\n\nfunc (both) Close() error { return nil }\n\
               func (both) Name() string { return \"\" }\n";
    let temp = repo(&[("app/app.go", app)]);
    let graph = load_graph(temp.path());
    let mut sites = graph.calls.values().flatten();
    let site = sites.find(|site| site.callee_name == "Name").unwrap();
    let hits = graph.resolve_call_site_full(site).resolved;
    let lines: Vec<_> = hits.iter().map(|hit| hit.target.start_line).collect();
    assert_eq!(lines, [18]);
}

/// The declaration that types the operand is in another file than the call, which a warm build
/// takes from the cache.
#[test]
fn a_cached_caller_follows_the_type_of_its_operand() {
    let lib = |result: &str| {
        format!(
            "package lib\n\ntype Peer interface{{ Close() error }}\n\ntype Named interface{{ Name() string }}\n\n\
             func New() {result} {{ return nil }}\n"
        )
    };
    let app = "package app\n\nimport \"example.test/m/lib\"\n\nfunc A() {\n\tp := lib.New()\n\
               \tp.(lib.Named).Name()\n}\n\ntype both struct{}\n\nfunc (both) Close() error { return nil }\n\
               func (both) Name() string { return \"\" }\n\ntype bare struct{}\n\n\
               func (bare) Name() string { return \"\" }\n";
    let temp = repo(&[("lib/x.go", &lib("Peer")), ("app/app.go", app)]);
    let cache = tempfile::tempdir().unwrap();
    let targets = |cached: bool| -> Vec<usize> {
        let mut opts = ReviewOptions::new(temp.path());
        opts.cache_dir = cached.then(|| cache.path().to_path_buf());
        let inputs = load_review_inputs(&opts, &diff(&["app/app.go", "lib/x.go"])).unwrap();
        let built = build_context(&inputs, &opts).unwrap();
        let graph = &built.ctx.cpg.call_graph;
        let mut sites = graph.calls.values().flatten();
        let site = sites.find(|site| site.callee_name == "Name").unwrap();
        let hits = graph.resolve_call_site_full(site).resolved;
        hits.iter().map(|hit| hit.target.start_line).collect()
    };
    for (result, want) in [("Peer", &[13][..]), ("Named", &[13, 17]), ("Peer", &[13])] {
        write_files(temp.path(), &[("lib/x.go", &lib(result))]);
        assert_eq!(targets(false), want, "cold, {result}");
        assert_eq!(targets(true), want, "changed, {result}");
        assert_eq!(targets(true), want, "warm, {result}");
    }
}
