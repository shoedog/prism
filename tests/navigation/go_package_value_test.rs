//! What navigation says of a caller that is the value of a package-level Go `var`: it is named
//! after the variable, and it is no callable.

use super::js_constructor_support::session;
use prism::anon_owner::{is_anonymous_owner_name, is_package_value_owner_name};
use prism::navigation::types::{QueryError, Reason, SymbolRef};
use prism::navigation::{module_graph, queries, render, NavigationSession};

const APP: &str =
    "package p\n\nimport \"example/q\"\n\nvar cfg = 1\n\nvar Default = build(cfg)\n\n\
    var client, err = q.Dial(\n\tserve(),\n)\n\nvar _ = register(func() { serve() })\n";
const LIB: &str =
    "package p\n\nfunc build(n int) int { return n }\n\nfunc serve() int { return 1 }\n\n\
    func register(f func()) bool { return f != nil }\n";
const Q: &str = "package q\n\nfunc Dial(n int) (int, error) { return n, nil }\n";

fn repo() -> NavigationSession {
    session(&[
        ("go.mod", "module example\n\ngo 1.22\n"),
        ("app.go", APP),
        ("lib.go", LIB),
        ("q/q.go", Q),
    ])
}

/// `name lines called-by@line` of each item.
fn callers(s: &NavigationSession, symbol: &str) -> Vec<String> {
    let found = queries::callers(s, Some(symbol), None, None, 2).unwrap();
    let rows = found.items.iter().map(|item| {
        let Some(SymbolRef::Function { name, file, .. }) = &item.symbol else {
            panic!("{item:?}")
        };
        let (from, to) = (item.location.start_line, item.location.end_line);
        let Some(Reason::CalledBy {
            caller,
            call_site_line,
        }) = item.why.first()
        else {
            panic!("{item:?}")
        };
        assert_eq!(caller, name);
        format!("{file}:{from}-{to} {name} calls at {call_site_line}")
    });
    rows.collect()
}

#[test]
fn callers_name_the_variable() {
    let s = repo();
    let evidence = queries::callers(&s, Some("build"), None, None, 1).unwrap();
    assert!(render::render(&evidence, "text").contains("app.go:7-7  var Default  "));
    let json: serde_json::Value = serde_json::from_str(&render::render(&evidence, "json")).unwrap();
    assert_eq!(
        json["items"][0]["symbol"]["Function"]["name"],
        "var Default"
    );
    assert_eq!(callers(&s, "build"), ["app.go:7-7 var Default calls at 7"]);
    let dial = ["app.go:9-11 var client, err calls at 9"];
    assert_eq!(callers(&s, "Dial"), dial);
    assert_eq!(callers(&s, "register"), ["app.go:13-13 var _ calls at 13"]);
    let serve = [
        "app.go:13-13 <anon@13:18> calls at 13",
        "app.go:9-11 var client, err calls at 10",
    ];
    let mut said = callers(&s, "serve");
    said.sort();
    assert_eq!(said, serve);
}

/// The repo map had no edge from `app.go` to `lib.go`: only values call across the two files.
#[test]
fn a_value_is_part_of_the_graphs_of_calls_and_files() {
    let s = repo();
    let ego = queries::ego_graph(&s, Some("build"), None, None, 1, &["Call", "Return"]).unwrap();
    assert!(render::render(&ego, "text").contains("app.go:7 (var Default)"));
    let map = module_graph::repo_map(&s).graph.unwrap();
    let file = |at: usize| map.nodes[at].location.file.as_str();
    let edges: Vec<_> = map
        .edges
        .iter()
        .map(|e| (file(e.from), file(e.to)))
        .collect();
    assert_eq!(edges, [("app.go", "lib.go"), ("app.go", "q/q.go")]);
}

#[test]
fn call_graph_function_at_ignores_package_values() {
    let s = repo();
    let graph = s.index.call_graph();
    for line in [7, 9, 10, 11] {
        assert_eq!(graph.function_at("app.go", line), None, "line {line}");
    }
    assert_eq!(
        graph.function_at("app.go", 13).unwrap().name,
        "<anon@13:18>"
    );
    assert_eq!(graph.function_at("lib.go", 3).unwrap().name, "build");
}

#[test]
fn cpg_function_at_ignores_package_values_in_both_modes() {
    let s = repo();
    let cpg = s.index.cpg();
    for line in [7, 9, 10, 11] {
        assert_eq!(cpg.function_at("app.go", line), None, "line {line}");
        assert_eq!(
            cpg.function_at_including_anonymous("app.go", line),
            None,
            "line {line}"
        );
    }
    assert!(cpg.function_at("app.go", 13).is_none());
    let (_, literal) = cpg.function_at_including_anonymous("app.go", 13).unwrap();
    assert_eq!(literal.name, "<anon@13:18>");
    assert_eq!(cpg.function_at("lib.go", 3).unwrap().1.name, "build");
}

/// A line of a value is in no callable, as before, and a symbol cannot name one.
#[test]
fn a_value_is_no_seed() {
    let s = repo();
    for line in [5, 7, 9, 10] {
        let at = format!("app.go:{line}");
        let found = queries::callees(&s, None, None, Some(&at), 1);
        let none = matches!(found, Err(QueryError::NoEnclosingCallable { .. }));
        assert!(none, "{line}: {found:?}");
        assert!(s
            .index
            .enclosing_function_including_anonymous("app.go", line)
            .is_none());
        assert!(queries::nodes_at(&s, "app.go", line).items.is_empty());
    }
    // The literal of line 13 is a callable without a name.
    let found = queries::callees(&s, None, None, Some("app.go:13"), 1);
    let unnamed = matches!(found, Err(QueryError::NoNamedEnclosingCallable { .. }));
    assert!(unnamed, "{found:?}");
    for symbol in ["var Default", "Default"] {
        let found = queries::callees(&s, Some(symbol), None, None, 1);
        let unknown = matches!(found, Err(QueryError::SymbolNotFound { .. }));
        assert!(unknown, "{symbol}: {found:?}");
    }
    let found = queries::callees(&s, Some("var Default"), None, None, 1);
    let said = format!("{found:?}");
    assert!(
        said.contains("the value of a package-level variable"),
        "{said}"
    );
}

#[test]
fn the_name_is_no_name_of_a_function() {
    for (name, value) in [
        ("var Default", true),
        ("var a, b", true),
        ("<anon@3:4>", false),
    ] {
        assert!(is_anonymous_owner_name(name), "{name}");
        assert_eq!(is_package_value_owner_name(name), value, "{name}");
    }
    for name in ["Default", "var", "<module>", "<var x>", "\"var x\""] {
        assert!(!is_anonymous_owner_name(name), "{name}");
    }
}
