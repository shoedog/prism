use super::*;
use crate::languages::Language;

const GRAMMARS: [(&str, Language); 3] = [
    ("t.js", Language::JavaScript),
    ("t.ts", Language::TypeScript),
    ("t.tsx", Language::Tsx),
];

fn parse(path: &str, source: &str, language: Language) -> ParsedFile {
    ParsedFile::parse(path, source, language).unwrap()
}

/// The certificate of the first function of `source`.
fn graph_of(parsed: &ParsedFile) -> Result<JsGraph, &'static str> {
    certify(parsed, parsed.all_functions()[0], 4096)
}

fn refusal(source: &str) -> Option<&'static str> {
    graph_of(&parse("t.js", source, Language::JavaScript)).err()
}

fn refusal_ts(source: &str) -> Option<&'static str> {
    graph_of(&parse("t.ts", source, Language::TypeScript)).err()
}

/// Every edge as the text of its two nodes, `entry` for the entry.
fn edges(source: &str) -> Vec<(String, String)> {
    let mut all = None;
    for (path, language) in GRAMMARS {
        let parsed = parse(path, source, language);
        let graph = graph_of(&parsed).unwrap();
        let text = |node: usize| {
            let JsNode { start, end, .. } = graph.nodes[node];
            if node == ENTRY {
                "entry".to_owned()
            } else {
                source[start..end].to_owned()
            }
        };
        let mut out = Vec::new();
        for (from, successors) in graph.successors.iter().enumerate() {
            out.extend(successors.iter().map(|&to| (text(from), text(to))));
        }
        assert!(all.as_ref().is_none_or(|old| old == &out), "{path}");
        all = Some(out);
    }
    all.unwrap()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|&(a, b)| (a.to_owned(), b.to_owned()))
        .collect()
}

#[test]
fn a_switch_tests_its_cases_in_turn_and_default_comes_last() {
    let source = "function f(v) {\n  switch (v) {\n    case a: p();\n      break;\n    case b: q();\n    default: r();\n      break;\n    case c:\n  }\n  s();\n}\n";
    assert_eq!(
        edges(source),
        pairs(&[
            ("entry", "(v)"),
            ("(v)", "a"),
            ("a", "b"),
            ("a", "p();"),
            ("b", "c"),
            ("b", "q();"),
            // the last test: the empty clause falls out, else `default`, wherever it stands
            ("c", "r();"),
            ("c", "s();"),
            ("p();", "break;"),
            ("break;", "s();"),
            ("q();", "r();"),
            ("r();", "break;"),
            ("break;", "s();"),
        ])
    );
}

#[test]
fn a_switch_without_default_leaves_after_the_last_test() {
    let source = "function f(v) {\n  switch (v) {\n    case a:\n    case b: p();\n  }\n  s();\n}\n";
    assert_eq!(
        edges(source),
        pairs(&[
            ("entry", "(v)"),
            ("(v)", "a"),
            ("a", "b"),
            ("a", "p();"),
            ("b", "p();"),
            ("b", "s();"),
            ("p();", "s();"),
        ])
    );
}

#[test]
fn a_switch_with_only_a_default_runs_it() {
    let source = "function f(v) {\n  switch (v) {\n    default: p();\n  }\n  s();\n}\n";
    assert_eq!(
        edges(source),
        pairs(&[("entry", "(v)"), ("(v)", "p();"), ("p();", "s();")])
    );
}

#[test]
fn if_label_return_and_nodes_without_a_successor() {
    let source = "function f(v) {\n  out: {\n    if (v) break out; else if (w) return 1;\n    p();\n  }\n  throw s();\n  t();\n}\n";
    assert_eq!(
        edges(source),
        pairs(&[
            ("entry", "(v)"),
            ("(v)", "break out;"),
            ("(v)", "(w)"),
            ("break out;", "throw s();"),
            ("(w)", "return 1;"),
            ("(w)", "p();"),
            ("p();", "throw s();"),
        ])
    );
}

#[test]
fn a_declarator_is_a_node_and_declarations_without_code_are_none() {
    let source = "function f(v) {\n  let a = 1, b;\n  ;\n  // c\n  function g() { for (;;) {} }\n  class C {}\n  var d;\n}\n";
    assert_eq!(
        edges(source),
        pairs(&[
            ("entry", "a = 1"),
            ("a = 1", "b"),
            ("b", "class C {}"),
            ("class C {}", "d"),
        ])
    );
    let typed = "function f(v) {\n  interface I {}\n  type T = number;\n  declare const e: number;\n  p();\n}\n";
    let parsed = parse("t.ts", typed, Language::TypeScript);
    let graph = graph_of(&parsed).unwrap();
    assert_eq!(graph.nodes.len(), 2);
}

#[test]
fn node_at_is_none_between_nodes() {
    let source = "function f(v) {\n  if (v) p();\n  q();\n}\n";
    let parsed = parse("t.js", source, Language::JavaScript);
    let graph = graph_of(&parsed).unwrap();
    let at = |text: &str| source.find(text).unwrap();
    let start = at("(v) p");
    let condition = graph.node_at(start).unwrap();
    assert_eq!(graph.nodes[condition].start, start);
    assert_eq!(graph.node_at(start + 2), Some(condition));
    // the end is not part of the node, nor is the space behind it, the formal or the head
    assert_eq!(graph.node_at(start + 3), None);
    assert_eq!(graph.node_at(at("v)")), None);
    assert_eq!(graph.node_at(0), None);
    assert_eq!(graph.node_at(source.len() - 1), None);
    assert_ne!(graph.node_at(at("p();")), graph.node_at(at("q();")));
    assert!(graph.node_at(at("q();")).is_some());
}

#[test]
fn each_refusal_has_its_reason() {
    let body = |text: &str| format!("function f(v) {{\n  {text}\n}}\n");
    for (text, reason) in [
        ("for (;;) {}", "loop"),
        ("for (const k of v) {}", "loop"),
        ("for (const k in v) {}", "loop"),
        ("while (v) {}", "loop"),
        ("do p(); while (v);", "loop"),
        ("try { p(); } catch {}", "try"),
        ("if (false) p();", "literal_test"),
        ("if (0) p();", "literal_test"),
        ("if ('a') p();", "literal_test"),
        ("if (`a`) p();", "literal_test"),
        ("if (null) p();", "literal_test"),
        ("if (undefined) p();", "literal_test"),
        ("if (/a/) p();", "literal_test"),
        ("if ({}) p();", "literal_test"),
        ("if (!0) p();", "literal_test"),
        ("if (!!(v && false)) p();", "literal_test"),
        ("if ((v || 'a')) p();", "literal_test"),
        ("if (false ?? v) p();", "literal_test"),
        ("if (p(), true) q();", "literal_test"),
        ("if (void p()) q();", "literal_test"),
        ("if (v) p(); else if (true) q();", "literal_test"),
        ("class C { static { p(); } }", "static_block"),
        ("const C = class { static { p(); } };", "static_block"),
        ("break;", "jump"),
        ("continue;", "jump"),
        ("a: p(); break a;", "jump"),
        ("debugger;", "debugger"),
        ("eval(v);", "dynamic_scope"),
        ("with (v) p();", "dynamic_scope"),
        ("p(arguments);", "dynamic_scope"),
        ("if (;", "syntax_error"),
        // the first in source order
        ("while (v) {} try {} catch {}", "loop"),
        ("try {} catch {} while (v) {}", "try"),
        ("if (v) p(); debugger; while (v) {}", "debugger"),
        // and these come before any of them
        ("while (v) {} eval(v);", "dynamic_scope"),
    ] {
        assert_eq!(refusal(&body(text)), Some(reason), "{text}");
    }
    for (text, reason) in [
        ("enum E { A }", "enum"),
        ("namespace N { export const a = 1; }", "namespace"),
        ("module M {}", "namespace"),
        ("import A = B.C;", "unknown_statement"),
        ("if (false as boolean) p();", "literal_test"),
        ("if (null!) p();", "literal_test"),
    ] {
        assert_eq!(refusal_ts(&body(text)), Some(reason), "{text}");
    }
    assert_eq!(
        refusal("const f = (v) => v + 1;\n"),
        Some("expression_body")
    );
}

#[test]
fn free_tests_and_code_of_other_functions_are_not_refused() {
    for text in [
        "if (v === 1) p();",
        "if (v && w) p();",
        "if (x = 6) p();",
        "if (`${v}`) p();",
        "if (-v) p();",
        "switch (v) { case 1: break; case 'a': p(); }",
        "const g = () => { for (;;) {} };",
        "class C { m() { try {} catch {} } }",
        "const b = v ? 1 : 2;",
        "a: b: { break a; }",
        "a: switch (v) { case 1: break a; case 2: break; }",
    ] {
        let source = format!("function f(v, w, x) {{\n  {text}\n}}\n");
        assert_eq!(refusal(&source), None, "{text}");
    }
}

#[test]
fn a_function_over_the_node_limit_is_refused() {
    let parsed = parse(
        "t.js",
        "function f() {\n  p();\n  q();\n}\n",
        Language::JavaScript,
    );
    let owner = parsed.all_functions()[0];
    assert_eq!(certify(&parsed, owner, 2).err(), Some("too_many_nodes"));
    assert_eq!(
        certify(&parsed, owner, 3).map(|g| g.nodes.len()).ok(),
        Some(3)
    );
}

#[test]
fn statements_nested_past_the_limit_are_refused() {
    let deep = |levels: usize| {
        let open = "{ if (v) ".repeat(levels);
        format!(
            "function f(v) {{\n  {open}p();{}\n}}\n",
            " }".repeat(levels)
        )
    };
    assert_eq!(refusal(&deep(20)), None);
    assert_eq!(refusal(&deep(150)), Some("too_deep"));
    assert_eq!(refusal(&deep(300)), Some("too_much_syntax"));
    // a long `else if` chain is not nesting
    let chain = "if (v) p(); else ".repeat(600);
    assert_eq!(
        refusal(&format!("function f(v) {{\n  {chain}q();\n}}\n")),
        None
    );
}

#[test]
fn round1_cheap_constant_tests() {
    for test in [
        "if (typeof v) p();",
        "if (new Foo()) p();",
        "if (class {}) p();",
        "if (() => {}) p();",
        "if (function() {}) p();",
        "if (`p${v}`) p();",
        "const y = false ? v : 0;",
        "false && v;",
        "true || v;",
    ] {
        assert_eq!(
            refusal(&format!("function f(v) {{ {test} }}")),
            Some("literal_test"),
            "{test}"
        );
    }
    assert_eq!(
        refusal("function f(v) { switch (true) { case v > 0: p(); } }"),
        None
    );
}

#[test]
fn round1_parameter_static_blocks() {
    assert_eq!(
        refusal("function f(v = class { static {} }) {}"),
        Some("static_block")
    );
}

#[test]
fn logical_tests_distinguish_fixed_outcomes_from_free_fallbacks() {
    for (test, expected) in [
        ("(x ?? true) ? p() : q();", None),
        ("(x ?? false) && p();", None),
        ("(x ?? '') || p();", None),
        ("x || '' || y;", None),
        ("if (x && true) p();", None),
        ("if (x && 1) p();", None),
        ("if (null ?? x) p();", None),
        ("if ((void p()) ?? x) p();", None),
        ("if (!(p(), x || '')) p();", None),
        ("if ((x && false) ?? true) p();", None),
        ("if (false && x) p();", Some("literal_test")),
        ("if (x && false) p();", Some("literal_test")),
        ("if (true || x) p();", Some("literal_test")),
        ("if (x || true) p();", Some("literal_test")),
        ("if (0 ?? x) p();", Some("literal_test")),
        ("if (null ?? false) p();", Some("literal_test")),
        ("if ((x && false) ?? 0) p();", Some("literal_test")),
        ("if ((x && false) ?? null) p();", Some("literal_test")),
        ("if (!(p(), x && 0)) p();", Some("literal_test")),
        ("if (!+1) p();", Some("literal_test")),
        ("if ((x && +1) ?? false) p();", Some("literal_test")),
        ("if (x || typeof y) p();", Some("literal_test")),
        ("if (x && void y) p();", Some("literal_test")),
        ("if (x && NaN) p();", Some("literal_test")),
        ("if (x || Infinity) p();", Some("literal_test")),
        ("if (x || 0x1n) p();", Some("literal_test")),
        ("if (x && 1e-4000) p();", Some("literal_test")),
        ("if (x && '') p();", Some("literal_test")),
        ("if (x && '\\\n') p();", Some("literal_test")),
        ("if (x || '\\n') p();", Some("literal_test")),
        ("if (x || 'a') p();", Some("literal_test")),
    ] {
        let source = format!("function f(x, y) {{ {test} }}");
        assert_eq!(refusal(&source), expected, "{test}");
    }
}

#[test]
fn round1_syntax_work_is_bounded_before_name_collection() {
    let array = format!("function f() {{ return [{}]; }}", "0,".repeat(60_000));
    assert_eq!(refusal(&array), Some("too_much_syntax"));
    let nested = format!(
        "function f() {{ return {}x{}; }}",
        "(".repeat(600),
        ")".repeat(600)
    );
    assert_eq!(refusal(&nested), Some("too_much_syntax"));
}

#[test]
fn a_logical_left_operand_that_always_evaluates_the_right_is_admitted() {
    for test in [
        "if (typeof x && p(y)) q();",
        "false || p(y);",
        "true && p(y);",
    ] {
        let source = format!("function f(x, y) {{ {test} }}");
        assert_eq!(refusal(&source), None, "{test}");
    }
}

#[test]
fn an_unbound_undefined_fallback_has_no_skipped_binding_read() {
    assert_eq!(
        refusal_ts(
            "function f(value: string) { return value || ([value] as string[]) || undefined; }"
        ),
        None
    );
    assert_eq!(
        refusal_ts("function f(value: string, undefined: string) { return value || ([value] as string[]) || undefined; }"),
        Some("literal_test")
    );
}
