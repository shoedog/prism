use super::taint_reaches_test::fixture;
use prism::cpg::ReturnFlowMode;
use prism::navigation::types::{QueryError, Reachability};
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::order::AstOrderView;
use prism::reasoning::seeds::{resolve, SeedRole, SeedSpec};
use prism::reasoning::taint_reaches::taint_reaches;
use std::sync::Arc;

fn at(file: &str, line: usize) -> SeedSpec {
    SeedSpec::Loc {
        file: file.into(),
        line,
    }
}

fn line_of(source: &str, text: &str) -> usize {
    source.lines().position(|line| line.trim() == text).unwrap() + 1
}

fn check_source(
    session: &NavigationSession,
    file: &str,
    call: &str,
    name: &str,
    occurrences: usize,
    sinks: &[&str],
) -> Result<(), String> {
    let source = &session.repo.files[file].source;
    let line = line_of(source, call);
    let spec = at(file, line);
    let seeds = resolve(session, std::slice::from_ref(&spec), SeedRole::Source).unwrap();
    let seed = &seeds.seeds[0];
    let cpg = session.index.cpg();
    let projected = cpg.nodes_at(file, line);
    assert!(seed
        .locations
        .windows(2)
        .all(|pair| pair[0].start_byte <= pair[1].start_byte));
    for &node in &seed.nodes {
        assert_ne!(projected.contains(&node), cpg.is_later_argument_read(node));
    }
    let actual: Vec<_> = seed
        .locations
        .iter()
        .filter(|loc| loc.path.base == name)
        .map(|loc| loc.start_byte)
        .collect();
    let start = source.find(call).unwrap();
    let expected: Vec<_> = call
        .match_indices(name)
        .take(occurrences)
        .map(|(offset, _)| start + offset)
        .collect();

    let sinks: Vec<_> = sinks
        .iter()
        .map(|text| at(file, line_of(source, text)))
        .collect();
    let evidence = taint_reaches(session, &[spec], Some(&sinks)).unwrap();
    let reached: Vec<_> = evidence
        .reasoning
        .unwrap()
        .per_sink
        .into_iter()
        .map(|sink| sink.reachability)
        .collect();
    if actual == expected && reached == vec![Reachability::Reached; sinks.len()] {
        Ok(())
    } else {
        Err(format!(
            "{file}: {call}: bytes {actual:?}, expected {expected:?}, sink verdicts {reached:?}"
        ))
    }
}

fn check_repeated_sources(
    session: &NavigationSession,
    file: &str,
    cases: &[(&str, usize, &[&str])],
) {
    let failures: Vec<_> = cases
        .iter()
        .filter_map(|&(call, count, sinks)| {
            check_source(session, file, call, "fs", count, sinks).err()
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn assert_argument_offsets(
    session: &NavigationSession,
    file: &str,
    row: &str,
    name: &str,
    expected: &[usize],
) {
    let source = &session.repo.files[file].source;
    let line = line_of(source, row);
    let mut rows = source.split_inclusive('\n');
    let preceding_bytes: usize = rows.by_ref().take(line - 1).map(str::len).sum();
    let start = preceding_bytes + rows.next().unwrap().find(row).unwrap();
    for role in [SeedRole::Source, SeedRole::Sink] {
        let seeds = resolve(session, &[at(file, line)], role)
            .unwrap_or_else(|error| panic!("{file}: {row}: {role:?} failed to resolve: {error:?}"));
        let actual: Vec<_> = seeds.seeds[0]
            .locations
            .iter()
            .filter(|loc| loc.path.base == name)
            .map(|loc| loc.start_byte - start)
            .collect();
        assert_eq!(actual, expected, "{file}: {row}: {role:?}");
    }
}

#[test]
fn python_reviewer_positional_self_arguments_are_line_seeds() {
    let file = "app.py";
    let source = "def f(a,b):\n    print(a)\n    print(b)\ndef run():\n    f(f, f)\nrun()\n";
    let fixture = fixture(&[(file, source)]);
    let session = &fixture.session;
    let first_arg = source.find("f(f, f)").unwrap() + 2;
    for role in [SeedRole::Source, SeedRole::Sink] {
        let seeds = resolve(session, &[at(file, 5)], role).unwrap();
        let arguments: Vec<_> = seeds.seeds[0]
            .locations
            .iter()
            .filter(|loc| loc.path.base == "f" && loc.start_byte >= first_arg)
            .map(|loc| loc.start_byte)
            .collect();
        assert_eq!(arguments, [first_arg, first_arg + 3], "{role:?}");
    }
}

const PYTHON_SELECTOR: &str = r#"class Item:
    def name(self):
        return ""
def show(a, b, c):
    print(a)
    print(b)
def run():
    item = Item()
    name = input()
    show(name, name, item.name())
    show(
        name, name, item.name())
    show(name,
        name, item.name())
    show(
        name, item.name(), "")
    show("",
        (name), item.name())
    show(a=name, b=name, c=item.name())
    show(a=(name), b=(name), c=item.name())
    show(item.name(), name, name)
    x = name + item.name()
    dict(name=item.name())
    x = {name: item.name()}
"#;

#[test]
fn python_selector_spelling_keeps_both_line_arguments() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    let session = &fixture.session;
    let call = "show(name, name, item.name())";
    assert_argument_offsets(session, file, call, "name", &[5, 11]);
    check_source(session, file, call, "name", 2, &["print(a)", "print(b)"]).unwrap();
    let evidence = taint_reaches(session, &[at(file, 9)], Some(&[at(file, 10)])).unwrap();
    assert_eq!(
        evidence.reasoning.unwrap().reachability,
        Some(Reachability::Reached)
    );
}

#[test]
fn python_continuation_keeps_both_argument_reads() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    assert_argument_offsets(
        &fixture.session,
        file,
        "name, name, item.name())",
        "name",
        &[0, 6],
    );
}

#[test]
fn python_split_arguments_are_line_seeds() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    for (row, offsets) in [("show(name,", &[5][..]), ("name, item.name())", &[0][..])] {
        assert_argument_offsets(&fixture.session, file, row, "name", offsets);
    }
}

#[test]
fn python_single_continuation_argument_is_a_line_seed() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    assert_argument_offsets(
        &fixture.session,
        file,
        r#"name, item.name(), "")"#,
        "name",
        &[0],
    );
    assert_argument_offsets(&fixture.session, file, "(name), item.name())", "name", &[1]);
}

#[test]
fn python_keyword_values_are_line_seeds() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    assert_argument_offsets(
        &fixture.session,
        file,
        "show(a=name, b=name, c=item.name())",
        "name",
        &[7, 15],
    );
}

#[test]
fn python_parenthesized_keyword_value_is_a_line_seed() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    // The graph has an ordinary read for the first value and no later read.
    assert_argument_offsets(
        &fixture.session,
        file,
        "show(a=(name), b=(name), c=item.name())",
        "name",
        &[8],
    );
}

#[test]
fn python_non_argument_names_keep_the_callee_filter() {
    let file = "app.py";
    let fixture = fixture(&[(file, PYTHON_SELECTOR)]);
    for row in [
        "show(item.name(), name, name)",
        "x = name + item.name()",
        "dict(name=item.name())",
        "x = {name: item.name()}",
    ] {
        assert_argument_offsets(&fixture.session, file, row, "name", &[]);
    }
}

const GO_SELECTOR: &str = r#"package p
type obj struct{}
func (o obj) name() string { return "" }
type record struct{ name string }
func show(a, b, c string) {
    println(a)
    println(b)
}
func run(item obj) {
    name := "raw"
    show(name, name, item.name())
    show(
        name, name, item.name())
    show(name,
        name, item.name())
    show(
        name, item.name(), "")
    show("",
        (name), item.name())
    show(item.name(), name, name)
    x := name + item.name()
    y := record{name: item.name()}
    _, _ = x, y
}
"#;

#[test]
fn go_selector_spelling_keeps_both_line_arguments() {
    let file = "app.go";
    let fixture = fixture(&[(file, GO_SELECTOR)]);
    let session = &fixture.session;
    let call = "show(name, name, item.name())";
    assert_argument_offsets(session, file, call, "name", &[5, 11]);
    check_source(
        session,
        file,
        call,
        "name",
        2,
        &["println(a)", "println(b)"],
    )
    .unwrap();
    let source = at(file, line_of(GO_SELECTOR, r#"name := "raw""#));
    let sink = at(file, line_of(GO_SELECTOR, call));
    let evidence = taint_reaches(session, &[source], Some(&[sink])).unwrap();
    assert_eq!(
        evidence.reasoning.unwrap().reachability,
        Some(Reachability::Reached)
    );
}

#[test]
fn go_continuation_keeps_both_argument_reads() {
    let file = "app.go";
    let fixture = fixture(&[(file, GO_SELECTOR)]);
    assert_argument_offsets(
        &fixture.session,
        file,
        "name, name, item.name())",
        "name",
        &[0, 6],
    );
}

#[test]
fn go_split_arguments_are_line_seeds() {
    let file = "app.go";
    let fixture = fixture(&[(file, GO_SELECTOR)]);
    for (row, offsets) in [("show(name,", &[5][..]), ("name, item.name())", &[0][..])] {
        assert_argument_offsets(&fixture.session, file, row, "name", offsets);
    }
}

#[test]
fn go_single_continuation_argument_is_a_line_seed() {
    let file = "app.go";
    let fixture = fixture(&[(file, GO_SELECTOR)]);
    assert_argument_offsets(
        &fixture.session,
        file,
        r#"name, item.name(), "")"#,
        "name",
        &[0],
    );
    assert_argument_offsets(&fixture.session, file, "(name), item.name())", "name", &[1]);
}

#[test]
fn go_non_argument_names_keep_the_callee_filter() {
    let file = "app.go";
    let fixture = fixture(&[(file, GO_SELECTOR)]);
    for row in [
        "show(item.name(), name, name)",
        "x := name + item.name()",
        "y := record{name: item.name()}",
    ] {
        assert_argument_offsets(&fixture.session, file, row, "name", &[]);
    }
}

fn assert_js_line_seeds_match_base(file: &str) {
    let source = r#"function run(item) {
  let name = process.argv[2];
  show(item.name(), name = "public", name);
  console.log(name);
}
"#;
    let fixture = fixture(&[(file, source)]);
    let session = &fixture.session;
    let call = at(file, 3);
    let receiver = source.find("item.name()").unwrap();
    let assignment = source.find(r#"name = "public""#).unwrap();
    for (role, expected) in [
        (SeedRole::Source, &[receiver, receiver, assignment][..]),
        (SeedRole::Sink, &[receiver, receiver][..]),
    ] {
        let seeds = resolve(session, std::slice::from_ref(&call), role).unwrap();
        let offsets: Vec<_> = seeds.seeds[0]
            .locations
            .iter()
            .map(|loc| loc.start_byte)
            .collect();
        assert_eq!(offsets, expected, "{file}: {role:?}");
    }
    // At 4a277c044 the assignment is already a source and reaches console.log.
    let evidence = taint_reaches(session, &[call], Some(&[at(file, 4)])).unwrap();
    assert_eq!(
        evidence.reasoning.unwrap().reachability,
        Some(Reachability::Reached),
        "{file}"
    );
}

#[test]
fn javascript_line_seeds_match_base() {
    assert_js_line_seeds_match_base("app.js");
}

#[test]
fn typescript_line_seeds_match_base() {
    assert_js_line_seeds_match_base("app.ts");
}

#[test]
fn callee_only_name_is_not_a_line_seed() {
    for (file, source, row) in [
        ("app.py", "def run(name):\n    name()\n", "name()"),
        (
            "app.go",
            "package p\nfunc run(name func()) {\n    name()\n}\n",
            "name()",
        ),
        ("app.js", "function run(name) {\n  name();\n}\n", "name();"),
    ] {
        let fixture = fixture(&[(file, source)]);
        for role in [SeedRole::Source, SeedRole::Sink] {
            let result = resolve(&fixture.session, &[at(file, line_of(source, row))], role);
            assert!(
                matches!(result, Err(QueryError::SymbolNotFound { .. })),
                "{file}: {role:?}: {result:?}"
            );
        }
    }
}

#[test]
fn repeated_sanitized_line_sink_preserves_public_verdicts() {
    let file = "app.py";
    let source = r#"import html
def show(a, b):
    print(a)
    print(b)
def run():
    x = input()
    other = input()
    y = html.escape(x)
    show(html.escape(x), y)
    show(y, y)
"#;
    let fixture = fixture(&[(file, source)]);
    let session = &fixture.session;
    assert_argument_offsets(session, file, "show(y, y)", "y", &[5, 8]);
    let sink = at(file, line_of(source, "show(y, y)"));
    for (row, expected) in [
        ("x = input()", Reachability::Sanitized),
        ("other = input()", Reachability::NotReached),
    ] {
        let evidence = taint_reaches(
            session,
            &[at(file, line_of(source, row))],
            Some(std::slice::from_ref(&sink)),
        )
        .unwrap();
        assert_eq!(
            evidence.reasoning.unwrap().reachability,
            Some(expected),
            "{row}"
        );
    }
}

#[test]
fn go_line_source_reaches_repeated_arguments() {
    let file = "app.go";
    let source = r#"package p
func to(a, b, c string) {
    println(a)
    println(b)
    println(c)
}
func pair(a, b string) {
    println(a, 1)
    println(b, 1)
}
func g(nested string) string {
    println(nested)
    return ""
}
type obj struct{}
func (o obj) to(a, b string) {
    println(a, 2)
    println(b, 2)
}
func run(fs string, o obj) {
    pair(fs, fs)
    to(fs, fs, fs)
    pair(fs + "a", fs)
    o.to(fs, fs)
    pair(fs, g(fs))
}
"#;
    let fixture = fixture(&[(file, source)]);
    let cases: &[(&str, usize, &[&str])] = &[
        ("pair(fs, fs)", 2, &["println(a, 1)", "println(b, 1)"]),
        (
            "to(fs, fs, fs)",
            3,
            &["println(a)", "println(b)", "println(c)"],
        ),
        ("pair(fs + \"a\", fs)", 2, &["println(b, 1)"]),
        ("o.to(fs, fs)", 2, &["println(a, 2)", "println(b, 2)"]),
        ("pair(fs, g(fs))", 2, &["println(a, 1)", "println(nested)"]),
    ];
    check_repeated_sources(&fixture.session, file, cases);
}

#[test]
fn python_line_source_reaches_repeated_arguments() {
    let file = "app.py";
    let source = r#"def to(a, b, c):
    print(a)
    print(b)
    print(c)
def pair(a, b):
    print(a, 1)
    print(b, 1)
def g(nested):
    print(nested)
    return ""
class Obj:
    def to(self, a, b):
        print(a, 2)
        print(b, 2)
def run(fs):
    o = Obj()
    pair(fs, fs)
    to(fs, fs, fs)
    pair(fs + "a", fs)
    o.to(fs, fs)
    pair(b=fs, a=fs)
    pair(fs, g(fs))
"#;
    let fixture = fixture(&[(file, source)]);
    let cases: &[(&str, usize, &[&str])] = &[
        ("pair(fs, fs)", 2, &["print(a, 1)", "print(b, 1)"]),
        ("to(fs, fs, fs)", 3, &["print(a)", "print(b)", "print(c)"]),
        ("pair(fs + \"a\", fs)", 2, &["print(b, 1)"]),
        ("o.to(fs, fs)", 2, &["print(a, 2)", "print(b, 2)"]),
        ("pair(b=fs, a=fs)", 2, &["print(a, 1)", "print(b, 1)"]),
        ("pair(fs, g(fs))", 2, &["print(a, 1)", "print(nested)"]),
    ];
    check_repeated_sources(&fixture.session, file, cases);
}

#[test]
fn javascript_line_source_still_reaches_both_arguments() {
    let file = "app.js";
    let fixture = fixture(&[(file, "function to(a, b) {\n  console.log(a);\n  console.log(b);\n}\nfunction run(fs) {\n  to(fs, fs);\n}\n")]);
    check_source(
        &fixture.session,
        file,
        "to(fs, fs);",
        "fs",
        2,
        &["console.log(a);", "console.log(b);"],
    )
    .unwrap();
}

#[test]
fn python_line_sources_keep_callee_filter_and_distinct_values() {
    let file = "app.py";
    let source = "def to(a, b):\n    print(a)\n    print(b)\ndef run(f, x, y):\n    f(x)\n    f(f)\n    to(x, y)\n";
    let fixture = fixture(&[(file, source)]);
    for (line, expected) in [(5, vec!["x"]), (6, vec!["f"]), (7, vec!["x", "y"])] {
        let seeds = resolve(&fixture.session, &[at(file, line)], SeedRole::Source).unwrap();
        let names: Vec<_> = seeds.seeds[0]
            .locations
            .iter()
            .map(|loc| loc.path.base.as_str())
            .collect();
        assert_eq!(names, expected);
    }
    check_source(
        &fixture.session,
        file,
        "to(x, y)",
        "x",
        1,
        &["print(a)", "print(b)"],
    )
    .unwrap();
}

#[test]
fn go_symbol_source_still_starts_at_the_parameter() {
    let file = "app.go";
    let fixture = fixture(&[(file, "package p\nfunc to(a, b string) {\n    println(a)\n    println(b)\n}\nfunc run(fs string) {\n    to(fs, fs)\n}\n")]);
    let spec = SeedSpec::Symbol {
        name: "run".into(),
        file: Some(file.into()),
    };
    let seeds = resolve(
        &fixture.session,
        std::slice::from_ref(&spec),
        SeedRole::Source,
    )
    .unwrap();
    let [parameter] = seeds.seeds[0].locations.as_slice() else {
        panic!("expected one formal")
    };
    assert_eq!((parameter.path.base.as_str(), parameter.line), ("fs", 6));
    let evidence =
        taint_reaches(&fixture.session, &[spec], Some(&[at(file, 3), at(file, 4)])).unwrap();
    assert!(evidence
        .reasoning
        .unwrap()
        .per_sink
        .iter()
        .all(|sink| sink.reachability == Reachability::Reached));
}

#[test]
fn line_sink_counts_a_later_read_when_the_first_is_excluded() {
    let file = "app.py";
    let source = "def clean(value): return ''\ndef to(a, b):\n    print(a)\n    print(b)\ndef run():\n    x = 'raw'\n    to(clean(x), x)\n";
    let fixture = fixture(&[(file, source)]);
    let session = &fixture.session;
    let cpg = session.index.cpg();
    let root = resolve(session, &[at(file, 6)], SeedRole::Source)
        .unwrap()
        .seeds[0]
        .nodes[0];
    let projected = cpg
        .nodes_at(file, 7)
        .into_iter()
        .find(|&node| {
            cpg.to_var_location(node)
                .is_some_and(|loc| loc.path.base == "x")
        })
        .unwrap();
    let later = cpg
        .node_indices()
        .find(|&node| cpg.is_later_argument_read(node))
        .expect("the graph must publish the later read");
    assert_eq!(
        cpg.to_var_location(later).unwrap().start_byte,
        source.rfind('x').unwrap()
    );
    let order = AstOrderView::new(cpg, &session.repo.files);
    let trace = cpg.taint_trace_nodes_excluding_with_mode(
        &[root],
        Some(&order),
        &[(root, projected)].into(),
        ReturnFlowMode::On,
    );
    let reached = &trace.frontier_by_root[&root];
    assert!(!reached.contains(&projected));
    assert!(
        reached.contains(&later),
        "later read is reached after the exclusion"
    );
    let sinks = resolve(session, &[at(file, 7)], SeedRole::Sink).unwrap();
    assert_eq!(sinks.seeds[0].nodes, vec![projected, later]);
}

#[test]
fn line_source_answer_survives_a_full_cache_hit() {
    let fixture = fixture(&[
        ("app.py", "def to(a, b):\n    print(a)\n    print(b)\ndef run(fs):\n    to(fs, fs)\n"),
        ("app.go", "package p\nfunc to(a, b string) {\n    println(a)\n    println(b)\n}\nfunc run(fs string) {\n    to(fs, fs)\n}\n"),
    ]);
    let cold = &fixture.session;
    let base = tempfile::tempdir().unwrap();
    let (_, outcome) = NavigationIndex::build_cached_under_observed(&cold.repo, base.path());
    assert_eq!(outcome, "miss");
    let (index, outcome) = NavigationIndex::build_cached_under_observed(&cold.repo, base.path());
    assert_eq!(outcome, "hit");
    let warm = NavigationSession {
        repo: Arc::clone(&cold.repo),
        index: Arc::new(index),
    };
    let mut failures = Vec::new();
    for (file, call_line, sink_lines, sink_text) in [
        ("app.py", 5, [2, 3], ["print(a)", "print(b)"]),
        ("app.go", 7, [3, 4], ["println(a)", "println(b)"]),
    ] {
        let answer = |session| {
            let evidence = taint_reaches(
                session,
                &[at(file, call_line)],
                Some(&sink_lines.map(|line| at(file, line))),
            )
            .unwrap();
            serde_json::to_value(evidence).unwrap()
        };
        assert_eq!(answer(cold), answer(&warm), "{file}");
        if let Err(failure) = check_source(&warm, file, "to(fs, fs)", "fs", 2, &sink_text) {
            failures.push(failure);
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
