//! Unit rows of the positive one-node certificate (#1105 fold 1), one per rule and refusal path.
use super::*;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("a.py", source, Language::Python).unwrap()
}

/// The certificate on the function named `f` (or the first function), with `bases` as its recorded
/// definitions and a one-line universe.
fn admits(source: &str, bases: &[&str]) -> bool {
    let parsed = parse(source);
    let functions = parsed.all_functions();
    let owner = functions
        .iter()
        .find(|f| parsed.dfg_owner_name(f).as_deref() == Some("f"))
        .or(functions.first())
        .copied()
        .unwrap();
    single_node_cfg_is_complete(&parsed, &owner, 1, bases)
}

#[test]
fn ordinary_single_statements_are_admitted() {
    for (source, bases) in [
        ("def f(a):\n    return a\n", &["a"][..]),
        ("def f(a): return g(a)\n", &["a"]),
        ("def f(a):\n    g(a), h(a)\n", &["a"]),
        ("def f(a):\n    y = g(a)\n", &["a", "y"]),
        ("def f(self, a):\n    self.x = a\n", &["a"]),
        ("def f(d, k, a):\n    d.m[k] = a\n", &["a"]),
        ("def f(a):\n    raise E(a) from a\n", &["a"]),
        ("def f(a):\n    assert a, f\"{a!r}\" \"s\"\n", &["a"]),
        ("async def f(a):\n    return await g(a)\n", &["a"]),
        ("def f(a):\n    x = yield a\n", &["a", "x"]),
        ("def f(a, /, b=1, *c: int, d: int = 2, **e) -> str:\n    return g(a, b, c, d, e)\n", &["a", "b", "c", "d", "e"]),
        ("def f[T](a: T) -> list[T]:\n    return [a]\n", &["a"]),
        ("def f(a):  # c\n    return g(  # c\n        a, \\\n        -a if not a else a ** 2, {a: a[1:2], **a}, {a}, (a, ...), None, 1.5)\n", &["a"]),
        ("def f(a):\n    return a and g(a) or 0 < a <= 2\n", &["a"]),
    ] {
        assert!(admits(source, bases), "{source}");
    }
}

#[test]
fn rule_a_one_simple_statement_of_a_plain_function() {
    for source in [
        "@d\ndef f(a):\n    return a\n",
        "def f(a):\n    return a;\n",
        "def f(a):\n    y = g(a); return y\n",
        "def f(a):\n    return; g(a)\n",
        "def f(a):\n    type a = int\n    return a\n",
        "def f(a):\n    return g(a b)\n",
        "def f(a):\n    if a: return a\n",
        "def f(a):\n    with g() as (a, b): return a\n",
    ] {
        assert!(!admits(source, &["a"]), "{source}");
    }
    // A class body is no function owner.
    let parsed = parse("class C:\n    x = 1\n");
    let class = parsed.tree.root_node().named_child(0).unwrap();
    assert!(!single_node_cfg_is_complete(&parsed, &class, 1, &[]));
}

#[test]
fn rule_b_statement_kinds_and_assignment_shapes() {
    for (source, bases) in [
        ("def f(a):\n    pass\n", &["a"][..]),
        ("def f(a):\n    del a\n", &["a"]),
        ("def f(a):\n    x: int = a\n", &["a", "x"]),
        ("def f(a):\n    x: a\n", &["a", "x"]),
        ("def f(a):\n    x = y = a\n", &["a", "x", "y"]),
        ("def f(a):\n    x, y = a\n", &["a", "x", "y"]),
        ("def f(a):\n    [x] = a\n", &["a", "x"]),
        ("def f(a):\n    x += a\n", &["a", "x"]),
        // An identifier target the producer did not record.
        ("def f(a):\n    x = a\n", &["a"]),
    ] {
        assert!(!admits(source, bases), "{source}");
    }
}

#[test]
fn rule_c_closed_node_kinds() {
    for source in [
        "def f(a):\n    return (y := a)\n",
        "def f(a):\n    return [w for w in a]\n",
        "def f(a):\n    return g(w for w in a)\n",
        "def f(a):\n    return lambda: a\n",
        "def f(a):\n    return f\"{a:{a}}\"\n",
        "def f(a=lambda: 0):\n    return a\n",
        "def f(a=(y := 1)):\n    return a\n",
        "def f(a=[w for w in x]):\n    return a\n",
    ] {
        assert!(!admits(source, &["a"]), "{source}");
    }
}

#[test]
fn rule_d_spellings_that_load_nothing_refuse() {
    for source in [
        // A keyword-argument name, an attribute name, an annotation, the function's name, a default.
        "def f(a):\n    return g(a=0)\n",
        "def f(a):\n    return g(a=a)\n",
        "def f(a):\n    return o.a\n",
        "def f(a, b: a):\n    return b\n",
        "def f(a) -> a:\n    return 0\n",
        "def f(a):\n    return f(a)\n",
        "def f(a, b=a):\n    return b\n",
        "def f(a: int, b=int):\n    return int(a)\n",
        // A spelling Python normalises (NFKC) to another.
        "def f(a):\n    return \u{ff41}\n",
    ] {
        assert!(!admits(source, &["a", "b"]), "{source}");
    }
    // A non-read spelling that matches no value occurrence is harmless.
    assert!(admits("def f(a):\n    return o.b(c=a)\n", &["a"]));
    assert!(admits("def f(a: int) -> str:\n    return g(a)\n", &["a"]));
}

#[test]
fn rule_e_distinct_names_and_a_one_line_universe() {
    let source = "def f(a, b):\n    return g(a, b)\n";
    let parsed = parse(source);
    let owner = parsed.all_functions().into_iter().next().unwrap();
    assert!(single_node_cfg_is_complete(&parsed, &owner, 1, &["a", "b"]));
    assert!(single_node_cfg_is_complete(&parsed, &owner, 1, &[]));
    assert!(!single_node_cfg_is_complete(&parsed, &owner, 0, &["a"]));
    assert!(!single_node_cfg_is_complete(&parsed, &owner, 2, &["a"]));
    assert!(!single_node_cfg_is_complete(
        &parsed,
        &owner,
        1,
        &["a", "a"]
    ));
}

#[test]
fn other_languages_answer_as_js_single() {
    let js = ParsedFile::parse("a.js", "function f(a) { g(a); }", Language::JavaScript).unwrap();
    let owner = js.all_functions().into_iter().next().unwrap();
    assert!(!single_node_cfg_is_complete(&js, &owner, 1, &["a"]));
    assert!(one_node_cfg_is_complete(&js, &owner, 1, &["a"]));
    assert!(!one_node_cfg_is_complete(&js, &owner, 1, &["a", "a"]));
    let go =
        ParsedFile::parse("a.go", "package p\nfunc f(a int) { g(a) }\n", Language::Go).unwrap();
    let owner = go.all_functions().into_iter().next().unwrap();
    assert!(!one_node_cfg_is_complete(&go, &owner, 1, &["a"]));
    let py = parse("def f(a):\n    g(a)\n");
    let owner = py.all_functions().into_iter().next().unwrap();
    assert!(one_node_cfg_is_complete(&py, &owner, 1, &["a"]));
    assert!(!super::super::js_single::single_node_cfg_is_complete(
        &py,
        1,
        &["a"]
    ));
}
