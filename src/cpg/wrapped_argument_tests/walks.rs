//! Walks through a relay, and the cache life cycle, with wrapped arguments (#1223).

use super::{enters, ledger, reached, reaches_sink, BOTH, H};
use crate::cpg::object_literal_arg_tests::{build, parse_files};
use crate::cpg::{CodePropertyGraph, CpgEdge};
use petgraph::visit::EdgeRef;
use std::collections::BTreeSet;

const RELAYS: &str = "function konst(p: string) {\n  const k = p;\n  return \"fixed\";\n}\n\
                      function same(q: string) {\n  const w = q;\n  return w;\n}\n";

fn relay_program(callee: &str) -> String {
    format!(
        "{H}{RELAYS}function run(x: string) {{\n  const path = {callee}(x as string);\n  \
         show(path);\n}}\n"
    )
}

#[test]
fn later_call_is_kept() {
    for (language, ext) in BOTH {
        let files = parse_files(language, &[("a", &relay_program("same"))], ext);
        let cpg = CodePropertyGraph::build(&files);
        let reached = reached(&cpg, &files, "x");
        assert!(enters(&reached, "same"), "{ext}: {reached:?}");
        assert!(reaches_sink(&reached), "{ext}: {reached:?}");
    }
}

#[test]
fn constant_return_is_unchanged() {
    for (language, ext) in BOTH {
        let files = parse_files(language, &[("a", &relay_program("konst"))], ext);
        let cpg = CodePropertyGraph::build(&files);
        let reached = reached(&cpg, &files, "x");
        assert!(enters(&reached, "konst"), "{ext}: {reached:?}");
        // Known limit: `konst` returns a constant, but the older direct step from `x` to `path`
        // stays, so `show` is still reached. This slice neither adds nor removes that answer.
        assert!(reaches_sink(&reached), "{ext}: {reached:?}");
    }
}

/// `(source variable, target variable, suppress_shortcut)` of every `ReturnFlow` edge.
fn return_flows(cpg: &CodePropertyGraph) -> Vec<(String, String, bool)> {
    let name = |node| {
        cpg.to_var_location(node).map_or_else(
            || format!("return@{}", cpg.node(node).line()),
            |loc| format!("{}.{}@{}", loc.function, loc.path, loc.line),
        )
    };
    let mut edges: Vec<_> = cpg
        .graph
        .edge_references()
        .filter_map(|edge| match edge.weight() {
            CpgEdge::ReturnFlow { suppress_shortcut } => {
                Some((name(edge.source()), name(edge.target()), *suppress_shortcut))
            }
            _ => None,
        })
        .collect();
    edges.sort();
    edges
}

#[test]
fn return_flow_flags_are_unchanged() {
    // The expected lists are the ones of the build without wrapped arguments. A binding added
    // before Step 5c would set the flag and remove the direct step from `x` to `path`.
    for (callee, expected) in [
        ("same", vec![("same.w@10", "run.path@13", false)]),
        ("konst", vec![("return@6", "run.path@13", false)]),
    ] {
        for (language, ext) in BOTH {
            let cpg = build(language, &[("a", &relay_program(callee))], ext);
            let actual = return_flows(&cpg);
            let actual: Vec<_> = actual
                .iter()
                .map(|(from, to, flag)| (from.as_str(), to.as_str(), *flag))
                .collect();
            assert_eq!(actual, expected, "{ext}: {callee}");
        }
    }
}

#[test]
fn cold_warm_and_incremental_agree() {
    use crate::navigation::NavigationIndex;
    use crate::repo_loader::{load_repo, LoadedRepo};
    use std::fs;

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let write = |path: &str, source: &str| fs::write(root.path().join(path), source).unwrap();
    let model = |parameters: &str| {
        format!("export function show({parameters}) {{\n  sink(p);\n  log(q);\n}}\n")
    };
    let app = |argument: &str| {
        format!(
            "import {{ show }} from \"./model\";\nfunction run(x: string) {{\n  \
             show({argument});\n}}\n"
        )
    };
    // The edges by node index, the crossings with their ledger slot and what `x` reaches.
    let state = |index: &NavigationIndex, repo: &LoadedRepo| {
        let cpg = index.cpg();
        let mut edges = cpg.edge_dump();
        edges.sort_unstable();
        let slots: Vec<_> = cpg
            .graph
            .edge_references()
            .filter(|edge| {
                cpg.node(edge.source()).file() == "app.ts"
                    && cpg.node(edge.target()).file() == "model.ts"
                    && matches!(edge.weight(), CpgEdge::DataFlow(_))
            })
            .map(|edge| {
                let formal = cpg.to_var_location(edge.target()).unwrap().path.base;
                let site = ledger(cpg, &repo.files, edge.source(), edge.target());
                (formal, site.and_then(|site| site.slot))
            })
            .collect();
        (edges, slots, reached(cpg, &repo.files, "x"))
    };

    write("model.ts", &model("p: string"));
    write("app.ts", &app("x as string"));
    let before = load_repo(root.path()).unwrap();
    let mut previous = NavigationIndex::build(&before);
    let cold = state(&previous, &before);
    assert_eq!(cold.1, [("p".to_owned(), Some(0))]);
    assert!(reaches_sink(&cold.2));
    let stored = NavigationIndex::build_cached_under(&before, cache.path());
    let warm = NavigationIndex::build_cached_under(&before, cache.path());
    assert_eq!(warm.cpg_loaded_from_cache(), Some(true));
    assert_eq!(state(&stored, &before), cold);
    assert_eq!(state(&warm, &before), cold);

    for (file, source, slots, reaches) in [
        // The older member-path fallback still draws `x` into `p` here. It has no slot
        // and the walk does not take it, because `x` is not what the argument hands on.
        (
            "app.ts",
            app("x.length as any"),
            vec![("p".to_owned(), None)],
            false,
        ),
        (
            "app.ts",
            app("x as string"),
            vec![("p".to_owned(), Some(0))],
            true,
        ),
        // `x` now lands in `q`; the sink still reads `p`.
        (
            "model.ts",
            model("q: string, p: string"),
            vec![("q".to_owned(), Some(0))],
            false,
        ),
    ] {
        write(file, &source);
        let repo = load_repo(root.path()).unwrap();
        let fresh = NavigationIndex::build(&repo);
        let incremental =
            crate::cpg::fallback_lifetime_tests::assert_incremental_without_fallback(|| {
                NavigationIndex::build_incremental_from_previous(
                    &previous,
                    &repo,
                    &BTreeSet::from([file.to_owned()]),
                )
            });
        let expected = state(&fresh, &repo);
        assert_eq!(expected.1, slots, "{source}");
        assert_eq!(reaches_sink(&expected.2), reaches, "{source}");
        assert_eq!(state(&incremental, &repo), expected, "{source}");
        let cached = NavigationIndex::build_cached_under(&repo, cache.path());
        assert_eq!(state(&cached, &repo), expected, "{source}");
        previous = incremental;
    }
}
