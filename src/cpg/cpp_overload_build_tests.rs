//! Cold, stored and partial builds agree on C++ calls when an overload, a default argument or a
//! macro comes or goes in another file (#1331).

use super::{CodePropertyGraph, CpgEdge, CpgNode, FlowConfidence, FlowDoubt};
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

/// Check cache parity as a template header comes and goes.
#[test]
fn a_cpp_template_in_another_file_matches_cold() {
    const CALL: (&str, &str) = ("a.cc", "int go() { return run(1); }\n");
    const PLAIN: &str = "int run(int a) { return a; }\n";
    const TEMPLATE: &str = "template <typename T>\nT run(T a) { return a; }\n";
    let (plain, template): (&[&str], &[&str]) = (&["b.cc:1!"], &["b.cc:2"]);
    check(&[CALL, ("b.cc", PLAIN)], "b.cc", TEMPLATE, plain, template);
    check(&[CALL, ("b.cc", TEMPLATE)], "b.cc", PLAIN, template, plain);
}

/// `Options()` runs a constructor of another file. The class with a macro is no function (#529).
#[test]
fn a_class_macro_in_a_header_matches_cold() {
    const CALLS: (&str, &str) = ("a.cc", "void go() { use(Options()); use(Plain()); }\n");
    const PLAIN: &str = "struct API Plain {\n  int size;\n};\n";
    let data = format!("{PLAIN}struct API Options {{\n  int size;\n}};\n");
    let class = format!("{PLAIN}struct API Options {{\n  Options();\n  int size;\n}};\n");
    // Control: a class with data only is found by its entry, as before.
    let (before, after): (&[&str], &[&str]) = (&["b.h:1!", "b.h:4!"], &["b.h:1!"]);
    check(&[CALLS, ("b.h", &data)], "b.h", &class, before, after);
    check(&[CALLS, ("b.h", &class)], "b.h", &data, after, before);
}

#[test]
fn cpp_overload_edits_in_other_files_match_cold() {
    const CALL: (&str, &str) = ("a.cc", "int go() { return run(1); }\n");
    const CALL_TWO: (&str, &str) = ("a.cc", "int go() { return run(1, 2); }\n");
    const ONE: &str = "int run(int a) { return a; }\n";
    const TWO: &str = "int run(int a, int b) { return a; }\n";
    let wrong: &[&str] = &["b.cc:1"];
    let right: &[&str] = &["b.cc:1!"];
    // The parameters change.
    check(&[CALL_TWO, ("b.cc", ONE)], "b.cc", TWO, wrong, right);
    check(&[CALL_TWO, ("b.cc", TWO)], "b.cc", ONE, right, wrong);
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
    let call = ("a.cc", "#include \"m.h\"\nint go() { return run(PAIR); }\n");
    let pair = "#define PAIR 1, 2\n";
    check(
        &[call, ("b.c", TWO), ("m.h", "")],
        "m.h",
        pair,
        &["b.c:1"],
        &["b.c:1!"],
    );
    check(
        &[call, ("b.c", TWO), ("m.h", pair)],
        "m.h",
        "",
        &["b.c:1!"],
        &["b.c:1"],
    );
}

#[test]
fn cpp_header_default_edit_keeps_flow_uncertain_in_a_partial_build() {
    let original = sources(&[
        ("a.cc", "#include \"run.h\"\nint run(double a) { return int(a); }\nint run(int a, int b) { return b; }\nint go(int input) { return run(input); }\n"),
        ("run.h", "template<int A, int B> constexpr int k = A + B;\n"),
    ]);
    let mut edited = original.clone();
    edited
        .get_mut("run.h")
        .unwrap()
        .push_str("int run(int a, int b = k<1, 2>);\n");
    let first = CodePropertyGraph::build(&parse(&original));
    let cache = tempfile::tempdir().unwrap();
    save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();
    let hashes = compute_file_hashes(&edited);
    let parsed = parse(&edited);
    let cold = CodePropertyGraph::build(&parsed);
    let subset = parse(&Sources::from([("a.cc".into(), edited["a.cc"].clone())]));
    let scoped = CodePropertyGraph::build_scoped_subset(&subset, &parsed, None, None, None, None);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, cache.path())
    else {
        panic!("expected a partial hit");
    };
    assert_eq!(changed_files, BTreeSet::from(["run.h".to_owned()]));
    let partial = super::fallback_lifetime_tests::assert_no_cpg_fallback(|| {
        CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &parsed,
            None,
        )
    });
    save_cache(&partial, &hashes, false, cache.path()).unwrap();
    let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
        panic!("expected a stored hit");
    };

    let flow = |cpg: &CodePropertyGraph, grade| {
        cpg.graph.edge_indices().any(|edge| {
            let (from, to) = cpg.graph.edge_endpoints(edge).unwrap();
            cpg.graph[edge] == CpgEdge::DataFlow(grade)
                && matches!(cpg.node(from), CpgNode::Variable { file, function, line: 4, path, .. }
                    if file == "a.cc" && function == "go" && path.base == "input")
                && matches!(cpg.node(to), CpgNode::Variable { file, function, line: 2, path, .. }
                    if file == "a.cc" && function == "run" && path.base == "a")
        })
    };
    for graph in [&first, &cold, &partial, &stored, &scoped] {
        assert_eq!(
            targets(graph),
            BTreeSet::from(["a.cc:2".to_owned(), "a.cc:3".to_owned()])
        );
        assert!(!flow(graph, FlowConfidence::Exact));
        assert!(flow(
            graph,
            FlowConfidence::NameOnly(FlowDoubt::CallNameOnly)
        ));
    }
}

#[test]
fn cpp_adding_an_include_changes_the_grade_in_a_partial_build() {
    let original = sources(&[
        ("a.cc", "int go() { return run(1); }\n"),
        ("b.c", "int run(int a, int b) { return b; }\n"),
        ("m.h", "#define run(a) run(a, 2)\n"),
    ]);
    let mut edited = original.clone();
    edited
        .get_mut("a.cc")
        .unwrap()
        .insert_str(0, "#include \"m.h\"\n");
    let first = CodePropertyGraph::build(&parse(&original));
    assert_eq!(targets(&first), BTreeSet::from(["b.c:1".to_owned()]));
    let cache = tempfile::tempdir().unwrap();
    save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();
    let hashes = compute_file_hashes(&edited);
    let parsed = parse(&edited);
    let cold = CodePropertyGraph::build(&parsed);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, cache.path())
    else {
        panic!("expected a partial hit");
    };
    assert_eq!(changed_files, BTreeSet::from(["a.cc".to_owned()]));
    let partial = super::fallback_lifetime_tests::assert_no_cpg_fallback(|| {
        CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &parsed,
            None,
        )
    });
    assert_eq!(targets(&cold), BTreeSet::from(["b.c:1!".to_owned()]));
    assert_eq!(targets(&partial), targets(&cold));
}

#[test]
fn cpp_template_header_extent_and_calls_match_cold() {
    const PLAIN: &str = "constexpr int answer() { return 1; }\ntemplate<class T> constexpr bool check() { return true; }\nint body() { return 0; }\n\n\nint run() { return body(); }\n";
    const HEADER: &str = "constexpr int answer() { return 1; }\ntemplate<class T> constexpr bool check() { return true; }\nint body() { return 0; }\ntemplate<class T, int N = answer()>\nrequires (check<T>())\nint run() { return body(); }\n";
    let observe = |graph: &CodePropertyGraph, templated: bool| {
        let ids = &graph.call_graph.functions["run"];
        assert_eq!(ids.len(), 1);
        assert_eq!(ids[0].start_line, 6);
        let mut calls: Vec<_> = graph.call_graph.calls[&ids[0]]
            .iter()
            .map(|site| (site.line, site.callee_name.as_str()))
            .collect();
        calls.sort_unstable();
        let expected: &[_] = if templated {
            &[(4, "answer"), (5, "check<T>"), (6, "body")]
        } else {
            &[(6, "body")]
        };
        assert_eq!(calls, expected);
        for line in [4, 5, 6] {
            let actual = graph.function_at("a.cc", line).map(|(_, id)| id.name);
            assert_eq!(actual.as_deref(), (templated || line == 6).then_some("run"));
        }
    };
    for (before, after, templated) in [(PLAIN, HEADER, true), (HEADER, PLAIN, false)] {
        let original = sources(&[("a.cc", before)]);
        let mut edited = original.clone();
        edited.insert("a.cc".into(), after.into());
        let cache = tempfile::tempdir().unwrap();
        let first = CodePropertyGraph::build(&parse(&original));
        observe(&first, !templated);
        save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();
        let hashes = compute_file_hashes(&edited);
        let parsed = parse(&edited);
        let cold = CodePropertyGraph::build(&parsed);
        observe(&cold, templated);
        let CacheResult::PartialHit {
            cached_call_graph,
            cached_dfg,
            changed_files,
        } = load_cache(&hashes, false, cache.path())
        else {
            panic!("expected partial hit")
        };
        let partial = super::fallback_lifetime_tests::assert_no_cpg_fallback(|| {
            CodePropertyGraph::build_incremental(
                cached_call_graph,
                cached_dfg,
                &changed_files,
                &parsed,
                None,
            )
        });
        observe(&partial, templated);
        save_cache(&partial, &hashes, false, cache.path()).unwrap();
        let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
            panic!("expected stored hit")
        };
        observe(&stored, templated);
    }
}

#[test]
fn cpp_template_same_line_arguments_match_after_another_file_changes() {
    let caller = "constexpr int take(int x) { return x + 1; }\nint other(int v);\nconstexpr int seed[] = {17, 18};\ntemplate<class T> requires (take(seed[0] + seed[1]) == 36) int work() { return other(seed[0]); }\n";
    let original = sources(&[
        ("a.cc", caller),
        ("b.cc", "int other(int v) { return v; }\n"),
    ]);
    let cache = tempfile::tempdir().unwrap();
    let first = CodePropertyGraph::build(&parse(&original));
    save_cache(&first, &compute_file_hashes(&original), false, cache.path()).unwrap();
    let mut edited = original.clone();
    edited.insert(
        "b.cc".into(),
        "\nint other(int v) { return v + 1; }\n".into(),
    );
    let hashes = compute_file_hashes(&edited);
    let parsed = parse(&edited);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&hashes, false, cache.path())
    else {
        panic!("expected a partial hit");
    };
    assert_eq!(changed_files, BTreeSet::from(["b.cc".to_owned()]));
    let partial = super::fallback_lifetime_tests::assert_no_cpg_fallback(|| {
        CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &parsed,
            None,
        )
    });
    let cold = CodePropertyGraph::build(&parsed);
    let observe = |cpg: &CodePropertyGraph| {
        cpg.graph
            .edge_indices()
            .filter_map(|edge| {
                let (from, to) = cpg.graph.edge_endpoints(edge).unwrap();
                let CpgNode::Variable {
                    function,
                    path,
                    start_byte,
                    end_byte,
                    ..
                } = cpg.node(from)
                else {
                    return None;
                };
                let CpgNode::Variable {
                    file,
                    function: callee,
                    line,
                    path: parameter,
                    ..
                } = cpg.node(to)
                else {
                    return None;
                };
                (function == "work"
                    && path.base == "seed"
                    && cpg.graph[edge] == CpgEdge::DataFlow(FlowConfidence::Exact))
                .then(|| {
                    (
                        (*start_byte, *end_byte),
                        file.clone(),
                        callee.clone(),
                        *line,
                        parameter.base.clone(),
                    )
                })
            })
            .collect::<BTreeSet<_>>()
    };
    let header = caller.find("take(seed[0] + seed[1])").unwrap() + "take(".len();
    let body = caller.find("other(seed[0])").unwrap() + "other(".len();
    let expected = BTreeSet::from([
        (
            (header, header + 4),
            "a.cc".into(),
            "take".into(),
            1,
            "x".into(),
        ),
        (
            (body, body + 4),
            "b.cc".into(),
            "other".into(),
            2,
            "v".into(),
        ),
    ]);
    assert_eq!(observe(&partial), observe(&cold));
    assert_eq!(observe(&partial), expected);
    save_cache(&partial, &hashes, false, cache.path()).unwrap();
    let CacheResult::Hit(stored) = load_cache(&hashes, false, cache.path()) else {
        panic!("expected stored hit");
    };
    assert_eq!(observe(&stored), expected);
    for cpg in [&cold, &partial] {
        for start in [header, body] {
            let node = CodePropertyGraph::argument_var_node_in_span(
                &cpg.call_graph.functions["work"][0],
                &parsed["a.cc"],
                &crate::access_path::AccessPath::simple("seed"),
                &(start..start + 4),
                &cpg.var_index,
                &cpg.graph,
            )
            .unwrap();
            assert!(
                matches!(cpg.node(node), CpgNode::Variable { start_byte, end_byte, .. }
                if (*start_byte, *end_byte) == (start, start + 4))
            );
        }
    }
}

#[test]
fn cpp_callable_inside_template_header_keeps_its_definition_slot() {
    let src = "constexpr int take(int x) { return x + 1; }\ntemplate<int N = [] { struct Box { constexpr int f(int x) { return x + take(x); } }; return Box{}.f(2); }()>\nint work() { return N; }\n";
    let files = parse(&sources(&[("a.cc", src)]));
    let cpg = CodePropertyGraph::build(&files);
    let uses: Vec<_> = cpg
        .graph
        .node_weights()
        .filter_map(|node| match node {
            CpgNode::Variable {
                function,
                path,
                access: super::VarAccess::Use,
                start_byte,
                ..
            } if function == "f" && path.base == "x" => Some(*start_byte),
            _ => None,
        })
        .collect();
    assert_eq!(uses, [src.find("x + take").unwrap()]);
    let function = &cpg.call_graph.functions["f"][0];
    let argument = src.find("take(x)").unwrap() + "take(".len();
    assert!(CodePropertyGraph::argument_var_node_in_span(
        function,
        &files["a.cc"],
        &crate::access_path::AccessPath::simple("x"),
        &(argument..argument + 1),
        &cpg.var_index,
        &cpg.graph
    )
    .is_none());
}
