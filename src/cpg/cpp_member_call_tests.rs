//! Bare C++ calls of a method (#529) in the graph: the walk goes into the method that C++ calls and
//! into no other one, and every kind of build has the same calls and edges.

use super::{CodePropertyGraph, CpgEdge};
use crate::api::{nav_session, NavOptions};
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::languages::Language;
use crate::navigation::NavigationSession;
use crate::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches, types::Reachability};
use crate::resolution::js_ts::routes::alias_tests::checkout;
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};

type Sources = BTreeMap<String, String>;

/// Every answer of every call, and every edge between functions and variables.
fn facts(cpg: &CodePropertyGraph) -> BTreeSet<String> {
    let graph = &cpg.call_graph;
    let mut out = BTreeSet::new();
    for site in graph.calls.values().flatten() {
        let caller = (&site.caller.file, &site.caller.name, site.caller.start_line);
        let span = (site.start_byte, site.end_byte);
        out.insert(format!("call {caller:?} {span:?}"));
        for callee in graph.resolve_call_site_full(site).resolved {
            let target = (&callee.target.file, callee.target.start_line);
            let (kind, confidence) = (callee.kind, callee.confidence);
            out.insert(format!(
                "call {caller:?} {span:?} {target:?} {kind:?} {confidence:?}"
            ));
        }
    }
    for edge in cpg.graph.edge_references() {
        if !matches!(edge.weight(), CpgEdge::ControlFlow) {
            let (from, to) = (cpg.node(edge.source()), cpg.node(edge.target()));
            out.insert(format!("{from:?} {:?} {to:?}", edge.weight()));
        }
    }
    out
}

/// `path` gets `text`: cold, partial and stored builds agree. Gives back the certain targets in
/// `a.cc` before and after.
fn change(files: &[(&str, &str)], path: &str, text: &str) -> (Vec<String>, Vec<String>) {
    let mut original: Sources = files
        .iter()
        .map(|(path, text)| (path.to_string(), text.to_string()))
        .collect();
    for i in 0..10 {
        original.insert(format!("extra{i}.cc"), "// nothing\n".into());
    }
    let mut edited = original.clone();
    edited.insert(path.into(), text.into());
    let parse = |sources: &Sources| -> BTreeMap<String, ParsedFile> {
        let read = |(path, text): (&String, &String)| {
            let language = Language::from_path(path).unwrap();
            let file = ParsedFile::parse(path, text, language).unwrap();
            (path.clone(), file)
        };
        sources.iter().map(read).collect()
    };
    let first = CodePropertyGraph::build(&parse(&original));
    let cache = tempfile::tempdir().unwrap();
    save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();
    let (hashes, parsed) = (compute_file_hashes(&edited), parse(&edited));
    let cold = CodePropertyGraph::build(&parsed);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, cache.path())
    else {
        panic!("{path}: expected a partial hit");
    };
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &parsed,
        None,
    );
    assert_eq!(facts(&partial), facts(&cold), "{path}: partial");
    save_cache(&partial, &hashes, false, cache.path()).unwrap();
    let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
        panic!("{path}: expected a stored hit");
    };
    assert_eq!(facts(&stored), facts(&cold), "{path}: stored");
    let certain = |cpg: &CodePropertyGraph| {
        let calls = facts(cpg).into_iter();
        calls
            .filter(|f| f.starts_with("call (\"a.cc\"") && f.ends_with("Exact"))
            .map(|f| f.split(") (").nth(2).unwrap_or(&f).to_string())
            .collect()
    };
    (certain(&first), certain(&cold))
}

const TEST: &str = "#include \"h.h\"\nint m(int a) { return a; }\nstruct F : testing::Test {\n  int m(int a) { return a; }\n};\nTEST_F(F, One) {\n  int x = 1;\n  m(x);\n}\n";

#[test]
fn cpp_member_calls_match_cold_after_a_change() {
    const GOOGLE: &str = "#include \"gtest/gtest.h\"\n";
    let row = |line: usize, kind: &str| vec![format!("\"a.cc\", {line}) {kind} Exact")];
    let method = row(4, "ImplicitThis");
    let without = TEST.replace(
        "  int m(int a) { return a; }\n",
        "  int k(int a) { return a; }\n",
    );
    let own = format!("{GOOGLE}#define TEST_F(F, N) int N()\n");
    let name = format!("{GOOGLE}#define F G\n");
    // Each row there and back: an include, the macro of the test, a macro of the class, a method.
    for (path, one, two) in [
        ("h.h", GOOGLE, "// nothing\n"),
        ("h.h", GOOGLE, own.as_str()),
        ("h.h", GOOGLE, name.as_str()),
        ("a.cc", TEST, without.as_str()),
    ] {
        let files = |text| match path {
            "h.h" => [("a.cc", TEST), ("h.h", text)],
            _ => [("a.cc", text), ("h.h", GOOGLE)],
        };
        let (before, after) = change(&files(one), path, two);
        assert_eq!(before, method, "{two}");
        assert!(after != method && after.len() == 1, "{two}: {after:?}");
        assert_eq!(change(&files(two), path, one), (after, before), "{two}");
    }
}

fn session(text: &str, cache: Option<&std::path::Path>) -> (tempfile::TempDir, NavigationSession) {
    let (dir, root) = checkout(&[("a.cc", text)]);
    let options = NavOptions {
        no_cache: cache.is_none(),
        cache_dir: cache.map(Into::into),
        ..Default::default()
    };
    let session = nav_session(&root, &options).unwrap();
    (dir, session)
}

/// Whether the value on the line with `// from` reaches the line with `// to`.
fn reached(session: &NavigationSession, text: &str) -> Reachability {
    let at = |mark: &str| SeedSpec::Loc {
        file: "a.cc".into(),
        line: text.lines().position(|l| l.ends_with(mark)).unwrap() + 1,
    };
    let found = taint_reaches(session, &[at("// from")], Some(&[at("// to")])).unwrap();
    found.reasoning.unwrap().reachability.unwrap()
}

/// `test` in a fixture whose method `m` gives its parameter to `sink`.
fn walk(head: &str, test: &str) -> Reachability {
    let text = format!("{head}void sink(int v) {{}}\nnamespace N {{\nvoid m(int x) {{}}\n}}\nstruct F : testing::Test {{\n  void m(int x) {{\n    sink(x);  // to\n  }}\n}};\nTEST_F(F, One) {{\n  int input = 1;\n  {test}\n  int y = input;  // from\n  m(y);\n}}\n");
    reached(&session(&text, None).1, &text)
}

#[test]
fn fixture_taint_witness() {
    const GOOGLE: &str = "#include \"gtest/gtest.h\"\n";
    assert_eq!(walk(GOOGLE, ""), Reachability::Reached);
    for hidden in [
        "using N::m;",
        "void (*m)(int) = N::m;",
        "auto m = [](int k) { return k; };",
        "typedef int (*m)(int);",
    ] {
        assert_eq!(walk(GOOGLE, hidden), Reachability::NotReached, "{hidden}");
    }
    let own = "#define TEST_F(F, N) int N()\n";
    assert_eq!(walk(own, ""), Reachability::NotReached);
}

/// The second session reads what the first one stored.
#[test]
fn cpp_member_calls_survive_the_navigation_cache() {
    let text = TEST.replace("h.h", "gtest/gtest.h");
    let cache = tempfile::tempdir().unwrap();
    let (dir, first) = session(&text, Some(cache.path()));
    let options = NavOptions {
        cache_dir: Some(cache.path().into()),
        ..Default::default()
    };
    let second = nav_session(&dir.path().join("w/r"), &options).unwrap();
    let facts = |session: &NavigationSession| facts(&session.index.cpg);
    assert_eq!(facts(&first), facts(&second));
    assert!(facts(&second)
        .iter()
        .any(|f| f.ends_with("(\"a.cc\", 4) ImplicitThis Exact")));
}
