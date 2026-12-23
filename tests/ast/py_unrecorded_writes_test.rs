//! Python writes the producer records no def for, or whose def it does not place (Refs #1085, #1118
//! review 2): a tuple, list, starred or parenthesized `with` target, a `match` capture, a `type` alias, a
//! walrus in the header of a nested definition, and a nested callable that writes the name through
//! `nonlocal`. No kill can stand for such a write, so the owner's pairs of that name take neither
//! `exact` nor `sameline`; `killed` stays. A nested `def` or `class` name is a known limit (u10).
//! Rows marked `control` pass on the base too.
use crate::common::*;
use prism::cpg::{FlowConfidence, FlowDoubt};

/// The labels of `name@d -> name@u`, one per owner that holds the pair (an enclosing function holds
/// the pairs of the functions nested in it too).
fn labels(src: &str, name: &str, d: usize, u: usize) -> Vec<&'static str> {
    let parsed = ParsedFile::parse("t.py", src, Language::Python).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{src}");
    let graph = CodePropertyGraph::build(&BTreeMap::from([("t.py".to_owned(), parsed)]));
    let mut found: Vec<_> = graph
        .dfg
        .labels()
        .filter(|(e, _)| e.from.path.to_string() == name && e.from.line == d && e.to.line == u)
        .map(|(_, l)| match l {
            FlowConfidence::Exact => "exact",
            FlowConfidence::NameOnly(FlowDoubt::Killed { .. }) => "killed",
            FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete) => "incomplete",
            FlowConfidence::NameOnly(FlowDoubt::SameLine) => "sameline",
            FlowConfidence::NameOnly(_) => "other",
        })
        .collect();
    found.sort_unstable();
    found
}

/// The one label of `name@d -> name@u`.
fn label(src: &str, name: &str, d: usize, u: usize) -> &'static str {
    let mut found = labels(src, name, d, u);
    found.dedup();
    assert_eq!(found.len(), 1, "{name}@{d}->{u} {found:?}\n{src}");
    found[0]
}

/// The label of `x = 0; <statement>; return x`, the same with and without a decorator.
fn over(statement: &str) -> &'static str {
    let def = |a: &str| format!("{a}def f(c, z):\n    x = 0\n    {statement}\n    return x\n");
    let a = if statement.starts_with("async with") {
        "async "
    } else {
        ""
    };
    let src = def(a);
    let last = src.lines().count();
    let got = label(&src, "x", 2, last);
    let decorated = label(&format!("@app\n{src}"), "x", 3, last + 1);
    assert_eq!(got, decorated, "{src}");
    got
}

/// One row per Python binding construct for which the producer records no def.
#[test]
fn u01_a_binding_construct_without_a_def_withholds_exact() {
    for statement in [
        "with q() as (x):\n        pass",
        "with q() as (x, z):\n        pass",
        "with q() as (z, (x, w)):\n        pass",
        "with q() as (z, *x):\n        pass",
        "with q() as [x, z]:\n        pass",
        "with q() as [z, *x]:\n        pass",
        "with r(), q() as (x, z):\n        pass",
        "with (q() as (x, w), r() as z):\n        pass",
        "async with q() as (x, z):\n        pass",
        "async with q() as [x, z]:\n        pass",
        "async with q() as (z, *x):\n        pass",
        "match q():\n        case x:\n            pass",
        "match q():\n        case 1 as x:\n            pass",
        "match q():\n        case int() as x:\n            pass",
        "match q():\n        case [x, z]:\n            pass",
        "match q():\n        case (x, z):\n            pass",
        "match q():\n        case x, z:\n            pass",
        "match q():\n        case [z, *x]:\n            pass",
        "match q():\n        case {'k': x}:\n            pass",
        "match q():\n        case {'k': 1, **x}:\n            pass",
        "match q():\n        case P(x):\n            pass",
        "match q():\n        case P(a=x):\n            pass",
        "match q():\n        case [1, x] | [2, x]:\n            pass",
        "match q():\n        case (x):\n            pass",
        "match q():\n        case x if g():\n            pass",
        "type x = int",
        "type x[T] = list[T]",
    ] {
        assert_eq!(over(statement), "incomplete", "{statement}");
    }
}

/// A walrus in the header of a nested definition binds in the enclosing function. Its def is
/// recorded, but the header is no statement of the CFG, so it overwrites nothing.
#[test]
fn u02_a_walrus_in_the_header_of_a_nested_definition() {
    for statement in [
        "@(x := q())\n    def h():\n        pass",
        "@g(1, x := q())\n    async def h():\n        pass",
        "@(x := q())\n    class H:\n        pass",
        "def h(a=(x := 1)):\n        pass",
        "def h(*, a=(x := 1)):\n        pass",
        "def h(a: (x := 1)):\n        pass",
        "def h() -> (x := 1):\n        pass",
        "@g\n    def h(a=(x := 1)):\n        pass",
        "class H(x := q()):\n        pass",
        "class H(metaclass=(x := q())):\n        pass",
        "g(lambda a=(x := 1): a)",
    ] {
        assert_eq!(over(statement), "incomplete", "{statement}");
    }
}

/// click's `get_pager_file`: the tuple target overwrites the formal before the read.
#[test]
fn u03_a_tuple_with_target_overwrites_a_formal() {
    let def = "def pager(color=None):\n    with ctx(color=color) as (stream, encoding, color):\n        wrapper = None\n        if buffered(stream):\n            wrapper = Strip(stream, color=color)\n        yield wrapper\n";
    assert_eq!(label(def, "color", 1, 5), "incomplete");
    assert_eq!(label(&format!("@cm\n{def}"), "color", 1, 6), "incomplete");
}

#[test]
fn u04_a_nested_nonlocal_writer_withholds_exact() {
    for nested in [
        "    def g():\n        nonlocal x\n        x = 1\n",
        "    def g():\n        nonlocal y, x\n        x += 1\n",
        "    async def g():\n        nonlocal x\n        x = await q()\n",
        "    @app\n    def g():\n        nonlocal x\n        x = 1\n",
        "    def g():\n        nonlocal x\n        for x in q():\n            pass\n",
        "    def g():\n        nonlocal x\n        return [(x := i) for i in q()]\n",
        "    def g():\n        nonlocal x\n        with q() as (x, z):\n            pass\n",
        "    def g():\n        nonlocal x\n        def x():\n            pass\n",
        // Two levels down, through a function that only declares and calls.
        "    def g():\n        def k():\n            nonlocal x\n            x = 1\n        k()\n",
        "    def g():\n        nonlocal x\n        def k():\n            nonlocal x\n            x = 1\n        k()\n",
        // A method of a local class.
        "    class K:\n        def g(self):\n            nonlocal x\n            x = 1\n",
        "    class K:\n        nonlocal x\n        x = 1\n",
    ] {
        let def = format!("def f(x):\n    y = 0\n{nested}    g()\n    return x\n");
        let last = def.lines().count();
        assert_eq!(label(&def, "x", 1, last), "incomplete", "{def}");
        let decorated = format!("@app\n{def}");
        assert_eq!(label(&decorated, "x", 1, last + 1), "incomplete", "{def}");
    }
}

/// A nested callable that binds a local of its own, or only reads the name, writes nothing here.
#[test]
fn control_u05_a_shadowing_local_or_a_reader_leaves_exact() {
    for nested in [
        "    def g():\n        x = 1\n        return x\n",
        "    def g(x):\n        x = 1\n        return x\n",
        "    def g():\n        with q() as (x, z):\n            return z\n",
        "    def g():\n        global x\n        x = 1\n",
        "    def g():\n        return x\n",
        "    def g():\n        nonlocal x\n        return x\n",
        "    class K:\n        x = 1\n",
        // The writer's `x` is the local of the function between.
        "    def g():\n        x = 1\n        def k():\n            nonlocal x\n            x = 2\n        k()\n",
        "    def g(x):\n        def k():\n            nonlocal x\n            x = 2\n        k()\n",
        "    def g():\n        with q() as (x, z):\n            def k():\n                nonlocal x\n                x = 2\n            k()\n",
        "    def g(*x):\n        def k():\n            nonlocal x\n            x = 2\n        k()\n",
    ] {
        let def = format!("def f(x):\n    y = 0\n{nested}    g()\n    return x\n");
        let last = def.lines().count();
        assert_eq!(label(&def, "x", 1, last), "exact", "{def}");
        assert_eq!(label(&format!("@app\n{def}"), "x", 1, last + 1), "exact", "{def}");
    }
}

/// The belt is by name: another name of the owner, a nested function's local of the same name and a
/// `killed` pair keep their labels.
#[test]
fn control_u06_other_names_nested_locals_and_kills_are_unchanged() {
    let def = "def f(x, y):\n    with q() as (x, z):\n        k = 1\n    y = y + k\n    return y\n";
    assert_eq!(label(def, "y", 1, 4), "exact");
    assert_eq!(label(def, "y", 4, 5), "exact");
    let def = "def f():\n    with q() as (x, z):\n        k = 1\n    def g(c):\n        x = c\n        if c:\n            c = 2\n        return x\n    return g\n";
    // `f` holds the pair as a capture (as on the base), `g` as its own.
    assert_eq!(labels(def, "x", 5, 8), ["exact", "incomplete"]);
    let def = "@app\ndef f(c):\n    x = c\n    x = 1\n    with q() as (x, z):\n        k = 1\n    return x\n";
    assert_eq!(label(def, "x", 3, 7), "killed");
}

/// `del` and an annotated star formal have no def either, but neither puts a value between a def
/// and a read: after `del x` a read raises, and a formal is bound before every def.
#[test]
fn control_u07_del_and_star_formals_are_not_in_the_list() {
    assert_eq!(over("del x"), "exact");
    let def = "def f(*x: int):\n    if q():\n        x = 1\n        k = 2\n    return x\n";
    assert_eq!(label(def, "x", 3, 5), "exact");
}

/// `type` is a soft keyword: a store through `type(x)` or into a list named `type` parses as a `type`
/// alias, and binds nothing.
#[test]
fn control_u09_a_store_through_type_is_no_alias() {
    for store in [
        "type(x).a = z",
        "type(x)[0] = z",
        "type(x.b).a.c = z",
        "type (x) . a = z",
        "type[x] = z",
        "type[x].a = z",
    ] {
        assert_eq!(over(store), "exact", "{store}");
    }
}

/// Known limit: a nested `def` or `class` name has no def either and does overwrite the older value,
/// so this `exact` is wrong. The belt leaves the two out: on seven corpora it would have taken about
/// 50 labels, and of the 39 pairs a bytecode oracle graded, 0 were wrong.
#[test]
fn known_limit_u10_a_nested_def_or_class_name_leaves_exact() {
    for statement in [
        "def x():\n        pass",
        "async def x():\n        pass",
        "@q\n    def x():\n        pass",
        "class x:\n        pass",
        "@q\n    class x:\n        pass",
    ] {
        assert_eq!(over(statement), "exact", "{statement}");
    }
}

/// Such a name is still a local of the function that defines it, so a writer nested in that
/// function does not reach the outer name.
#[test]
fn control_u11_a_def_or_class_name_shadows() {
    for local in ["def x():\n            pass", "class x:\n            pass"] {
        let def = format!("def f(x):\n    def g():\n        {local}\n        def k():\n            nonlocal x\n            x = 2\n        k()\n    g()\n    return x\n");
        assert_eq!(label(&def, "x", 1, def.lines().count()), "exact", "{def}");
    }
}

/// Constructs whose def the producer records and places keep the plain kill.
#[test]
fn control_u08_a_placed_write_still_kills() {
    for statement in [
        "g(x := q())",
        "if (x := q()):\n        pass",
        "try:\n        q()\n    except E as x:\n        pass",
        "match (x := q()):\n        case _:\n            pass",
    ] {
        assert_eq!(over(statement), "killed", "{statement}");
    }
}
