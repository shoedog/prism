//! Unit tests of the Python scope facts provenance binding reads (S1b, Refs #1085).

use super::scope::{self, Directive, Role};
use prism::ast::ParsedFile;
use prism::languages::Language;
use tree_sitter::Node;

fn parse(source: &str) -> ParsedFile {
    ParsedFile::parse("t.py", source, Language::Python).unwrap()
}

/// The identifier nodes spelled `name`, in source order.
fn ids<'a>(parsed: &'a ParsedFile, name: &str) -> Vec<Node<'a>> {
    let mut out = Vec::new();
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" && parsed.node_text(&node) == name {
            out.push(node);
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    out.sort_by_key(|node| node.start_byte());
    out
}

fn callable<'a>(parsed: &'a ParsedFile, name: &str) -> Node<'a> {
    ids(parsed, name)
        .into_iter()
        .find_map(|id| id.parent().filter(|p| p.kind() == "function_definition"))
        .unwrap()
}

#[test]
fn levels_leave_defaults_annotations_and_decorators_to_the_enclosing_scope() {
    let parsed = parse(
        "def outer():\n    @deco(v)\n    def inner(v: v = v) -> v:\n        return v\n    f = lambda v=v: v\n",
    );
    let names: Vec<Vec<&str>> = ids(&parsed, "v")
        .iter()
        .map(|id| {
            scope::levels(id)
                .iter()
                .map(|level| match level.kind() {
                    "lambda" => "lambda",
                    _ => parsed.node_text(&level.child_by_field_name("name").unwrap()),
                })
                .collect()
        })
        .collect();
    assert_eq!(
        names,
        vec![
            vec!["outer"],          // decorator argument
            vec!["outer"],          // the formal itself (a declaration, outside the body)
            vec!["outer"],          // annotation
            vec!["outer"],          // default
            vec!["outer"],          // return annotation
            vec!["inner", "outer"], // body read
            vec!["outer"],          // lambda formal
            vec!["outer"],          // lambda default
            vec!["lambda", "outer"],
        ]
    );
}

#[test]
fn roles_tell_formals_labels_and_values_apart() {
    let parsed = parse(
        "def f(a, b=1, *c, d: int, **e):\n    global g\n    x.a = g(a=b)\n    return lambda a: a\n",
    );
    let roles: Vec<&str> = ids(&parsed, "a")
        .iter()
        .map(|id| match scope::role(id) {
            Role::Formal(callable) => callable.kind(),
            Role::Label => "label",
            Role::Value => "value",
        })
        .collect();
    assert_eq!(
        roles,
        ["function_definition", "label", "label", "lambda", "value"]
    );
    for name in ["b", "c", "d", "e"] {
        assert!(
            matches!(scope::role(&ids(&parsed, name)[0]), Role::Formal(_)),
            "{name}"
        );
    }
    assert_eq!(scope::role(&ids(&parsed, "b")[1]), Role::Value);
    assert_eq!(scope::role(&ids(&parsed, "g")[0]), Role::Label);
    assert_eq!(scope::role(&ids(&parsed, "f")[0]), Role::Label);
    assert_eq!(scope::role(&ids(&parsed, "int")[0]), Role::Value);
}

#[test]
fn store_targets_are_stores_and_augmented_targets_are_reads() {
    let parsed = parse(
        "s = 1\na, (s, t) = x\ns += 1\nfor s in y: pass\nwith c() as s: pass\n(s := 2)\nimport s\nfrom m import s\nfrom s import z\nimport m as s\nprint(s)\ns.k = 1\ns[0] = 1\n",
    );
    let stores: Vec<bool> = ids(&parsed, "s")
        .iter()
        .map(|id| scope::is_store_target(id))
        .collect();
    assert_eq!(
        stores,
        [true, true, false, true, true, true, true, true, false, true, false, false, false]
    );
}

#[test]
fn directives_are_read_from_the_callables_own_body() {
    let parsed = parse(
        "def f():\n    global a\n    nonlocal b\n    def g():\n        global c\n    class K:\n        global d\n",
    );
    let f = callable(&parsed, "f");
    assert_eq!(scope::directive(&f, &parsed, "a"), Directive::Global);
    assert_eq!(scope::directive(&f, &parsed, "b"), Directive::Nonlocal);
    assert_eq!(scope::directive(&f, &parsed, "c"), Directive::None);
    assert_eq!(scope::directive(&f, &parsed, "d"), Directive::None);
    assert_eq!(
        scope::directive(&callable(&parsed, "g"), &parsed, "c"),
        Directive::Global
    );
}

#[test]
fn a_dominating_write_is_a_plain_statement_of_the_body_before_the_read() {
    let parsed = parse(
        "def f(c):\n    v = 1\n    return v\n\ndef g(c):\n    if c:\n        v = 1\n    return v\n\ndef h(c):\n    v += 1\n    a = v = 2\n    return v\n\ndef k(c):\n    return v\n    v = 1\n",
    );
    let read = |name: &str| {
        let f = callable(&parsed, name);
        let at = ids(&parsed, "v")
            .into_iter()
            .filter(|id| id.start_byte() > f.start_byte() && id.end_byte() <= f.end_byte())
            .find(|id| id.parent().is_some_and(|p| p.kind() == "return_statement"))
            .unwrap();
        scope::dominating_write(&f, &parsed, at.start_byte(), "v")
    };
    assert!(read("f"));
    assert!(!read("g"));
    assert!(read("h"), "the chained `a = v = 2` writes v");
    assert!(!read("k"));
}

#[test]
fn module_bindings_skip_functions_classes_and_comprehensions() {
    let parsed = parse(
        "v = 1\nv += 2\nfor v in x: pass\nwith c() as v: pass\nimport v\nfrom m import v\nimport m as v\nfrom v import z\n[v for v in y]\ndef f():\n    v = 3\nclass K:\n    v = 4\nv: int\nif c:\n    v = 5\n",
    );
    let lines: Vec<usize> = scope::module_bindings(&parsed, "v")
        .iter()
        .map(|id| id.start_position().row + 1)
        .collect();
    assert_eq!(lines, [1, 2, 3, 4, 5, 6, 7, 16]);
}

#[test]
fn rebinding_reads_are_the_right_hand_reads_of_the_same_name() {
    let parsed = parse(
        "v = v + 1\nv += 1\nv = f(v, w=v.x)\nv = (lambda v: v)(0)\nv = [p for p in v if v]\n(v := v.strip())\nv = 1\nfor v in v: pass\n",
    );
    // The first `v` of each line is the target.
    let mut targets: Vec<Node> = Vec::new();
    for id in ids(&parsed, "v") {
        if targets
            .last()
            .is_none_or(|last| last.start_position().row != id.start_position().row)
        {
            targets.push(id);
        }
    }
    let counts: Vec<usize> = targets
        .iter()
        .map(|t| scope::rebinding_reads(&parsed, t.start_byte(), t.end_byte(), "v").len())
        .collect();
    // `v = v + 1`; `v += 1` (the target); `f(v, w=v.x)` reads v twice; the lambda's v is
    // its own; only the first iterable of a comprehension; the walrus; a constant; a `for`.
    assert_eq!(counts, [1, 1, 2, 0, 1, 1, 0, 0]);
}

#[test]
fn runs_before_needs_an_earlier_statement_of_the_same_block() {
    let parsed = parse("def f():\n    a = 1; print(a)\n    b = b + 1\n    print(c); c = 2\n");
    let first = |name: &str| ids(&parsed, name);
    let a = first("a");
    assert!(scope::runs_before(
        &parsed,
        a[0].start_byte(),
        a[0].end_byte(),
        &a[1]
    ));
    let b = first("b");
    assert!(!scope::runs_before(
        &parsed,
        b[0].start_byte(),
        b[0].end_byte(),
        &b[1]
    ));
    let c = first("c");
    assert!(!scope::runs_before(
        &parsed,
        c[1].start_byte(),
        c[1].end_byte(),
        &c[0]
    ));
}

#[test]
fn stores_in_body_sees_every_store_form_but_not_nested_scopes() {
    let cases = [
        ("def f(v):\n    v = 1\n", true),
        ("def f(v):\n    v += 1\n", true),
        ("def f(v):\n    for v in x: pass\n", true),
        ("def f(v):\n    with c() as v: pass\n", true),
        ("def f(v):\n    import v\n", true),
        ("def f(v):\n    del v\n", true),
        ("def f(v):\n    (v := 1)\n", true),
        (
            "def f(v):\n    def g():\n        v = 1\n    return v.x\n",
            false,
        ),
        ("def f(v):\n    [v for v in x]\n", false),
        ("def f(v):\n    return v.x\n", false),
    ];
    for (source, expected) in cases {
        let parsed = parse(source);
        let f = callable(&parsed, "f");
        assert_eq!(
            scope::stores_in_body(&f, &parsed, "v"),
            expected,
            "{source}"
        );
    }
}

#[test]
fn formal_definition_callable_names_the_parameter_list_owner() {
    let parsed = parse("def f(a, b=a):\n    a = 1\n");
    let a = ids(&parsed, "a");
    let at = |node: &Node| {
        scope::formal_definition_callable(&parsed, node.start_byte(), node.end_byte())
    };
    assert_eq!(at(&a[0]).map(|c| c.kind()), Some("function_definition"));
    assert!(at(&a[1]).is_none(), "a default is a read");
    assert!(at(&a[2]).is_none(), "a body write is no formal");
    assert!(scope::formal_definition_callable(&parsed, 6, 6).is_none());
    assert_eq!(
        scope::scope_at(&parsed, a[1].start_byte(), a[1].end_byte()).map(|c| c.kind()),
        None,
        "a default of a module-level def is evaluated at module level"
    );
}

#[test]
fn a_destructuring_write_dominates_and_an_attribute_write_does_not() {
    let parsed = parse(
        "def f():\n    a.v = 0\n    (v, w) = 1, 2\n    return v\n\ndef g():\n    a.v = 1\n    [w, *v] = x\n    return v\n\ndef h():\n    a.v = 1\n    return v\n",
    );
    for (name, expected) in [("f", true), ("g", true), ("h", false)] {
        let f = callable(&parsed, name);
        let read = ids(&parsed, "v")
            .into_iter()
            .filter(|id| id.start_byte() > f.start_byte() && id.end_byte() <= f.end_byte())
            .find(|id| id.parent().is_some_and(|p| p.kind() == "return_statement"))
            .unwrap();
        assert_eq!(
            scope::dominating_write(&f, &parsed, read.start_byte(), "v"),
            expected,
            "{name}"
        );
    }
}

#[test]
fn module_walrus_binds_and_lambdas_hold_no_directive() {
    let parsed = parse("(v := 1)\nfrom m import *\nf = lambda: v\n");
    let lines: Vec<usize> = scope::module_bindings(&parsed, "v")
        .iter()
        .map(|id| id.start_position().row + 1)
        .collect();
    assert_eq!(lines, [1]);
    let lambda = ids(&parsed, "v")[1].parent().unwrap();
    assert_eq!(lambda.kind(), "lambda");
    assert_eq!(scope::directive(&lambda, &parsed, "v"), Directive::None);
}

#[test]
fn spans_outside_the_file_name_no_scope_and_no_formal() {
    let parsed = parse("def f(a):\n    return a\n");
    let beyond = parsed.source.len() + 10;
    assert!(scope::scope_at(&parsed, beyond, beyond + 1).is_none());
    assert!(scope::formal_definition_callable(&parsed, beyond, beyond + 1).is_none());
}

#[test]
fn runs_before_refuses_a_span_it_cannot_place() {
    let parsed = parse("def f():\n    a = 1\n    print(a)\n");
    let read = ids(&parsed, "a")[1];
    // A definition span that runs past the end of the file names no node.
    assert!(!scope::runs_before(
        &parsed,
        0,
        parsed.source.len() + 10,
        &read
    ));
    // A read of another tree does not lie inside this one, so no statement is shared with it.
    let other = parse("def f():\n    a = 1\n    print(a)\n    x = 1\n    print(a, a, a, a, a)\n");
    let foreign = *ids(&other, "a").last().unwrap();
    assert!(!scope::runs_before(&parsed, 0, 1, &foreign));
}

#[test]
fn a_parentless_node_is_a_value_and_a_class_name_is_a_label() {
    let parsed = parse("class Local:\n    pass\n");
    assert_eq!(scope::role(&parsed.tree.root_node()), Role::Value);
    let name = ids(&parsed, "Local")[0];
    assert_eq!(scope::role(&name), Role::Label);
}

#[test]
fn a_write_after_the_body_is_not_a_dominating_write() {
    // Nothing before the position writes `v`: every statement of the body ends before it.
    let parsed = parse("def f():\n    pass\n    print(1)\n");
    let f = callable(&parsed, "f");
    assert!(!scope::dominating_write(
        &f,
        &parsed,
        parsed.source.len(),
        "v"
    ));
}

#[test]
fn module_bindings_skip_attribute_and_subscript_targets() {
    let parsed = parse("d = {}\nd[\"k\"] = 1\nobj.d = 2\nobj.attr = 3\n");
    let lines: Vec<usize> = scope::module_bindings(&parsed, "d")
        .iter()
        .map(|id| id.start_position().row + 1)
        .collect();
    assert_eq!(lines, [1], "only the plain store binds `d`");
    assert!(scope::module_bindings(&parsed, "obj").is_empty());
}

#[test]
fn rebinding_reads_follow_destructuring_targets_and_skip_other_spans() {
    let parsed = parse("def f(v):\n    a, v = g(v)\n    (a, v) = g(v)\n    [a, *v] = g(v)\n");
    let spans = ids(&parsed, "v");
    // Occurrences: the formal, then a target and a read on each statement.
    assert_eq!(spans.len(), 7);
    for (target, read) in [(1, 2), (3, 4), (5, 6)] {
        let reads = scope::rebinding_reads(
            &parsed,
            spans[target].start_byte(),
            spans[target].end_byte(),
            "v",
        );
        let found: Vec<usize> = reads.iter().map(|node| node.start_byte()).collect();
        assert_eq!(found, [spans[read].start_byte()], "target {target}");
    }
    // The formal's span is no assignment target, and a span that is no identifier names none.
    let formal = spans[0];
    assert!(
        scope::rebinding_reads(&parsed, formal.start_byte(), formal.end_byte(), "v").is_empty()
    );
    let call = spans[2].parent().unwrap().parent().unwrap();
    assert_eq!(call.kind(), "call");
    assert!(scope::rebinding_reads(&parsed, call.start_byte(), call.end_byte(), "v").is_empty());
}

#[test]
fn stores_in_body_sees_a_name_deleted_among_several() {
    for (source, name, expected) in [
        ("def f():\n    del a, b\n", "b", true),
        ("def f():\n    del a, b\n", "c", false),
        // A parenthesised tuple or a list of targets deletes every name in it.
        ("def f():\n    del (a, b)\n", "a", true),
        ("def f():\n    del (a, b)\n", "b", true),
        ("def f():\n    del [a, b]\n", "b", true),
        ("def f():\n    del (a, [b, c])\n", "c", true),
        ("def f():\n    del (a)\n", "a", true),
        // A tuple or list read elsewhere stores nothing, nor does a subscript index under `del`.
        ("def f():\n    del x[(a, b)]\n", "a", false),
        ("def f():\n    del x[[a, b]]\n", "b", false),
        ("def f():\n    x = (a, b)\n", "a", false),
        ("def f():\n    g([a, b])\n", "b", false),
    ] {
        let parsed = parse(source);
        let f = callable(&parsed, "f");
        assert_eq!(
            scope::stores_in_body(&f, &parsed, name),
            expected,
            "{source} {name}"
        );
    }
}
