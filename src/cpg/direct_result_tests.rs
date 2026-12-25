use super::*;
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

#[test]
fn direct_result_enters_fixed_formal_with_two_crossings() {
    for (file, language, source) in [
        ("main.py", Language::Python, "def f():\n    v = 'tracked'\n    return v\ndef g(a, b):\n    print(b)\ndef run():\n    g('clean', (f()))\n"),
        ("main.js", Language::JavaScript, "function f() {\n    const v = 'tracked';\n    return v;\n}\nfunction g(a, b) {\n    console.log(b);\n}\nfunction run() {\n    g('clean', (f()));\n}\n"),
        ("main.ts", Language::TypeScript, "function f(): string {\n    const v = 'tracked';\n    return v;\n}\nfunction g(a: string, b: string) {\n    console.log(b);\n}\nfunction run() {\n    g('clean', (f()));\n}\n"),
        ("main.go", Language::Go, "package main\nfunc f() string {\n    v := \"tracked\"\n    return v\n}\nfunc g(a, b string) {\n    println(b)\n}\nfunc run() {\n    g(\"clean\", (f()))\n}\n"),
    ] {
        assert_flow(file, language, source, true);
    }
}

#[test]
fn direct_result_keeps_the_two_crossing_limit() {
    assert_flow(
        "main.py",
        Language::Python,
        "def f(p):\n    return p\ndef g(a, b):\n    print(b)\ndef run():\n    v = 'tracked'\n    g('clean', f(v))\n",
        false,
    );
}

fn assert_flow(file: &str, language: Language, source: &str, expected: bool) {
    let files = BTreeMap::from([(
        file.to_string(),
        ParsedFile::parse(file, source, language).unwrap(),
    )]);
    let graph = CodePropertyGraph::build(&files);
    let view = AstOrderView::new(&graph, &files);
    let line = |marker| {
        1 + source
            .lines()
            .position(|line| line.contains(marker))
            .unwrap()
    };
    let roots = graph.nodes_at(file, line("tracked"));
    let sinks = graph.nodes_at(file, line("(b)"));
    let off = graph.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::Off);
    assert!(!sinks.iter().any(|&sink| off.in_frontier(sink)), "{file}");
    let on = graph.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::On);
    let witness = sinks.iter().find_map(|&sink| {
        roots.iter().find_map(|&root| {
            let path = on.witness_hops(root, sink);
            (!path.is_empty()).then_some(path)
        })
    });
    assert_eq!(witness.is_some(), expected, "{file}");
    if let Some(path) = witness {
        let crossings: Vec<_> = path
            .iter()
            .map(|hop| hop.2)
            .filter(|r| matches!(r, Relation::ReturnFlow | Relation::CallDescent))
            .collect();
        assert_eq!(
            crossings,
            [Relation::CallDescent, Relation::ReturnFlow],
            "{file}"
        );
    }
}

#[test]
fn direct_results_are_recomputed_on_partial_cache_hits() {
    use crate::navigation::NavigationIndex;
    use crate::repo_loader::load_repo;
    use std::fs;

    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let run = root.path().join("caller.py");
    let producer = root.path().join("producer.py");
    fs::write(&run, "from producer import read\ndef show(first, second):\n    print(second)\ndef run():\n    show('clean', read())\n").unwrap();
    let data = "def read():\n    token = 'tracked'\n    return token\n";
    fs::write(&producer, data).unwrap();

    let reached = |index: &NavigationIndex, repo: &crate::repo_loader::LoadedRepo| {
        let cpg = index.cpg();
        let roots = cpg.nodes_at("producer.py", 2);
        let view = AstOrderView::new(cpg, &repo.files);
        let trace = cpg.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::On);
        cpg.nodes_at("caller.py", 3)
            .into_iter()
            .any(|node| trace.in_frontier(node))
    };
    let repo = load_repo(root.path()).unwrap();
    let first = NavigationIndex::build_cached_under(&repo, cache.path());
    assert!(reached(&first, &repo));
    let (full, outcome) = NavigationIndex::build_cached_under_observed(&repo, cache.path());
    assert_eq!(outcome, "hit");
    assert!(reached(&full, &repo));

    fs::write(&producer, data.replace("return token", "return 'clean'")).unwrap();
    let repo = load_repo(root.path()).unwrap();
    let (partial, outcome) = NavigationIndex::build_cached_under_observed(&repo, cache.path());
    assert_eq!(outcome, "partial_hit");
    let cold = NavigationIndex::build(&repo);
    let changed = BTreeSet::from(["producer.py".to_string()]);
    let incremental = NavigationIndex::build_incremental_from_previous(&first, &repo, &changed);
    assert!(!reached(&cold, &repo));
    assert_eq!(reached(&incremental, &repo), reached(&cold, &repo));
    assert_eq!(reached(&partial, &repo), reached(&cold, &repo));
}

#[test]
fn direct_go_results_refuse_shadowed_calls_and_dead_returns() {
    let show = "func g(a, b string) {\n    println(b)\n}\n";
    for (producer, outer) in [
        (
            "package main\nfunc f() string {\n    v := \"tracked\"\n    return v\n}\n",
            "func run() {\n    f := func() string { return \"clean\" }\n    g(\"clean\", f())\n}\n",
        ),
        (
            "package main\nfunc f() string {\n    return \"clean\"\n    v := \"tracked\"\n    return v\n}\n",
            "func run() {\n    g(\"clean\", f())\n}\n",
        ),
    ] {
        assert_flow("main.go", Language::Go, &format!("{producer}{show}{outer}"), false);
    }
}

#[test]
fn direct_results_refuse_a_producer_spread_and_an_ambiguous_formal() {
    assert_flow(
        "main.py",
        Language::Python,
        "def f(*args):\n    v = 'tracked'\n    return v\ndef g(a, b):\n    print(b)\ndef run():\n    g('clean', f(*[1]))\n",
        false,
    );
    assert_flow(
        "main.js",
        Language::JavaScript,
        "function f() {\n    const v = 'tracked';\n    return v;\n}\nfunction g(b, b) {\n    console.log(b);\n}\nfunction run() {\n    g(f(), 'clean');\n}\n",
        false,
    );
}
