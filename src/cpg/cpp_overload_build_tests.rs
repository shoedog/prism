//! Cold, stored and partial builds agree on C++ calls when an overload, a default argument or a
//! macro comes or goes in another file (#1331).

use super::CodePropertyGraph;
use crate::ast::ParsedFile;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use crate::languages::Language;
use crate::resolution::ResolutionConfidence;
use std::collections::{BTreeMap, BTreeSet};

type Sources = BTreeMap<String, String>;

fn sources(files: &[(&str, &str)]) -> Sources {
    let mut out: Sources = files
        .iter()
        .map(|&(path, text)| (path.to_owned(), text.to_owned()))
        .collect();
    for i in 0..10 {
        out.insert(format!("extra{i}.cc"), "// nothing\n".into());
    }
    out
}

fn parse(sources: &Sources) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(path, text)| {
            let language = Language::from_path(path).unwrap();
            let file = ParsedFile::parse(path, text, language).unwrap();
            (path.clone(), file)
        })
        .collect()
}

/// `file:line` of every target of the calls in `a.cc`, with `!` if certain.
fn targets(cpg: &CodePropertyGraph) -> BTreeSet<String> {
    let graph = &cpg.call_graph;
    let sites = graph.calls.values().flatten();
    sites
        .filter(|site| site.caller.file == "a.cc")
        .flat_map(|site| graph.resolve_call_site_full(site).resolved)
        .map(|callee| {
            let certain = callee.confidence == ResolutionConfidence::Exact;
            let mark = if certain { "!" } else { "" };
            format!("{}:{}{mark}", callee.target.file, callee.target.start_line)
        })
        .collect()
}

/// `files` before and after `path` gets `text`, in every kind of build.
fn check(files: &[(&str, &str)], path: &str, text: &str, before: &[&str], after: &[&str]) {
    let expected = |targets: &[&str]| targets.iter().map(|t| t.to_string()).collect();
    let (before, after): (BTreeSet<String>, BTreeSet<String>) = (expected(before), expected(after));
    let original = sources(files);
    let mut edited = original.clone();
    edited.insert(path.to_owned(), text.to_owned());
    let cache = tempfile::tempdir().unwrap();
    let first = CodePropertyGraph::build(&parse(&original));
    assert_eq!(targets(&first), before, "{path}: before");
    save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();

    let hashes = compute_file_hashes(&edited);
    let parsed = parse(&edited);
    let cold = CodePropertyGraph::build(&parsed);
    assert_eq!(targets(&cold), after, "{path}: cold");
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
    assert_eq!(targets(&partial), after, "{path}: partial");
    let updated = tempfile::tempdir().unwrap();
    save_cache(&partial, &hashes, false, updated.path()).unwrap();
    let CacheResult::Hit(stored) = load_cache(&hashes, false, updated.path()) else {
        panic!("{path}: expected a stored hit");
    };
    assert_eq!(targets(&stored), after, "{path}: stored");
}

#[test]
fn cpp_overload_edits_in_other_files_match_cold() {
    const CALL: (&str, &str) = ("a.cc", "int go() { return run(1); }\n");
    const ONE: &str = "int run(int a) { return a; }\n";
    const TWO: &str = "int run(int a, int b) { return a; }\n";
    let wrong: &[&str] = &["b.cc:1"];
    let right: &[&str] = &["b.cc:1!"];
    // The parameters change.
    check(&[CALL, ("b.cc", ONE)], "b.cc", TWO, right, wrong);
    check(&[CALL, ("b.cc", TWO)], "b.cc", ONE, wrong, right);
    // Another overload comes and goes.
    let both = &["b.cc:1", "c.cc:1"];
    check(
        &[CALL, ("b.cc", ONE), ("c.cc", "")],
        "c.cc",
        TWO,
        right,
        both,
    );
    check(
        &[CALL, ("b.cc", ONE), ("c.cc", TWO)],
        "c.cc",
        "",
        both,
        right,
    );
    // The default argument in the header, and a macro.
    let header = "int run(int a, int b = 1);\n";
    check(
        &[CALL, ("b.cc", TWO), ("b.h", "")],
        "b.h",
        header,
        wrong,
        right,
    );
    check(
        &[CALL, ("b.cc", TWO), ("b.h", header)],
        "b.h",
        "",
        right,
        wrong,
    );
    let call = ("a.cc", "int go() { return run(PAIR); }\n");
    let pair = "#define PAIR 1, 2\n";
    check(
        &[call, ("b.cc", TWO), ("m.h", "")],
        "m.h",
        pair,
        wrong,
        right,
    );
    check(
        &[call, ("b.cc", TWO), ("m.h", pair)],
        "m.h",
        "",
        right,
        wrong,
    );
}
