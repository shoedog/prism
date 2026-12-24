//! One row per point of the owner certificate, with its nearest admitted form, and the edges of every
//! statement kind. The whole fixtures are compared in the cli test `py_cfg_trace_test.rs`.
use super::*;
use crate::languages::Language;

fn with_owner<T>(source: &str, check: impl Fn(&ParsedFile, Node<'_>) -> T) -> T {
    let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
    let functions = parsed.all_functions();
    let owner = functions
        .iter()
        .map(|f| parsed.unwrap_decorated(*f))
        .find(|f| f.child_by_field_name("name").map(|n| parsed.node_text(&n)) == Some("f"));
    check(&parsed, owner.unwrap())
}

/// The reasons against `f`, whose body is `body` between two statements.
fn refused(body: &str) -> String {
    let mut source = "def f(a, c):\n    b = a\n".to_owned();
    for line in body.lines() {
        source += &format!("    {line}\n");
    }
    source += "    return b\n";
    reasons(&source, 100)
}

fn reasons(source: &str, max: usize) -> String {
    with_owner(source, |parsed, f| match certify(parsed, f, max) {
        Ok(_) => String::new(),
        Err(reasons) => reasons.into_iter().collect::<Vec<_>>().join(" "),
    })
}

fn edges(source: &str) -> String {
    with_owner(source, |parsed, f| {
        let graph = certify(parsed, f, 100).unwrap();
        let name = |node: usize| match graph.nodes[node] {
            PyNode::Entry => "in".to_owned(),
            PyNode::Lines(first, _) => first.to_string(),
            PyNode::Turn(line) => format!("t{line}"),
            PyNode::Bind(line) => format!("b{line}"),
        };
        let mut out = Vec::new();
        for (from, to) in graph.successors.iter().enumerate() {
            out.extend(to.iter().map(|&to| format!("{}>{}", name(from), name(to))));
        }
        out.join(" ")
    })
}

#[test]
fn every_refusal_and_its_nearest_admitted_form() {
    for (body, reason) in [
        ("a; a.b(c)", "line_shared"),
        ("a.b(c)", ""),
        ("if False:\n    pass", "literal_test"),
        ("if a:\n    pass\nelif (1.5):\n    pass", "literal_test"),
        ("if \"a\" 'b':\n    pass", "literal_test"),
        ("if None:\n    pass", "literal_test"),
        ("if ...:\n    pass", "literal_test"),
        ("if f\"{a}\":\n    pass\nelif a is None:\n    pass", ""),
        ("while 0:\n    pass", "literal_test"),
        ("while 0x0_0:\n    pass", "literal_test"),
        ("while False:\n    pass", "literal_test"),
        ("while \"a\":\n    pass", "literal_test"),
        ("while 1.5:\n    pass", "literal_test"),
        ("while True:\n    pass", ""),
        ("while (0x1_0):\n    pass", ""),
        ("while ():\n    pass", "literal_test"),
        ("while (1,):\n    pass", "literal_test"),
        ("while -1:\n    pass", "literal_test"),
        ("while 1 - 1:\n    pass", "literal_test"),
        ("while not 0:\n    pass", "literal_test"),
        ("while 0 and a:\n    pass", "literal_test"),
        ("while a and (b or not 1):\n    pass", "literal_test"),
        ("while a and b:\n    pass", ""),
        ("while a == 1:\n    pass", ""),
        ("while (a,) or -a:\n    pass", ""),
        ("while a - 1 or f(0 and a):\n    pass", ""),
        ("if a or True:\n    pass", "literal_test"),
        ("if not (0 and a):\n    pass", "literal_test"),
        ("if a:\n    pass\nelif 0 and a:\n    pass", "literal_test"),
        ("a = b if 0 else 1", "literal_test"),
        ("if a:\n    b = [a if c or 1 else 2 for c in a]", "literal_test"),
        ("a = b if a else 1", ""),
        ("a = 0 if b else 1", ""),
        ("a = lambda: b if 0 else 1", ""),
        ("def g(x=a if 0 else b):\n    pass", "literal_test"),
        ("def g(x):\n    return a if 0 else b", ""),
        ("assert True, a", "literal_test"),
        ("assert (1), a", "literal_test"),
        ("assert \"a\", a", "literal_test"),
        ("assert not True, a", "literal_test"),
        ("assert 0 or a, b", "literal_test"),
        ("assert True", ""),
        ("assert False, a", ""),
        ("assert 0, a", ""),
        ("x = (a b)", "syntax_error"),
        ("try:\n    g()\nexcept E:\n    pass", "try"),
        ("try:\n    g()\nfinally:\n    pass", "try"),
        ("try:\n    g()\nexcept* E:\n    pass", "try"),
        ("with g() as x:\n    pass", "with"),
        ("async with g():\n    pass", "with"),
        ("match a:\n    case 1:\n        b = 2", "match"),
        ("match a:\n    case 1:\n        try:\n            g()\n        finally:\n            pass", "match try"),
        ("class C:\n    pass", "class"),
        ("@d\nclass C:\n    pass", "class"),
        ("global b", "global"),
        ("nonlocal b", "nonlocal"),
        ("type T = a", "type_alias"),
        // An assignment, which tree-sitter reads as an alias (#990). Refused is the safe side.
        ("type(a).b = c", "type_alias"),
        ("a.b = type(c)", ""),
        ("from m import *", "star_import"),
        ("from m import x, y as z", ""),
        ("break", "outside_loop"),
        ("while a:\n    pass\nelse:\n    b = 1", ""),
        // Walrus: what the owner runs, and what it does not.
        ("g(x := a)", "walrus"),
        ("if (x := a):\n    pass", "walrus"),
        ("[x := y for y in a]", "walrus"),
        ("(x := y for y in a)", "walrus"),
        ("def h(p=(x := a)):\n    pass", "walrus"),
        ("@d(x := a)\ndef h():\n    pass", "walrus"),
        // Annotations of a nested `def`: CPython up to 3.13 runs them here unless the file defers them.
        ("def h(p: (x := a)):\n    pass", "walrus"),
        ("def h(p: (x := a) = c):\n    pass", "walrus"),
        ("def h(*, p: g(x := a)):\n    pass", "walrus"),
        ("def h(*p: (x := a)):\n    pass", "walrus"),
        ("def h(**p: (x := a)):\n    pass", "walrus"),
        ("def h() -> (x := a):\n    pass", "walrus"),
        ("async def h(p: (x := a)):\n    pass", "walrus"),
        ("@d\ndef h() -> (x := a):\n    pass", "walrus"),
        ("def h(p: a = c, *q: a) -> a:\n    pass", ""),
        ("def h(p: (lambda: (x := a))):\n    pass", ""),
        ("def h():\n    def k(p: (x := a)):\n        pass", ""),
        ("g(lambda p=(x := a): p)", "walrus"),
        ("g(lambda: (x := a))", ""),
        ("def h(p=a):\n    return (x := p)", ""),
        ("if a:\n    g(x := a)\nelse:\n    pass", "walrus"),
        // Nested functions.
        ("def h():\n    def k():\n        nonlocal b\n        b = 1\n    k()", "nested_nonlocal"),
        ("def h():\n    global b\n    b = 1", ""),
        // `del`.
        ("del b", "del_name"),
        ("del (b)", "del_name"),
        ("del a.b", "del_name"),
        ("del a[0], b", "del_name"),
        ("del (a[0], b[0])", "del_name"),
        ("del a[0], b[0]", ""),
        ("del (a[0])", ""),
        // `for` targets.
        ("for a.x in c:\n    pass", "for_target"),
        ("for x, a[0] in c:\n    pass", "for_target"),
        ("for x, (y, *z), [w] in c:\n    pass", ""),
        // Lines.
        ("if a: b = 1", "line_shared"),
        ("if (a and\n        c): b = 1", "line_shared"),
        ("if (a and c\n        ): b = 1", ""),
        ("if a:\n    b = 1\nelse: b = 2", ""),
        ("if a:\n    b = 1\nelif c: b = 2", "line_shared"),
        ("for x in (1,\n        2): b = 1", "line_shared"),
        ("for x in (a\n        ): b = 1", ""),
        ("b = 1;", ""),
        ("x = a  # c", ""),
        // Out of the language, but in the grammar.
        ("print a", "print"),
        ("exec a", "exec"),
    ] {
        assert_eq!(refused(body), reason, "{body}");
    }
    assert_eq!(reasons("def f(a): return a\n", 9), "line_shared");
    assert_eq!(reasons("def f(a,\n      b): return a\n", 9), "line_shared");
    assert_eq!(reasons("def f(a,\n      b\n): return a\n", 9), "one_node");
    assert_eq!(reasons("def f(a):\n    return a\n", 9), "one_node");
    let two = "def f(a):\n    b = a\n    return b\n";
    assert_eq!(
        (reasons(two, 3), reasons(two, 2)),
        (String::new(), "too_many_nodes".into())
    );
}

/// The statement list of tree-sitter-python is closed: a kind the grammar adds must be ruled on.
#[test]
fn every_statement_kind_of_the_grammar_has_a_rule() {
    let types: serde_json::Value = serde_json::from_str(tree_sitter_python::NODE_TYPES).unwrap();
    let mut kinds = 0;
    for group in types.as_array().unwrap() {
        if !["_simple_statement", "_compound_statement"].contains(&group["type"].as_str().unwrap())
        {
            continue;
        }
        for kind in group["subtypes"].as_array().unwrap() {
            let kind = kind["type"].as_str().unwrap();
            let known = kind == "decorated_definition"
                || !matches!(rule(kind), Rule::Refused("unknown_statement"));
            assert!(known, "{kind}");
            kinds += 1;
        }
    }
    assert_eq!(kinds, 25);
    assert!(matches!(rule("block"), Rule::Refused("unknown_statement")));
}

#[test]
fn the_edges_of_every_kind() {
    for (body, expected) in [
        ("b = a\nreturn b", "in>2 2>3"),
        ("raise a\nreturn b", "in>2"),
        ("assert a\nassert False\nreturn b", "in>2 2>3"),
        ("assert (0), a\nreturn b", "in>2"),
        ("assert 1\nreturn b", "in>2 2>3"),
        ("if a:\n  b = 1\nreturn b", "in>2 2>3 2>4 3>4"),
        (
            "if a:\n  return\nelif c:\n  b = 1\nelse:\n  b = 2\nreturn b",
            "in>2 2>3 2>4 4>5 4>7 5>8 7>8",
        ),
        ("if not a:\n  b = 1\nreturn b", "in>2 2>3 2>4 3>4"),
        // The false exit is absent only for a true literal.
        ("while a:\n  b = 1\nreturn b", "in>2 2>3 2>4 3>2"),
        ("while True:\n  b = 1\nreturn b", "in>2 2>3 3>2"),
        (
            "while (1):\n  if a:\n    break\nreturn b",
            "in>2 2>3 3>4 3>2 4>5",
        ),
        ("while not a:\n  b = 1\nreturn b", "in>2 2>3 2>4 3>2"),
        (
            "while a:\n  b = 1\nelse:\n  b = 2\nreturn b",
            "in>2 2>3 2>5 3>2 5>6",
        ),
        (
            "while a:\n  if c:\n    continue\n  break\nelse:\n  b = 2\nreturn b",
            "in>2 2>3 2>7 3>4 3>5 4>2 5>8 7>8",
        ),
        (
            "for x in a:\n  b = x\nreturn b",
            "in>2 2>t2 t2>b2 t2>4 b2>3 3>t2",
        ),
        (
            "for x in a:\n  if x:\n    break\nelse:\n  b = 1\nreturn b",
            "in>2 2>t2 t2>b2 t2>6 b2>3 3>4 3>t2 4>7 6>7",
        ),
        (
            "for x in a:\n  for y in x:\n    continue\n  else:\n    break\nreturn b",
            "in>2 2>t2 t2>b2 t2>7 b2>3 3>t3 t3>b3 t3>6 b3>4 4>t3 6>7",
        ),
        ("@d\ndef h():\n  return 1\nreturn h", "in>2 2>5"),
    ] {
        let source = format!(
            "def f(a, c):\n{}",
            body.lines().map(|l| format!("  {l}\n")).collect::<String>()
        );
        assert_eq!(edges(&source), expected, "{body}");
    }
}

#[test]
fn a_byte_is_on_the_node_that_runs_it() {
    let source = "def f(a):\n  for x in g(\n      a):\n    pass\n  @d(1)\n  def h(p=a):\n    return p\n  return h\n";
    let at = |text: &str, nth: usize| {
        let byte = source.match_indices(text).nth(nth).unwrap().0;
        with_owner(source, |parsed, f| {
            let graph = certify(parsed, f, 100).unwrap();
            graph.node_at(byte).map(|node| graph.nodes[node])
        })
    };
    assert_eq!(at("x in", 0), Some(PyNode::Bind(2)));
    assert_eq!(at("a):\n    pass", 0), Some(PyNode::Lines(2, 3)));
    assert_eq!(at("pass", 0), Some(PyNode::Lines(4, 4)));
    assert_eq!(at("d(1)", 0), Some(PyNode::Lines(5, 7)));
    assert_eq!(at("a):\n    return", 0), Some(PyNode::Lines(5, 7)));
    assert_eq!(at("p\n", 0), None, "a nested body");
    assert_eq!(at("a):\n  for", 0), None, "the signature");
}
