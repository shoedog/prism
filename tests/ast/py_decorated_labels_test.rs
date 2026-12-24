//! Labels of decorated Python functions (Refs #1085): the owner node of a decorated function is its
//! `decorated_definition`, and its own `function_definition` is not a nested callable. A decorated
//! function's def-use labels are those of the same function without the decorator.
//!
//! `twin` states that directly: every pair of the undecorated function carries the same label under
//! the decorator. A formal's def sits on the owner's first line, the first decorator's line, so the
//! comparison maps that line back to the `def` line. The decorated function can hold more pairs:
//! rules U and D of the pruner are off for it by a documented rule (`control_rules_u_and_d_stay_off`).
//! Rows marked `control` pass on the base too.
use crate::common::*;
use prism::cpg::{FlowConfidence, FlowDoubt};

type Row = (String, usize, usize, &'static str);

/// (name, def line, use line, label) of every labelled pair.
fn rows(lang: Language, src: &str) -> Vec<Row> {
    let parsed = ParsedFile::parse("t.src", src, lang).unwrap();
    assert!(!parsed.tree.root_node().has_error(), "{src}");
    let graph = CodePropertyGraph::build(&BTreeMap::from([("t.src".to_owned(), parsed)]));
    let mut out: Vec<Row> = graph
        .dfg
        .labels()
        .map(|(e, l)| {
            let label = match l {
                FlowConfidence::Exact => "exact",
                FlowConfidence::NameOnly(FlowDoubt::Killed { .. }) => "killed",
                FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete) => "incomplete",
                FlowConfidence::NameOnly(FlowDoubt::SameLine) => "sameline",
                FlowConfidence::NameOnly(_) => "other",
            };
            (e.from.path.to_string(), e.from.line, e.to.line, label)
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn py(src: &str) -> Vec<Row> {
    rows(Language::Python, src)
}

fn label(rows: &[Row], name: &str, d: usize, u: usize) -> Vec<&'static str> {
    rows.iter()
        .filter(|r| r.0 == name && r.1 == d && r.2 == u)
        .map(|r| r.3)
        .collect()
}

/// Label of `def` with `decorators` (one string, a line each) above it, and the check that every
/// pair of the undecorated function has the same label there. The undecorated source keeps blank
/// lines in place of the decorators, so only the line of a formal's def differs.
fn twin(decorators: &str, def: &str) -> Vec<Row> {
    let n = decorators.lines().count();
    let plain = py(&format!("{}{def}", "\n".repeat(n)));
    let decorated = py(&format!("{decorators}{def}"));
    assert!(!plain.is_empty(), "no pair to compare: {def}");
    for (name, d, u, want) in &plain {
        let d = if *d == n + 1 { 1 } else { *d };
        assert_eq!(
            label(&decorated, name, d, *u),
            label(&plain, name, if d == 1 { n + 1 } else { d }, *u),
            "{name}@{d}->{name}@{u} is {want} without the decorator\n{decorators}{def}\nplain {plain:?}\ndecorated {decorated:?}"
        );
    }
    decorated
}

// --- a formal read by its own function ---

#[test]
fn d01_formal_of_a_decorated_function_is_exact() {
    let l = twin("@deco\n", "def f(x):\n    y = x\n    return y\n");
    assert_eq!(label(&l, "x", 1, 3), ["exact"], "{l:?}");
}

#[test]
fn d02_several_decorators_and_multi_line_arguments() {
    let l = twin(
        "@a\n@b(1,\n   k=2)\n@c.d\n",
        "def f(x,\n      y=1, *args, z=None, **kw):\n    k = x\n    m = args\n    n = kw\n    return y + z\n",
    );
    for (name, u) in [("x", 7), ("args", 8), ("kw", 9), ("z", 10)] {
        assert_eq!(label(&l, name, 1, u), ["exact"], "{name} {l:?}");
    }
}

#[test]
fn d03_methods_properties_and_static_methods() {
    let src = "class K:\n    @property\n    def p(self):\n        k = 1\n        return h(self)\n    @p.setter\n    def p(self, v):\n        k = v\n        return v\n    @staticmethod\n    def s(v):\n        k = v\n        return v\n    @classmethod\n    def c(cls, v):\n        k = v\n        return cls(v)\n";
    let l = py(src);
    for (name, d, u) in [
        ("self", 2, 5),
        ("v", 6, 8),
        ("v", 6, 9),
        ("v", 10, 12),
        ("v", 10, 13),
        ("v", 14, 16),
        ("v", 14, 17),
        ("cls", 14, 17),
    ] {
        assert_eq!(label(&l, name, d, u), ["exact"], "{name} {l:?}");
    }
}

#[test]
fn d04_async_function() {
    let l = twin(
        "@deco\n",
        "async def f(x):\n    k = await x\n    return x\n",
    );
    assert_eq!(label(&l, "x", 1, 3), ["exact"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 4), ["exact"], "{l:?}");
}

#[test]
fn d05_decorated_def_inside_a_function() {
    let l = py("def deco(fn):\n    k = 1\n    @wraps(fn)\n    def inner(a):\n        z = a\n        return a\n    return inner\n");
    assert_eq!(label(&l, "a", 3, 5), ["exact"], "{l:?}");
    assert_eq!(label(&l, "a", 3, 6), ["exact"], "{l:?}");
}

#[test]
fn d06_method_of_a_decorated_class() {
    let l = py(
        "@dataclass\nclass K:\n    @deco\n    def m(self, v):\n        k = v\n        return v\n",
    );
    assert_eq!(label(&l, "v", 3, 6), ["exact"], "{l:?}");
}

#[test]
fn d07_formal_read_through_a_loop_and_a_branch() {
    let l = twin(
        "@deco\n",
        "def f(xs, x):\n    for y in xs:\n        if y:\n            use(x)\n    return x\n",
    );
    assert_eq!(label(&l, "xs", 1, 3), ["exact"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 5), ["exact"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 6), ["exact"], "{l:?}");
}

// --- the binding facts start at the same wrong place ---

/// Freeing the formal from the capture rule alone would call this pair `killed`: the formal and the
/// body's assignment were bound in two scopes (the wrapper's and the definition's).
#[test]
fn d08_a_conditional_rebind_leaves_the_formal_reaching() {
    let def = "def f(x, c):\n    if c:\n        x = 1\n    k = 2\n    return x\n";
    let l = py(&format!("@deco\n{def}"));
    assert_eq!(label(&l, "x", 1, 6), ["exact"], "{l:?}");
    assert_eq!(label(&l, "x", 4, 6), ["exact"], "{l:?}");
    twin("@deco\n", def);
}

/// The same defect where the capture rule never masked it (the read sits in a call receiver, which
/// the capture rule's collector does not enter): a false `killed` on the base.
#[test]
fn d09_a_conditional_rebind_read_in_a_receiver_is_not_killed() {
    let def = "def f(x, c):\n    if c:\n        x = 1\n    k = 2\n    return g(x).a\n";
    let l = py(&format!("@deco\n{def}"));
    assert_eq!(label(&l, "x", 1, 6), ["exact"], "{l:?}");
    twin("@deco\n", def);
}

#[test]
fn d10_an_unconditional_rebind_kills_the_formal() {
    let l = py("@deco\ndef f(x):\n    k = x\n    x = 1\n    return x\n");
    assert_eq!(label(&l, "x", 1, 3), ["exact"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 5), ["killed"], "{l:?}");
}

/// Parity rows for `with .. as` and `except .. as` binders. The labels do not depend on the list of
/// unclassified binders; `python_decorated_owner_lists_its_unclassified_binders` (library) pins that.
#[test]
fn d11_unclassified_binders_are_seen_under_the_decorator() {
    twin(
        "@deco\n",
        "def f(x, c):\n    k = 1\n    with c as x:\n        k = x\n    return x\n",
    );
    twin(
        "@deco\n",
        "def f(e, c):\n    try:\n        c()\n    except E as e:\n        log(e)\n    return e\n",
    );
}

/// A comprehension variable is its own binding. The file names `eval`, which turns the pruner's
/// comprehension rule off, so the label alone has to say it.
#[test]
fn d12_a_comprehension_variable_is_not_the_formal() {
    let def = "def f(x, xs):\n    a = [x for x in xs]\n    b = eval(a)\n    return b\n";
    let l = py(&format!("@deco\n{def}"));
    assert!(!label(&l, "x", 1, 3).contains(&"exact"), "{l:?}");
    twin("@deco\n", def);
}

#[test]
fn d13_a_comprehension_variable_is_not_the_body_local() {
    let def = "def f(xs):\n    x = 1\n    a = [x for x in xs]\n    b = eval(a)\n    return b\n";
    let l = py(&format!("@deco\n{def}"));
    assert!(!label(&l, "x", 3, 4).contains(&"exact"), "{l:?}");
    twin("@deco\n", def);
}

// --- real captures ---

/// The base called this `exact`: with the whole body inside "the nested callable", a body local
/// read by a lambda had its def in the same region.
#[test]
fn d14_a_lambda_capture_of_a_body_local_is_a_capture() {
    let def = "def f(x):\n    z = x\n    k = 1\n    return h(lambda: z)\n";
    let l = py(&format!("@deco\n{def}"));
    assert_eq!(label(&l, "z", 3, 5), ["incomplete"], "{l:?}");
    twin("@deco\n", def);
}

/// A line that reads a name directly and in a lambda: the capture rule is keyed by line, so the pair
/// is refused, decorated or not.
#[test]
fn d15_a_direct_read_beside_a_capture_on_one_line_is_refused_as_without_the_decorator() {
    let def = "def f(x):\n    q = x\n    k = 1\n    h(q, lambda: q.id)\n    return k\n";
    assert_eq!(
        label(&py(&format!("\n{def}")), "q", 3, 5),
        ["incomplete"],
        "the undecorated function"
    );
    let l = twin("@deco\n", def);
    assert_eq!(label(&l, "q", 3, 5), ["incomplete"], "{l:?}");
}

#[test]
fn control_c01_captures_of_a_formal_stay_captures() {
    let l = twin(
        "@deco\n",
        "def f(x):\n    k = 1\n    def g():\n        j = 1\n        return x\n    return h(lambda: x)\n",
    );
    assert_eq!(label(&l, "x", 1, 6), ["incomplete"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 7), ["incomplete"], "{l:?}");
}

#[test]
fn control_c02_a_decorator_and_a_default_read_the_enclosing_functions_name() {
    // The line graph has no statement for the line of a nested definition; the certified graph of `outer` has
    // (S4.2), and both reads see the formal.
    let l = py("def outer(x):\n    k = 1\n    @deco(x)\n    def inner(a=x):\n        z = a\n        return z\n    return inner\n");
    assert_eq!(label(&l, "x", 1, 3), ["exact"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 4), ["exact"], "{l:?}");
}

/// A decorator's own `x` is the enclosing scope's name, never the formal.
#[test]
fn control_c03_the_owners_decorator_never_reads_its_formal() {
    for src in [
        "@deco(x)\ndef f(x):\n    k = 1\n    return k\n",
        "@first\n@deco(x)\ndef f(x):\n    k = 1\n    return k\n",
        "@first\n@deco(lambda: x)\ndef f(x):\n    k = 1\n    return k\n",
        "@first\n@deco(lambda x: x)\ndef f(x):\n    k = 1\n    return k\n",
    ] {
        let l = py(src);
        assert!(l.iter().all(|r| r.0 != "x" || r.3 != "exact"), "{src}{l:?}");
    }
}

#[test]
fn control_c04_a_default_value_is_not_a_read_of_the_formal() {
    let l = py("@deco\ndef f(x, y=x):\n    k = 1\n    return k\n");
    assert!(l.iter().all(|r| r.0 != "x" || r.3 != "exact"), "{l:?}");
}

// --- names bound by the decorator expression itself (#1118 review 1) ---

/// The body the binding rows share: `w` is a local of `f` (bound on one arm), `y` a formal.
const REBINDS_W: &str =
    "def f(c, y=0):\n    if c:\n        w = 1\n    k = 2\n    g(y)\n    return w\n";

/// A name bound in a decorator belongs to the scope around the function. Every pair from it into the
/// function is kept and `incomplete`; the function's own pairs have the undecorated labels.
fn binds_outside(decorators: &str, def: &str) {
    let n = decorators.lines().count();
    let plain = py(&format!("{}{def}", "\n".repeat(n)));
    let l = py(&format!("{decorators}{def}"));
    let own = |d: usize| if d == n + 1 { 1 } else { d };
    let foreign: Vec<_> = l
        .iter()
        .filter(|r| r.0 == "w" && r.1 <= n && r.2 > n)
        .collect();
    assert!(!foreign.is_empty(), "the pairs are kept: {decorators}{l:?}");
    for r in foreign {
        assert_eq!(r.3, "incomplete", "{decorators}{def}{l:?}");
    }
    for (name, d, u, want) in &plain {
        assert_eq!(
            label(&l, name, own(*d), *u),
            [*want],
            "{name}@{d}->{name}@{u}\n{decorators}{def}{l:?}"
        );
    }
}

/// `:=` is the only form with a recorded def. Python allows it at every one of these positions.
#[test]
fn d16_a_walrus_in_a_decorator_is_not_the_functions_binding() {
    for decorator in [
        "@(w := deco)",
        "@(w := deco).m",
        "@(w := deco).m(1)",
        "@d[w := 1]",
        "@d[(w := 1):2]",
        "@route(w := 1)",
        "@route(k=(w := 1))",
        "@route(*(w := []))",
        "@route(**(w := {}))",
        "@route((w := 1), w)",
        "@route((1, (w := 1)))",
        "@route([w := 1])",
        "@route({w := 1})",
        "@route({1: (w := 1)})",
        "@route(f'{(w := 1)}')",
        "@route(1 if (w := 1) else 2)",
        "@route(a and (w := 1))",
        "@route(not (w := 1))",
        "@route(1 < (w := 1))",
        "@route(-(w := 1))",
        "@route([(w := q) for q in xs])",
        "@route([q for q in xs if (w := q)])",
        "@route({(w := q) for q in xs})",
        "@route({q: (w := q) for q in xs})",
        "@route((w := q) for q in xs)",
        "@route(lambda a=(w := 1): a)",
        "@route(lambda: (w := 1))",
        "@route(\n    w := 1)",
        "@route(1,\n    k=(w := 1))",
    ] {
        binds_outside(&format!("{decorator}\n"), REBINDS_W);
    }
}

#[test]
fn d17_stacked_decorators_that_bind() {
    for decorators in [
        "@(w := deco)\n@other\n",
        "@other\n@(w := deco)\n",
        // Two bindings outside the function are not two bindings of the function: the body's own
        // pair was `killed` by the first line.
        "@(w := deco)\n@(w := deco2)\n",
        "@route((w := 1), (w := 2))\n",
    ] {
        binds_outside(decorators, REBINDS_W);
    }
}

#[test]
fn d18_a_decorator_binding_and_the_shapes_of_the_function() {
    for def in [
        // read only: the value is the enclosing name's, which prism does not prove
        "def f(c):\n    k = 2\n    return w\n",
        "def f(c):\n    w = 2\n    return w\n",
        "async def f(c):\n    if c:\n        w = 1\n    k = 2\n    return w\n",
        "def f(c):\n    for w in c:\n        g(w)\n    return w\n",
        "def f(c):\n    if c:\n        w = q()\n    k = 2\n    return w.a\n",
    ] {
        binds_outside("@(w := deco)\n", def);
    }
}

#[test]
fn d19_a_binding_decorator_on_a_method_and_on_a_nested_function() {
    let l = py("class K:\n    @(w := deco)\n    def f(self, c):\n        if c:\n            w = 1\n        k = c\n        return w\n");
    assert_eq!(label(&l, "w", 2, 5), ["incomplete"], "{l:?}");
    assert_eq!(label(&l, "w", 2, 7), ["incomplete"], "{l:?}");
    assert_eq!(label(&l, "w", 5, 7), ["exact"], "{l:?}");
    assert_eq!(label(&l, "c", 2, 6), ["exact"], "{l:?}");
    // Both owners hold the nested pairs: neither the enclosing nor the nested one may prove them.
    let l = py("def outer(c):\n    z = 1\n    @(w := deco)\n    def f(v):\n        if v:\n            w = 1\n        k = 2\n        return w\n    return w\n");
    for u in [6, 8] {
        assert_eq!(label(&l, "w", 3, u), ["incomplete"], "{l:?}");
    }
}

/// A genuine formal on the reported line (the first decorator's) beside a decorator binding.
#[test]
fn d20_a_formal_keeps_its_label_beside_a_decorator_binding() {
    let l = twin(
        "@(w := deco)\n",
        "def f(x, c):\n    k = 2\n    g(x)\n    return c\n",
    );
    assert_eq!(label(&l, "x", 1, 4), ["exact"], "{l:?}");
    assert_eq!(label(&l, "c", 1, 5), ["exact"], "{l:?}");
    // The same name: the graph keeps one pair for both defs (path and line), so it cannot be `exact`.
    let l = py("@(x := deco)\ndef f(x):\n    k = 2\n    return x\n");
    assert!(
        matches!(label(&l, "x", 1, 4)[..], ["incomplete" | "sameline"]),
        "{l:?}"
    );
}

// --- the header of a nested definition runs in the enclosing function ---

/// `v@d -> v@u` of `def f(a, z)` holding `body` under `if a:`, with and without a decorator on `f`.
/// Both must agree; `u` is counted in the undecorated source.
fn nested(body: &str, u: usize) -> &'static str {
    let def = format!("def f(a, z):\n    v = z\n    if a:\n{body}    return a\n");
    let plain = py(&def);
    let decorated = py(&format!("@app\n{def}"));
    let want = label(&plain, "v", 2, u);
    assert_eq!(want.len(), 1, "{def}{plain:?}");
    assert_eq!(label(&decorated, "v", 3, u + 1), want, "{def}{decorated:?}");
    want[0]
}

/// Only a decorator or a default without a lambda or generator, of a definition that opens the body
/// of an `if`, loop or `try` (`d23` for the place).
#[test]
fn d21_eager_reads_in_the_header_of_a_nested_decorated_definition_are_no_captures() {
    for (body, u) in [
        (
            "        @g(v)\n        def h(b):\n            return b\n",
            4,
        ),
        (
            "        @g\n        @k(v)\n        def h(b):\n            return b\n",
            5,
        ),
        (
            "        @g(v)\n        async def h(b):\n            return b\n",
            4,
        ),
        ("        @g\n        def h(b=v):\n            return b\n", 5),
        ("        @g\n        def h(v=v):\n            return v\n", 5),
        (
            "        @g\n        def h(\n            b=v,\n        ):\n            return b\n",
            6,
        ),
        (
            "        @g\n        def h(b: k = v):\n            return b\n",
            5,
        ),
        (
            "        @g\n        def h(*, b={v for _ in a}):\n            return b\n",
            5,
        ),
        (
            "        @g([v for _ in a])\n        def h(b):\n            return b\n",
            4,
        ),
        (
            "        @g({v: v for _ in a})\n        def h(b):\n            return b\n",
            4,
        ),
        // A lambda in one decorator defers nothing in another, nor in a default.
        (
            "        @g(lambda: z)\n        @k(v)\n        def h(b):\n            return b\n",
            5,
        ),
        (
            "        @g(lambda: z)\n        def h(b=v):\n            return b\n",
            5,
        ),
        // The first decorator reads `v`, the body captures it on another line.
        (
            "        @g(v)\n        def h(b):\n            return v\n",
            4,
        ),
        ("        @g(v)\n        class H:\n            pass\n", 4),
        (
            "        # note\n        @g(v)\n        def h(b):\n            return b\n",
            5,
        ),
    ] {
        assert_eq!(nested(body, u), "exact", "{body}");
    }
}

/// #1118 extra review: a header line has no CFG node, so its read sits on the header of the
/// enclosing compound statement, where a value overwritten in between is still live. A function whose graph
/// is certified (S4.2: no loop, `try` or `with`) reads it at its own place. The label of
/// `func@2 -> func@u`, the same with and without a decorator on the owner.
fn stale(body: &str, u: usize) -> &'static str {
    let def = format!("def f(flag, xs):\n    func = None\n{body}    return flag\n");
    let plain = label(&py(&def), "func", 2, u);
    let decorated = label(&py(&format!("@app\n{def}")), "func", 3, u + 1);
    assert_eq!(plain, decorated, "{def}");
    assert_eq!(plain.len(), 1, "{def}");
    plain[0]
}

#[test]
fn d23_a_header_read_after_other_statements_of_the_block_never_sees_the_old_value() {
    let inner =
        "        @wraps(func)\n        def inner(_func=func):\n            return _func()\n";
    for head in [
        "    if flag:\n",
        "    for name in xs:\n",
        "    while flag:\n",
        "    with flag:\n",
        "    try:\n",
    ] {
        let tail = if head.contains("try") {
            "    finally:\n        pass\n"
        } else {
            ""
        };
        let certified = ["if", "for", "while"]
            .iter()
            .any(|word| head.contains(word));
        let want = if certified { "killed" } else { "incomplete" };
        let body = format!("{head}        func = get_fn()\n{inner}{tail}");
        assert_eq!([stale(&body, 5), stale(&body, 6)], [want; 2], "{body}");
        let body = format!("{head}        func = get_fn()\n        log(1)\n{inner}{tail}");
        assert_eq!([stale(&body, 6), stale(&body, 7)], [want; 2], "{body}");
    }
    for (body, u) in [
        // Writes that are no CFG statement, or sit on the header itself.
        (
            "    if flag:\n        with q() as func:\n            pass\n",
            6,
        ),
        ("    if flag:\n        with q() as func:\n    ", 5),
        ("    if (func := flag):\n", 4),
        ("    while (func := flag):\n", 4),
        // An arm that is not the first of a function that is refused (accepted: the value is right there).
        ("    try:\n        pass\n    except E:\n", 6),
    ] {
        let inner = if body.ends_with(":\n    ") {
            "        @wraps(func)\n            def inner():\n                return 1\n"
        } else {
            "        @wraps(func)\n        def inner():\n            return 1\n"
        };
        assert_ne!(
            stale(&format!("{body}{inner}"), u),
            "exact",
            "{body}{inner}"
        );
    }
    // The same in a function with a certified graph: an import is a statement, and each arm has its own route.
    for (body, u, want) in [
        ("    if flag:\n        from m import func\n", 5, "killed"),
        ("    if flag:\n        pass\n    else:\n", 6, "exact"),
        ("    if flag:\n        pass\n    elif xs:\n", 6, "exact"),
    ] {
        let inner = "        @wraps(func)\n        def inner():\n            return 1\n";
        assert_eq!(stale(&format!("{body}{inner}"), u), want, "{body}{inner}");
    }
    for (head, tail) in [
        ("    if func:\n", ""),
        ("    if (\n        func\n    ):\n", ""),
        ("    for name in xs:\n", ""),
        ("    while flag:\n", ""),
        ("    try:\n", "    finally:\n        pass\n"),
    ] {
        let u = 3 + head.lines().count();
        let body = format!("{head}{inner}{tail}");
        assert_eq!(
            [stale(&body, u), stale(&body, u + 1)],
            ["exact"; 2],
            "{body}"
        );
    }
}

/// The shape of django's `SeleniumTestCaseBase.__init_subclass__`: `@wraps(func)` and a default
/// inside a loop of a decorated method keep the base's labels.
#[test]
fn d22_wraps_and_a_default_of_a_nested_decorated_function() {
    let l = py("class K:\n    @classmethod\n    def c(cls, xs):\n        for name in xs:\n            func = get(cls, name)\n            if func:\n                @wraps(func)\n                def test(self, _func=func):\n                    return _func(self)\n                put(cls, name, test)\n        return cls\n");
    assert_eq!(label(&l, "func", 5, 7), ["exact"], "{l:?}");
    assert_eq!(label(&l, "func", 5, 8), ["exact"], "{l:?}");
}

/// What the header defers stays a capture, and so does the body.
#[test]
fn c06_deferred_reads_in_a_nested_decorated_definition_stay_captures() {
    for (body, u) in [
        ("        @g(lambda: v)\n        def h(b):\n            return b\n", 4),
        // A generator runs when it is consumed, and an annotation may never run (#1118 review 3).
        ("        @g(v for _ in a)\n        def h(b):\n            return b\n", 4),
        ("        @g\n        def h(b=(v for _ in a)):\n            return b\n", 5),
        ("        @g\n        def h(b: v):\n            return b\n", 5),
        ("        @g\n        def h(b: v = 1):\n            return b\n", 5),
        ("        @g\n        def h(*b: v):\n            return b\n", 5),
        ("        @g\n        def h(b) -> v:\n            return b\n", 5),
        // Fail closed: one deferred part makes the whole decorator or default deferred.
        ("        @g(lambda cb=(lambda: v): cb)\n        def h(b):\n            return b\n", 4),
        // Of a decorated class only the decorators are read as code of the owner.
        ("        @g\n        class H(v):\n            pass\n", 5),
        ("        @g\n        class H:\n            b = v\n", 6),
        ("        class H:\n            @g(v)\n            def m(self):\n                return 1\n", 5),
        ("        @g\n        def h(b=lambda: v):\n            return b\n", 5),
        ("        @g\n        def h(\n            b=lambda: v,\n        ):\n            return b\n", 6),
        ("        @g\n        def h(b: k(lambda: v)):\n            return b\n", 5),
        ("        @g\n        def h(b) -> k(lambda: v):\n            return b\n", 5),
        ("        @g\n        def h(b):\n            return v\n", 6),
        ("        @g(v)\n        def h(b):\n            return v\n", 6),
        ("        @g\n        class H:\n            def m(self):\n                return v\n", 7),
        ("        @g\n        class H(k(lambda: v)):\n            pass\n", 5),
        // The graph keeps one use of a path per line, so an eager read beside a deferred one is
        // refused with it (`d15`).
        ("        @g(v, lambda: v)\n        def h(b):\n            return b\n", 4),
    ] {
        assert_eq!(nested(body, u), "incomplete", "{body}");
    }
    // The default of a lambda, and what stands on a line without it, is evaluated with the decorator. The line graph refuses the whole decorator;
    // the certified graph reads each part at its own time (S4.2).
    for (body, u) in [
        ("        @g(lambda cb=v: cb)\n        def h(b):\n            return b\n", 4),
        ("        @g(\n            v,\n            lambda: z,\n        )\n        def h(b):\n            return b\n", 5),
    ] {
        assert_eq!(nested(body, u), "exact", "{body}");
    }
}

/// The header of a nested definition without a decorator is as on the base.
#[test]
fn control_c07_the_header_of_a_plain_nested_definition_is_unchanged() {
    for (body, u) in [
        ("        def h(b=v):\n            return b\n", 4),
        ("        def h(b: v):\n            return b\n", 4),
        ("        class H(v):\n            pass\n", 4),
        ("        class H:\n            b = v\n", 5),
    ] {
        assert_eq!(nested(body, u), "exact", "{body}");
    }
}

/// The other binding forms a decorator expression can hold (lambda parameters, comprehension
/// targets) have no recorded def, so no pair starts at them.
#[test]
fn control_c05_decorator_binders_without_a_def_add_no_pair() {
    for decorator in [
        "@route(lambda w: w)",
        "@route(lambda w=1: w)",
        "@route(lambda w, /: w)",
        "@route(lambda *, w: w)",
        "@route(lambda *w: w)",
        "@route(lambda **w: w)",
        "@route([w for w in xs])",
        "@route({w for w in xs})",
        "@route({w: 1 for w in xs})",
        "@route(w for w in xs)",
        "@route([w for (w) in xs])",
        "@route([w for w, z in xs])",
        "@route([w for [w, z] in xs])",
        "@route([w for z, *w in xs])",
        "@route([w for z in xs for w in z])",
        "@route([1 for w.a in xs])",
        "@route([1 for w[0] in xs])",
    ] {
        let l = py(&format!("{decorator}\n{REBINDS_W}"));
        assert!(l.iter().all(|r| r.0 != "w" || r.1 != 1), "{decorator}{l:?}");
        assert_eq!(label(&l, "w", 4, 7), ["exact"], "{decorator}{l:?}");
    }
}

#[test]
fn control_rules_u_and_d_stay_off() {
    // Rule D would drop `x@3->x@5` and rule U `x@3->x@4` of the undecorated function.
    let def = "def f(c):\n    x = c\n    x = 1\n    return x\n";
    assert!(label(&py(&format!("\n{def}")), "x", 3, 5).is_empty());
    let l = py(&format!("@deco\n{def}"));
    assert_eq!(label(&l, "x", 3, 5), ["killed"], "{l:?}");
}

/// JS and TS keep a decorator beside or inside the `method_definition`, which stays the owner.
#[test]
fn control_js_ts_decorated_methods_are_exact_already() {
    for lang in [Language::JavaScript, Language::TypeScript] {
        let l = rows(
            lang,
            "class A {\n  @dec((z) => z)\n  m(x) {\n    const y = x;\n    return y;\n  }\n}\n",
        );
        let x: Vec<_> = l.iter().filter(|r| r.0 == "x" && r.2 == 4).collect();
        assert!(x.len() == 1 && x[0].3 == "exact", "{lang:?} {l:?}");
    }
}
