use super::local_names::{extract, FileScopes, Verdict};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite};
use crate::languages::Language;
use crate::resolution::{DropReason, GoSatisfierMemo};
use std::collections::{BTreeMap, BTreeSet};

const PATH: &str = "m.py";

fn parsed(path: &str, source: &str) -> ParsedFile {
    ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap()
}

fn files(source: &str) -> BTreeMap<String, ParsedFile> {
    BTreeMap::from([(PATH.to_string(), parsed(PATH, source))])
}

fn facts(source: &str) -> FileScopes {
    extract(&files(source)).remove(PATH).unwrap()
}

fn check(source: &str, probes: &[(&str, &str, Option<Verdict<'_>>)]) {
    let facts = facts(source);
    for (anchor, name, expected) in probes {
        let at = source.find(anchor).unwrap_or_else(|| panic!("{anchor}"));
        assert_eq!(facts.verdict(at, name), *expected, "{name} at {anchor}");
    }
}

#[test]
fn every_strong_binding_form_of_the_function_scope_counts() {
    let src = "\
def f(a, b=1, *c, d, e: int = 2, f2: str = 'x', **g):
    h = 1
    i: int = 2
    j: int
    k += 1
    for l, (m, *n) in z: pass
    with ctx() as o, open_pair() as (u, v): pass
    try: pass
    except E as p: pass
    try: pass
    except* Group as seen: pass
    try: pass
    except* NoAlias: pass
    if (q := 1): pass
    (r) = 1
    [s, t] = z
    obj.a = 1
    table[0] = 2
    for self.x in z: pass
    return marker()
";
    let facts = facts(src);
    let at = src.find("marker()").unwrap();
    for name in "a b c d e f2 g h i j k l m n o p q r s t u v seen".split(' ') {
        assert_eq!(facts.verdict(at, name), Some(Verdict::Local), "{name}");
    }
    for name in [
        "int", "str", "z", "obj", "table", "self", "x", "Group", "NoAlias",
    ] {
        assert_eq!(facts.verdict(at, name), None, "{name}");
    }
}

#[test]
fn match_captures_are_bound_and_classes_and_values_are_not() {
    let src = "\
def f(value):
    match value:
        case Point(x=a, y=[b, *rest]) as whole: pass
        case {'k': c, **others}: pass
        case Color.RED | other: pass
        case d: pass
    return marker()
";
    let facts = facts(src);
    let at = src.find("marker()").unwrap();
    for name in ["a", "b", "rest", "whole", "c", "others", "other", "d"] {
        assert_eq!(facts.verdict(at, name), Some(Verdict::Local), "{name}");
    }
    for name in ["Point", "Color", "RED", "x", "y", "k"] {
        assert_eq!(facts.verdict(at, name), None, "{name}");
    }
}

#[test]
fn declarations_imports_and_empty_functions_control_outward_lookup() {
    check(
        "\
def outer(x, y, a, b, c, d):
    def empty():
        return empty_marker()
    def mixed():
        nonlocal x
        x = 1
        global y
        y = 2
        import a.mod
        import lib as b
        from lib import c, name as d
        from lib import plain as renamed
        return mixed_marker()
    return outer_marker()
",
        &[
            ("empty_marker", "x", Some(Verdict::Local)),
            ("empty_marker", "missing", None),
            ("mixed_marker", "x", Some(Verdict::Local)),
            ("mixed_marker", "y", None),
            ("mixed_marker", "a", None),
            ("mixed_marker", "b", None),
            ("mixed_marker", "c", None),
            ("mixed_marker", "d", None),
            ("mixed_marker", "renamed", None),
            ("outer_marker", "y", Some(Verdict::Local)),
        ],
    );
}

#[test]
fn function_headers_use_the_enclosing_scope() {
    check(
        "\
@top_deco(cb())
def outer(cb, v=cb()):
    @deco(cb(1), missing(1))
    def inner(missing: cb(2) = cb(3)) -> cb(4):
        return cb(5), missing(5)
    return cb(6)
",
        &[
            ("cb()", "cb", None),
            ("v=cb()", "cb", None),
            ("cb(1)", "cb", Some(Verdict::Local)),
            ("missing(1)", "missing", None),
            ("cb(2)", "cb", Some(Verdict::Local)),
            ("cb(3)", "cb", Some(Verdict::Local)),
            ("cb(4)", "cb", Some(Verdict::Local)),
            ("cb(5)", "cb", Some(Verdict::Local)),
            ("missing(5)", "missing", Some(Verdict::Local)),
            ("cb(6)", "missing", None),
        ],
    );
}

#[test]
fn nested_class_headers_methods_and_private_names() {
    check(
        "\
def outer(cb, __private, __dunder__):
    @deco(cb(1))
    class C(cb(2), metaclass=cb(3)):
        cb(4)
        __private(4)
        attr = 4
        def method(self, v=cb(5)):
            return cb(6), attr(6), __private(6), __dunder__(6)
    return cb(7), __private(7)
",
        &[
            ("cb(1)", "cb", Some(Verdict::Local)),
            ("cb(2)", "cb", Some(Verdict::Local)),
            ("cb(3)", "cb", Some(Verdict::Local)),
            ("cb(4)", "cb", None),
            ("__private(4)", "__private", None),
            ("cb(5)", "cb", None),
            ("cb(6)", "cb", Some(Verdict::Local)),
            ("attr(6)", "attr", None),
            ("__private(6)", "__private", None),
            ("__dunder__(6)", "__dunder__", Some(Verdict::Local)),
            ("cb(7)", "cb", Some(Verdict::Local)),
            ("__private(7)", "__private", Some(Verdict::Local)),
        ],
    );
}

#[test]
fn scopes_in_headers_include_lambdas_comprehensions_and_walruses() {
    check(
        "\
def outer(items, parent):
    @deco(lambda d, v=d(1): d(2))
    def inner(v: [t(3) for t in items] = (cb := parent)) -> (lambda r: r(4)):
        return d(5), t(5), r(5), cb(5)
    class C(make(lambda base: base(6)), metaclass=meta({key(7) for key in items})):
        pass
    return cb(8), base(8), key(8)
",
        &[
            ("d(1)", "d", None),
            ("d(2)", "d", Some(Verdict::Local)),
            ("t(3)", "t", Some(Verdict::Local)),
            ("r(4)", "r", Some(Verdict::Local)),
            ("d(5)", "d", None),
            ("t(5)", "t", None),
            ("r(5)", "r", None),
            ("cb(5)", "cb", Some(Verdict::Local)),
            ("base(6)", "base", Some(Verdict::Local)),
            ("key(7)", "key", Some(Verdict::Local)),
            ("cb(8)", "cb", Some(Verdict::Local)),
            ("base(8)", "base", None),
            ("key(8)", "key", None),
        ],
    );
}

#[test]
fn comprehensions_and_lambdas_follow_evaluation_regions() {
    check(
        "\
def outer(items, cb):
    a = [x(1) for x in x(2) for y in x(3) if x(4)]
    b = [[z(5) for z in x(6)] for x in cb(7)]
    c = [x(8) for x in (lambda y: y(9))(items)]
    d = {x(10): (bound := x) for x in items}
    e = lambda v=cb(11): ((owned := v), [owned(12) for z in items])
    return bound(13), owned(14), x(15)
",
        &[
            ("x(1)", "x", Some(Verdict::Local)),
            ("x(2)", "x", None),
            ("x(3)", "x", Some(Verdict::Local)),
            ("x(4)", "x", Some(Verdict::Local)),
            ("z(5)", "z", Some(Verdict::Local)),
            ("x(6)", "x", Some(Verdict::Local)),
            ("cb(7)", "cb", Some(Verdict::Local)),
            ("x(8)", "x", Some(Verdict::Local)),
            ("y(9)", "y", Some(Verdict::Local)),
            ("y(9)", "x", None),
            ("x(10)", "x", Some(Verdict::Local)),
            ("cb(11)", "cb", Some(Verdict::Local)),
            ("owned(12)", "owned", Some(Verdict::Local)),
            ("bound(13)", "bound", Some(Verdict::Local)),
            ("owned(14)", "owned", None),
            ("x(15)", "x", None),
        ],
    );
}

#[test]
fn languages_and_identifier_normalization_bound_the_facts() {
    let sources = BTreeMap::from([
        ("m.js".into(), parsed("m.js", "function f(a) { a(); }")),
        ("m.py".into(), parsed("m.py", "def f(a): return a() # café")),
        (
            "unicode.py".into(),
            parsed("unicode.py", "def f(a): return a() + K"),
        ),
        (
            "module.py".into(),
            parsed("module.py", "mod = lambda cb: cb()"),
        ),
    ]);
    let all = extract(&sources);
    // Every Python file carries its #1087 census; only `m.py` has scope facts.
    assert_eq!(
        all.keys().map(String::as_str).collect::<Vec<_>>(),
        ["m.py", "module.py", "unicode.py"]
    );
    assert_eq!(all["unicode.py"].verdict(17, "a"), None);
    assert_eq!(all["module.py"].verdict(17, "cb"), None);
    assert_eq!(all[PATH].verdict(0, "a"), None);
    assert_eq!(all[PATH].verdict(sources[PATH].source.len(), "a"), None);
    assert_eq!(
        all[PATH].verdict(sources[PATH].source.find("a()").unwrap(), "a"),
        Some(Verdict::Local)
    );
}

#[test]
fn only_single_unmixed_definitions_certify_a_target() {
    let src = "\
def outer(cb, rebound):
    def rebound(): pass
    def imported(): pass
    from lib import imported
    class Twice: pass
    class Twice: pass
    class Replaced: pass
    Replaced = 42
    def Other(): pass
    class Other: pass
    def deleted(): pass
    def plain(): pass
    def generic(): pass
    del deleted, obj.cb
    type plain = str
    type generic[T] = list[T]
    def global_name(): pass
    def middle():
        global global_name
        return global_name()
    def helper(): pass
    def nested():
        nonlocal helper
        return helper()
    class Unique: pass
    class Meta(metaclass=make): pass
    @deco
    class Decorated: pass
    class Based(Base, metaclass=make): pass
    class BasedOnly(Base): pass
    class Splat(**opts): pass
    return marker()
";
    let facts = facts(src);
    let at = src.find("marker()").unwrap();
    for name in [
        "rebound",
        "imported",
        "Twice",
        "Replaced",
        "Other",
        "deleted",
        "plain",
        "generic",
        "T",
        "cb_missing",
    ] {
        assert_eq!(facts.verdict(at, name), None, "{name}");
    }
    assert_eq!(facts.verdict(at, "Unique"), Some(Verdict::Class));
    for name in ["Meta", "Decorated", "Based", "BasedOnly", "Splat"] {
        assert_eq!(facts.verdict(at, name), None, "{name}");
    }
    assert_eq!(facts.verdict(at, "cb"), Some(Verdict::Local));
    assert!(matches!(
        facts.verdict(at, "global_name"),
        Some(Verdict::Def(_))
    ));
    assert_eq!(
        facts.verdict(src.find("return global_name()").unwrap(), "global_name"),
        None
    );
    assert!(matches!(
        facts.verdict(src.find("return helper()").unwrap(), "helper"),
        Some(Verdict::Def(_))
    ));
}

fn sites<'a>(graph: &'a CallGraph, source: &str, call: &str) -> Vec<&'a CallSite> {
    let start = source.find(call).unwrap();
    let rows: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|s| s.caller.file == PATH && s.start_byte == start)
        .collect();
    assert!(!rows.is_empty(), "missing {call}");
    rows
}

#[test]
fn a_decorated_def_survives_the_filter_for_each_owner() {
    let source = "\
def helper(x): return x
def outer():
    @deco
    def helper(x): return x
    def reader():
        return helper(1)
    return reader()
";
    let graph = CallGraph::build(&files(source));
    let calls = sites(&graph, source, "helper(1)");
    assert_eq!(
        calls
            .iter()
            .map(|s| s.caller.name.as_str())
            .collect::<BTreeSet<_>>(),
        BTreeSet::from(["outer", "reader"])
    );
    let memo = GoSatisfierMemo::new(&graph);
    for site in calls {
        let result = graph.resolve_call_site_full(site);
        assert_eq!(result, memo.resolve_call_site_full(site));
        assert_eq!(result.resolved.len(), 1);
        assert_eq!(result.resolved[0].target.start_line, 3);
        assert_eq!(
            result.resolved[0].kind,
            crate::resolution::ResolutionKind::LocalDef
        );
        assert_eq!(result.drop, None);
    }
}

#[test]
fn removal_only_filter_handles_missing_wrong_and_qualified_candidates() {
    let source = "\
from library import target
class C:
    def target(self): pass
    def outer(self):
        def target(x): pass
        target(1)
        return self.target()
";
    let mut sources = files(source);
    sources.insert(
        "library.py".into(),
        parsed("library.py", "def target(x): return x"),
    );
    let mut graph = CallGraph::build(&sources);
    let site = sites(&graph, source, "target(1)")[0].clone();
    let qualified = graph
        .calls
        .values()
        .flatten()
        .find(|s| s.callee_name == "target" && s.qualifier.is_some())
        .unwrap();
    let qualified_route = graph.resolve_call_site_candidates_route(qualified, None);
    assert_eq!(qualified_route.resolved.len(), 1);
    assert_eq!(qualified_route.resolved[0].target.start_line, 3);
    assert_eq!(graph.resolve_call_site_full(qualified), qualified_route);
    let route = graph.resolve_call_site_candidates_route(&site, None);
    assert_eq!(route.resolved.len(), 1, "{route:?}");
    assert_eq!(route.resolved[0].target.file, "library.py");
    assert_eq!(
        graph.resolve_call_site_full(&site).drop,
        Some(DropReason::UnknownName)
    );
    let mut unpositioned = site.clone();
    unpositioned.end_byte = unpositioned.start_byte;
    assert_eq!(graph.resolve_call_site_full(&unpositioned), route);

    graph.functions.remove("target");
    let result = graph.resolve_call_site_full(&site);
    assert!(result.resolved.is_empty());
    assert_eq!(result.drop, Some(DropReason::UnknownName));
}

#[test]
fn call_graph_roundtrip_removal_and_subset_merge_update_per_file_facts() {
    let old = "def target(x): return x\ndef caller(target): return target(1)\n";
    let new = "def target(x): return x\ndef caller(value): return target(1)\n";
    let mut sources = files(old);
    sources.insert(
        "stay.py".into(),
        parsed("stay.py", "def keep(cb): return cb()\n"),
    );
    let full = CallGraph::build(&sources);
    let bytes = bincode::serialize(&full).unwrap();
    let mut restored: CallGraph = bincode::deserialize(&bytes).unwrap();
    assert_eq!(restored.python_local_names, full.python_local_names);
    let site = sites(&restored, old, "target(1)")[0];
    assert_eq!(
        restored.resolve_call_site_full(site).drop,
        Some(DropReason::UnknownName)
    );

    let changed = BTreeSet::from([PATH.to_string()]);
    restored.remove_files(&changed);
    assert!(!restored.python_local_names.contains_key(PATH));
    assert_eq!(
        restored.python_local_names["stay.py"],
        full.python_local_names["stay.py"]
    );
    sources.insert(PATH.into(), parsed(PATH, new));
    restored.merge(CallGraph::build_direct_subset(&sources, &changed));
    let rebuilt = CallGraph::build(&sources);
    assert_eq!(restored.python_local_names, rebuilt.python_local_names);
    let site = sites(&restored, new, "target(1)")[0];
    assert_eq!(restored.resolve_call_site_full(site).resolved.len(), 1);
}

#[test]
fn a_nonlocal_rebinding_withdraws_the_enclosing_definition_and_the_deferral() {
    let src = "\
def outer(cb):
    def f(): pass
    def g(): pass
    class K: pass
    n = None
    def install():
        nonlocal f, n, K
        def f(): pass
        def n(): pass
        class K: pass
        return n()
    def writer():
        nonlocal g
        g = other
    def reader():
        return f() + g() + K() + marker()
    return reader
";
    let facts = facts(src);
    let at = src.find("marker()").unwrap();
    // The enclosing `def f`/`def g`/`class K` can be replaced by a descendant's store.
    for name in ["f", "g", "K"] {
        assert_eq!(facts.verdict(at, name), None, "{name} at the reader");
    }
    // `nonlocal n` followed by `def n` binds the cell to a function: no local certificate.
    assert_eq!(facts.verdict(src.find("return n()").unwrap(), "n"), None);
    // A plain assignment under `nonlocal` still defers to the enclosing local.
    assert_eq!(
        facts.verdict(src.find("g = other").unwrap(), "n"),
        Some(Verdict::Local)
    );
}

#[test]
fn a_nonlocal_in_a_class_suite_withdraws_the_enclosing_definition() {
    let src = "\
def outer():
    def f(): pass
    def g(): pass
    class Writer:
        nonlocal f
        f = lookup()
    class Reader:
        nonlocal g
        value = g
    return marker()
";
    let facts = facts(src);
    let at = src.find("marker()").unwrap();
    // Any class-suite `nonlocal` can store into the cell: keep the route for both names.
    assert_eq!(facts.verdict(at, "f"), None);
    assert_eq!(facts.verdict(at, "g"), None);
}
