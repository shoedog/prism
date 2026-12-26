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
    assert_flow_between(
        file,
        &[(file, language, source)],
        file,
        file,
        "(b)",
        expected,
    );
}

fn assert_flow_between(
    case: &str,
    sources: &[(&str, Language, &str)],
    producer: &str,
    consumer: &str,
    sink: &str,
    expected: bool,
) -> CodePropertyGraph {
    let files = sources
        .iter()
        .map(|&(file, language, source)| {
            let parsed = ParsedFile::parse(file, source, language).unwrap();
            assert_eq!(parsed.parse_error_count, 0, "{case}: {file}");
            (file.to_string(), parsed)
        })
        .collect();
    let graph = CodePropertyGraph::build(&files);
    let view = AstOrderView::new(&graph, &files);
    let line = |file, marker| {
        let source = sources.iter().find(|entry| entry.0 == file).unwrap().2;
        1 + source
            .lines()
            .position(|line| line.contains(marker))
            .unwrap()
    };
    let roots = graph.nodes_at(producer, line(producer, "tracked"));
    let sinks = graph.nodes_at(consumer, line(consumer, sink));
    assert!(!roots.is_empty() && !sinks.is_empty(), "{case}");
    let off = graph.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::Off);
    assert!(!sinks.iter().any(|&sink| off.in_frontier(sink)), "{case}");
    let on = graph.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::On);
    let witness = sinks.iter().find_map(|&sink| {
        roots.iter().find_map(|&root| {
            let path = on.witness_hops(root, sink);
            (!path.is_empty()).then_some(path)
        })
    });
    assert_eq!(witness.is_some(), expected, "{case}");
    if let Some(path) = witness {
        let crossings: Vec<_> = path
            .iter()
            .map(|hop| hop.2)
            .filter(|r| matches!(r, Relation::ReturnFlow | Relation::CallDescent))
            .collect();
        assert_eq!(
            crossings,
            [Relation::CallDescent, Relation::ReturnFlow],
            "{case}"
        );
    }
    graph
}

#[test]
fn direct_result_crossing_evidence_names_the_inner_and_outer_calls() {
    let file = "main.py";
    let source = "def read():\n    token = 'tracked'\n    return token\n\ndef show(a, b):\n    print(b)\n\ndef run():\n    show('clean', read())\n\nrun()\n";
    let files = BTreeMap::from([(
        file.into(),
        ParsedFile::parse(file, source, Language::Python).unwrap(),
    )]);
    let graph = CodePropertyGraph::build(&files);
    let view = AstOrderView::new(&graph, &files);
    let roots = graph.nodes_at(file, 2);
    let trace = graph.taint_trace_nodes_with_mode(&roots, Some(&view), ReturnFlowMode::On);
    let witness = graph
        .nodes_at(file, 6)
        .into_iter()
        .flat_map(|sink| roots.iter().map(move |&root| (root, sink)))
        .map(|(root, sink)| trace.witness_hops(root, sink))
        .find(|hops| !hops.is_empty())
        .expect("read's value reaches show");
    let sites: Vec<_> = witness
        .into_iter()
        .filter(|hop| matches!(hop.2, Relation::CallDescent | Relation::ReturnFlow))
        .map(|(from, to, relation)| {
            let site = graph
                .ledger_site(from, to, relation, None)
                .unwrap()
                .location;
            (relation, &source[site.start_byte..site.end_byte], site.slot)
        })
        .collect();
    assert_eq!(
        sites,
        [
            (Relation::CallDescent, "show('clean', read())", Some(1)),
            (Relation::ReturnFlow, "read()", Some(0)),
        ],
    );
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

#[test]
fn direct_results_distinguish_fixed_defaults_from_rest_and_spread() {
    let read = "function read() {\n    const token = 'tracked';\n    return token;\n}\n";
    for (case, formal, call, expected) in [
        ("fixed default", "b = 'default'", "show(read())", true),
        ("rest formal", "...b", "show(read())", false),
        ("outer spread", "b", "show(read(), ...[])", false),
    ] {
        let source = format!(
            "{read}function show({formal}) {{\n    console.log(b);\n}}\n\
             function run() {{\n    {call};\n}}\nrun();\n"
        );
        assert_flow_between(
            case,
            &[("main.js", Language::JavaScript, &source)],
            "main.js",
            "main.js",
            "console.log",
            expected,
        );
    }
}

#[test]
fn direct_results_distinguish_generator_bodies_from_nested_generators() {
    let js = r#"function* read() {
    const token = 'tracked';
    yield 'clean';
    return token;
}
function show(b) {
    console.log(b.next().value);
}
function run() {
    show(read());
}
run();
"#;
    assert_flow_between(
        "JS generator",
        &[("main.js", Language::JavaScript, js)],
        "main.js",
        "main.js",
        "console.log",
        false,
    );
    for (case, body, print, expected) in [
        (
            "Python generator",
            "    yield 'clean'\n",
            "print(next(b))",
            false,
        ),
        (
            "nested Python generator",
            "    def generate():\n        yield 'clean'\n",
            "print(b)",
            true,
        ),
    ] {
        let source = format!(
            "def read():\n    token = 'tracked'\n{body}    return token\n\
             def show(b):\n    {print}\ndef run():\n    show(read())\nrun()\n"
        );
        assert_flow_between(
            case,
            &[("main.py", Language::Python, &source)],
            "main.py",
            "main.py",
            print,
            expected,
        );
    }
}

#[test]
fn direct_go_results_distinguish_one_named_result_from_a_tuple() {
    for (signature, returned, formals, expected) in [
        ("(value string)", "token", "b string", true),
        (
            "(string, string)",
            "token, \"clean\"",
            "b, other string",
            false,
        ),
        (
            "(value, other string)",
            "token, \"clean\"",
            "b, other string",
            false,
        ),
    ] {
        let source = format!(
            "package main\nfunc read() {signature} {{\n    token := \"tracked\"\n    return {returned}\n}}\n\
             func show({formals}) {{\n    println(b)\n}}\nfunc main() {{\n    show(read())\n}}\n"
        );
        assert_flow_between(
            signature,
            &[("main.go", Language::Go, &source)],
            "main.go",
            "main.go",
            "println",
            expected,
        );
    }
}

#[test]
fn direct_python_results_refuse_a_decorated_producer() {
    let source = r#"def replace(fn):
    def clean():
        return 'clean'
    return clean

@replace
def read():
    token = 'tracked'
    return token

def show(b):
    print(b)

def run():
    show(read())

run()
"#;
    assert_flow("main.py", Language::Python, source, false);
}

#[test]
fn direct_python_results_require_the_imported_name_to_stay_bound() {
    let library = "def read():\n    token = 'tracked'\n    return token\n";
    for (case, rebind, expected) in [
        ("unwritten import", "", true),
        (
            "rebound import",
            "if True:\n    def read():\n        return 'clean'\n",
            false,
        ),
    ] {
        let source = format!(
            "from library import read\n{rebind}def show(b):\n    print(b)\n\
             def run():\n    show(read())\nrun()\n"
        );
        assert_flow_between(
            case,
            &[
                ("main.py", Language::Python, &source),
                ("library.py", Language::Python, library),
            ],
            "library.py",
            "main.py",
            "print(b)",
            expected,
        );
    }
}

#[test]
fn direct_js_results_require_the_spelled_namespace_export() {
    let source = r#"import * as api from './library.js';
function show(b) {
    console.log(b);
}
function run() {
    show(api.read());
}
run();
"#;
    for (export, expected) in [("read", true), ("clean as read", false)] {
        let library = format!(
            "function read() {{\n    const token = 'tracked';\n    return token;\n}}\n\
             function clean() {{ return 'clean'; }}\nexport {{ {export} }};\n"
        );
        assert_flow_between(
            export,
            &[
                ("main.js", Language::JavaScript, source),
                ("library.js", Language::JavaScript, &library),
            ],
            "library.js",
            "main.js",
            "console.log",
            expected,
        );
    }
}

#[test]
fn direct_python_results_refuse_several_possible_methods() {
    let source = r#"class Tracked:
    def read(self):
        token = 'tracked'
        return token

class Clean:
    def read(self):
        return 'clean'

def show(b):
    print(b)

def run(reader):
    show(reader.read())

run(Clean())
"#;
    let graph = assert_flow_between(
        "several method candidates",
        &[("main.py", Language::Python, source)],
        "main.py",
        "main.py",
        "print(b)",
        false,
    );
    let site = graph
        .call_graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == "run" && site.callee_name == "read")
        .unwrap();
    assert_eq!(
        graph
            .call_graph
            .resolve_call_site_binding(site)
            .resolved
            .len(),
        2
    );
}

#[test]
fn direct_python_results_follow_proved_class_descriptors() {
    for (decorator, signature, answer) in [
        ("classmethod", "receiver, payload", "payload"),
        ("staticmethod", "self", "self"),
    ] {
        let target = format!(
            "class C:\n    @{decorator}\n    def m({signature}):\n        print({answer})\n"
        );
        let caller = "from model import C\ndef read():\n    v = 'tracked'\n    return v\ndef run():\n    C.m(read())\n";
        assert_flow_between(
            decorator,
            &[
                ("app.py", Language::Python, caller),
                ("model.py", Language::Python, &target),
            ],
            "app.py",
            "model.py",
            "print(",
            true,
        );
    }
}

#[test]
fn direct_python_results_refuse_generator_expression_arguments() {
    let read = "def read(ignored=None):\n    token = 'tracked'\n    return token\n";
    for (call, sink) in [
        ("show(read() for i in [0])", "print(next(b))"),
        ("show(read(i for i in [0]))", "print(b)"),
    ] {
        let source = format!("{read}def show(b):\n    {sink}\ndef run():\n    {call}\nrun()\n");
        assert_flow_between(
            call,
            &[("main.py", Language::Python, &source)],
            "main.py",
            "main.py",
            sink,
            false,
        );
    }
}
