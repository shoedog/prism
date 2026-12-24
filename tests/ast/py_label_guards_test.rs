//! Three guards on Python data-flow labels (Refs #1126), each against a constructed wrong `exact`:
//!
//! 1. a write of the name under deferred execution (a walrus in a generator nobody consumed on the
//!    spot), and a read in a lazy `type` alias;
//! 2. the header of a nested decorated definition where a target or a read has two spellings (NFKC
//!    normalization, class-private mangling);
//! 3. such a header below a class body, whose statements are no CFG nodes.
//!
//! Rows named `control` pass on the base too. The programs were run on CPython 3.13 for the value the
//! read sees.
use crate::common::*;
use prism::cpg::{FlowConfidence, FlowDoubt};

/// The labels of `name@d -> name@u`, one per owner that holds the pair: an enclosing function holds
/// the pairs of the functions nested in it too, as captures.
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
    let found = labels(src, name, d, u);
    assert_eq!(found.len(), 1, "{name}@{d}->{u} {found:?}\n{src}");
    found[0]
}

/// Every row whose label is not `want`, so a table shows all of its failures at once.
fn expect<L: PartialEq + std::fmt::Debug>(want: L, rows: impl IntoIterator<Item = (String, L)>) {
    let rows: Vec<_> = rows.into_iter().collect();
    let wrong: Vec<_> = rows.iter().filter(|(_, got)| *got != want).collect();
    assert!(
        wrong.is_empty(),
        "{} of {} rows are not {want:?}:\n{}",
        wrong.len(),
        rows.len(),
        wrong
            .iter()
            .map(|(row, got)| format!("{got:?}: {}\n", row.replace('\n', " | ")))
            .collect::<String>()
    );
}

/// The same label for the module-level function `src` with and without a decorator.
fn both(src: &str, name: &str, d: usize, u: usize) -> &'static str {
    let plain = label(src, name, d, u);
    let decorated = label(&format!("@app\n{src}"), name, d + 1, u + 1);
    assert_eq!(plain, decorated, "{src}");
    plain
}

fn indent(text: &str, by: usize) -> String {
    text.lines()
        .map(|line| format!("{}{line}\n", " ".repeat(by)))
        .collect()
}

/// `x = 1` after `construct`, then a call that may run it, then `return x`: the label of that pair.
fn written_later(construct: &str) -> &'static str {
    let src = format!(
        "async def f(z, c):\n{}    x = 1\n    run(z)\n    return x\n",
        indent(construct, 4)
    );
    let last = src.lines().count();
    both(&src, "x", last - 2, last)
}

// --- guard 1: deferred execution ---

/// The program of the issue: the generator writes `x` when `next` runs it, after `x = 1`.
#[test]
fn g01_a_walrus_in_a_generator_that_a_default_holds() {
    let src = "def f():\n    def pending(it=((x := n) for n in [7])):\n        return it\n    x = 1\n    next(pending())\n    if True:\n        @register(x)\n        def inner(v=x):\n            return v\n        return inner()\n";
    assert_eq!(both(src, "x", 4, 7), "incomplete");
    assert_eq!(both(src, "x", 4, 8), "incomplete");
}

#[test]
fn g02_a_generator_that_runs_later_wherever_it_stands() {
    let constructs = [
        "g = ((x := n) for n in z)",
        "g = (n for n in z if (x := n))",
        "g = ((x := n) async for n in z)",
        "g = ((lambda a=(x := n): a) for n in z)",
        "g = lambda a=((x := n) for n in z): a",
        "g = [((x := n) for n in z) for _ in c]",
        "g = ([(x := m) for m in n] for n in z)",
        // The consumer runs inside a generator that itself runs later.
        "g = (any((x := m) for m in n) for n in z)",
        // Consumers that hand out what they are given.
        "g = list(((x := m) for m in n) for n in z)",
        "g = q((x := n) for n in z)",
        "g = map(q, ((x := n) for n in z))",
        "g = chain.from_iterable((x := n) for n in z)",
        "g = next(c, ((x := n) for n in z))",
        "g = max(z, default=((x := n) for n in z))",
        // `max` and `min` compare several positional arguments, and return one of them.
        "g = max(((x := n) for n in z), c)",
        "g = min(((x := n) for n in z), c)",
        "g = max(((x := n) for n in z), None, key=q)",
        "g = min(((x := n) for n in z), *c, key=q)",
        "g = max(((x := n) for n in z), *c)",
        "g, h = ((x := n) for n in z), 1",
        "g = {'k': ((x := n) for n in z)}",
        "c.g = ((x := n) for n in z)",
        "c.append((x := n) for n in z)",
        "if (g := ((x := n) for n in z)):\n    pass",
        "match ((x := n) for n in z):\n    case g:\n        pass",
        "def p(it=((x := n) for n in z)):\n    return it",
        "@register((x := n) for n in z)\ndef p():\n    pass",
        "@register(1)\ndef p(*, it=((x := n) for n in z)):\n    return it",
        "class P(k=q((x := n) for n in z)):\n    pass",
        "with q((x := n) for n in z) as g:\n    pass",
        "async with q((x := n) for n in z) as g:\n    pass",
    ];
    expect(
        "incomplete",
        constructs.map(|construct| (construct.to_owned(), written_later(construct))),
    );
    let handed_out =
        "def f(z):\n    yield ((x := n) for n in z)\n    x = 1\n    run(z)\n    return x\n";
    assert_eq!(both(handed_out, "x", 3, 5), "incomplete");
}

/// The generator writes another spelling of the name: U+FF58 normalizes to `x`, `__x` is `_C__x` in `C`.
#[test]
fn g17_a_deferred_write_in_another_spelling() {
    let mut rows = Vec::new();
    for (head, old, written) in [
        ("", "x", "\u{ff58}"),
        ("", "\u{ff58}", "x"),
        ("class C:\n", "__x", "_C__x"),
        ("class C:\n", "_C__x", "__x"),
        ("class C:\n    class D:\n        pass\n", "_C__x", "__x"),
    ] {
        for make in [
            "g = ((W := n) for n in z)",
            "def g(it=((W := n) for n in z)):\n        return it",
        ] {
            let make = make.replace('W', written);
            let by = if head.is_empty() { 0 } else { 4 };
            let body =
                format!("def f(z):\n    {make}\n    {old} = 1\n    run(g)\n    return {old}\n");
            let src = format!("{head}{}", indent(&body, by));
            let last = src.lines().count();
            rows.push((src.clone(), label(&src, old, last - 2, last)));
        }
    }
    expect("incomplete", rows);
}

/// One spelling each: no other name is touched, and a consumed generator still proves an order.
#[test]
fn control_g18_a_deferred_write_of_another_name() {
    for (head, old, make) in [
        ("", "__x", "g = ((_C__x := n) for n in z)"),
        ("", "_C__x", "g = ((__x := n) for n in z)"),
        ("class C:\n", "x", "g = ((y := n) for n in z)"),
        ("class C:\n", "x", "g = ((__y__ := n) for n in z)"),
        ("class C:\n", "__x", "g = any((_C__x := n) for n in z)"),
        ("class C:\n", "__x", "g = [(_C__x := n) for n in z]"),
    ] {
        let by = if head.is_empty() { 0 } else { 4 };
        let body = format!("def f(z):\n    {make}\n    {old} = 1\n    run(g)\n    return {old}\n");
        let src = format!("{head}{}", indent(&body, by));
        let last = src.lines().count();
        assert_eq!(label(&src, old, last - 2, last), "exact", "{src}");
    }
}

/// A builtin consumer under another binding proves nothing.
#[test]
fn g03_a_rebound_consumer_consumes_nothing() {
    let body = "    k = any((x := n) for n in z)\n    x = 1\n    run(k)\n    return x\n";
    let sources = [
        (format!("def f(z, any):\n{body}"), 3),
        (format!("from m import any\ndef f(z):\n{body}"), 4),
        (format!("from m import q as any\ndef f(z):\n{body}"), 4),
        (format!("from m import *\ndef f(z):\n{body}"), 4),
        (format!("def any(it):\n    return it\ndef f(z):\n{body}"), 5),
        (format!("any = q\ndef f(z):\n{body}"), 4),
        (format!("def f(z):\n    global any\n{body}"), 4),
        (format!("type any = int\ndef f(z):\n{body}"), 4),
        (format!("type any[T] = int\ndef f(z):\n{body}"), 4),
        (format!("def f[any](z):\n{body}"), 3),
        (
            format!("class K[any: int]:\n    pass\ndef f(z):\n{body}"),
            5,
        ),
        (format!("for any in q:\n    pass\ndef f(z):\n{body}"), 5),
        (
            format!("match q:\n    case any:\n        pass\ndef f(z):\n{body}"),
            6,
        ),
    ];
    expect(
        "incomplete",
        sources.map(|(src, d)| (src.clone(), label(&src, "x", d, d + 2))),
    );
}

/// Eager forms and names of an inner scope leave the label.
#[test]
fn control_g04_a_write_that_has_run_or_binds_elsewhere() {
    let constructs = [
        "k = [(x := n) for n in z]",
        "k = {(x := n) for n in z}",
        "k = {n: (x := n) for n in z}",
        "def p(a=[(x := n) for n in z]):\n    return a",
        "@register([(x := n) for n in z])\ndef p():\n    pass",
        "with q([(x := n) for n in z]) as g:\n    pass",
        "k = any((x := n) for n in z)",
        "k = any(((x := n) for n in z))",
        "k = max(((x := n) for n in z), default=0)",
        "k = min(((x := n) for n in z), key=q, default=0)",
        "k = max(((x := n) for n in z), **c)",
        "k = max((  # note\n    (x := n) for n in z\n))",
        "k = min((x := n) for n in z)",
        "k = sum(((x := n) for n in z), c)",
        "k = sorted(\n    # note\n    ((x := n) for n in z),\n    key=q,\n)",
        "k = any(all((x := m) for m in n) for n in z)",
        "k = any((lambda a=(x := n): a)() for n in z)",
        "def p(a=any((x := n) for n in z)):\n    return a",
        // A lambda's body binds its own `x`.
        "g = lambda: (x := 1)",
        "g = lambda: ((x := n) for n in z)",
        "g = lambda: q((x := n) for n in z)",
        // The variable of a generator is its own too.
        "g = (x for x in z)",
    ];
    expect(
        "exact",
        constructs.map(|construct| (construct.to_owned(), written_later(construct))),
    );
    // The consumer's name can be read elsewhere.
    for read in [
        "def g(a: frozenset[str]) -> dict[str, frozenset[str]]:\n    return a",
        "def g(a: frozenset = 1, *b: frozenset) -> frozenset | None:\n    return a",
        "w: frozenset[str] = q(frozenset, *map(frozenset, w))",
        "w = q(frozenset[int])",
    ] {
        let src = format!(
            "{read}\ndef f(z):\n    k = frozenset((x := n) for n in z)\n    x = 1\n    run(k)\n    return x\n"
        );
        let last = src.lines().count();
        assert_eq!(label(&src, "x", last - 2, last), "exact", "{src}");
    }
    let member = "def f(z, np):\n    k = any((x := n) for n in z)\n    x = 1\n    run(np.any, any=k)\n    return x\n";
    assert_eq!(both(member, "x", 3, 5), "exact");
}

/// A pair that ends before the generator exists keeps its label; a loop around both, or a read that
/// is itself deferred, does not.
#[test]
fn g05_only_a_read_before_the_generator_is_released() {
    let before = "def f(z):\n    x = 1\n    run(x)\n    g = ((x := n) for n in z)\n    return g\n";
    assert_eq!(both(before, "x", 2, 3), "exact");
    let looped = "def f(z):\n    for i in z:\n        x = 1\n        run(x)\n        run((x := n) for n in z)\n    return z\n";
    assert_eq!(both(looped, "x", 3, 4), "incomplete");
    // A read before the generator that runs after it.
    let deferred = "def f(z):\n    x = 1\n    h = (x for _ in z)\n    g = ((x := n) for n in z)\n    next(g)\n    return next(h)\n";
    assert_eq!(both(deferred, "x", 2, 3), "incomplete");
    // Another name of the owner is untouched.
    let other = "def f(z):\n    g = ((x := n) for n in z)\n    y = 1\n    run(g)\n    return y\n";
    assert_eq!(both(other, "y", 3, 5), "exact");
}

/// Inside the generator its own write reaches its own read, whenever it runs: the pair keeps the doubt
/// of one statement (django's `tuple_lookups.py`; five pairs of the seven corpora are inside one).
#[test]
fn control_g16_a_pair_inside_a_deferred_generator() {
    let src = "def f(z):\n    g = chain.from_iterable(\n        (\n            x\n            if q((x := n))\n            else [x]\n        )\n        for n in z\n    )\n    return g\n";
    assert_eq!(both(src, "x", 5, 4), "sameline");
    assert_eq!(both(src, "x", 5, 6), "sameline");
}

/// Accepted cost: consumers that are no listed builtin called by its name.
#[test]
fn g15_a_consumer_outside_the_list_loses_a_true_exact() {
    let constructs = [
        "for i in ((x := n) for n in z):\n    pass",
        "k = ''.join((x := n) for n in z)",
        "k = [*((x := n) for n in z)]",
        "k = Counter((x := n) for n in z)",
    ];
    expect(
        "incomplete",
        constructs.map(|construct| (construct.to_owned(), written_later(construct))),
    );
}

/// `type A = x` evaluates `x` when `A.__value__` is first read, so a later write is what it sees.
#[test]
fn g06_a_lazy_type_alias_reads_later() {
    let mut rows = Vec::new();
    for (head, tail) in [
        ("if c:", ""),
        ("for i in c:", ""),
        ("while c:", ""),
        ("try:", "    finally:\n        pass\n"),
    ] {
        for alias in [
            "type A = x",
            "type A = list[x]",
            "type A[T] = dict[T, x]",
            "type A[T: x] = list[T]",
        ] {
            let src = format!(
                "def f(c):\n    x = 1\n    {head}\n        {alias}\n{tail}    x = 2\n    return A.__value__\n"
            );
            let got = both(&src, "x", 2, 4);
            rows.push((src, got));
        }
    }
    expect("incomplete", rows);
    let one_line =
        "def f(c):\n    x = 1\n    if c: type A = x\n    x = 2\n    return A.__value__\n";
    assert_eq!(both(one_line, "x", 2, 3), "incomplete");
    // The belt's order proof needs a read that runs where it stands.
    let belt = "def f(c, q):\n    x = 1\n    if c:\n        type A = x\n    with q() as (x, y):\n        pass\n    return A.__value__\n";
    assert_eq!(both(belt, "x", 2, 4), "incomplete");
}

/// An old-style alias and a store through `type(x)` read `x` on the spot.
#[test]
fn control_g07_eager_aliases_and_stores_through_type() {
    for statement in [
        "A: TypeAlias = x",
        "A = list[x]",
        "type(x).a = c",
        "type(x)[0] = c",
        "type(c).a = x",
        "type[c] = x",
    ] {
        let src = format!(
            "def f(c):\n    x = 1\n    if c:\n        {statement}\n    x = 2\n    return c\n"
        );
        assert_eq!(both(&src, "x", 2, 4), "exact", "{src}");
    }
}

/// Reads that stand in the receiver of an attribute: the collector stops at an attribute and keeps its
/// path and its leftmost name only.
const RECEIVERS: [&str; 10] = [
    "Box(X).value",
    "boxes[X].v",
    "(X).v",
    "(X).v.w",
    "Box(X).v.w",
    "Box(boxes[X].v).w",
    "Box(k=X).v()",
    "boxes[0 + X].v",
    "[X].v",
    "(X or c).v",
];

#[test]
fn g19_a_receiver_in_a_lazy_alias() {
    let rows = RECEIVERS.map(|read| {
        let read = read.replace('X', "x");
        let src = format!(
            "def f(c):\n    x = 1\n    if c:\n        type A = {read}\n    x = 2\n    return A.__value__\n"
        );
        (src.clone(), both(&src, "x", 2, 4))
    });
    expect("incomplete", rows);
}

/// Guard 2 and guard 3 refuse the decorator and the default whose receiver holds the read; so does a
/// deferred form in the same decorator, and the body of the definition stays as it was.
#[test]
fn g20_a_receiver_in_a_refused_header() {
    let (mut rows, mut certified) = (Vec::new(), Vec::new());
    for read in RECEIVERS {
        let at = |name: &str| read.replace('X', name);
        rows.push((
            read.to_owned(),
            spelled("", "x", "for \u{ff58} in z:", &at("x")),
        ));
        let private = spelled("class C:\n", "__x", "for _C__x in z:", &at("__x"));
        rows.push((read.to_owned(), private));
        certified.push((read.to_owned(), spelled("", "x", "for x in z:", &at("x"))));
        rows.push((
            read.to_owned(),
            spelled("", "x", "if c:", &format!("lambda: {}", at("x"))),
        ));
        for class in ["class K:\n    {}\n", "@app\nclass K:\n    {}\n"] {
            let row = format!("{class}{read}");
            rows.push((row, below_reading(class, "if b:", &at("v"))));
        }
    }
    expect(["incomplete"; 2], rows);
    // One spelling and a certified graph: the target stores on every route (#1085 S4.3).
    expect(["killed"; 2], certified);
}

/// A receiver in a header that is read as code of the owner keeps its label.
#[test]
fn control_g21_a_receiver_in_an_admitted_header() {
    for read in RECEIVERS {
        let got = spelled("", "x", "if c:", &read.replace('X', "x"));
        assert_eq!(got, ["exact"; 2], "{read}");
    }
}

// --- guard 2: two spellings of one name ---

/// `def f(c, z)` with `old = 1`, `header` and a nested decorated definition that reads `read` in a
/// decorator and in a default. `head` opens an enclosing scope (a class), or nothing.
fn spelled(head: &str, old: &str, header: &str, read: &str) -> [&'static str; 2] {
    let by = if head.is_empty() { 0 } else { 4 };
    let function = format!(
        "async def f(c, z):\n    {old} = 1\n    {header}\n        @register({read})\n        def inner(v={read}):\n            return v\n    return c\n"
    );
    let src = format!("{head}{}", indent(&function, by));
    let k = head.lines().count();
    let d = k + 2;
    let got = [label(&src, old, d, d + 2), label(&src, old, d, d + 3)];
    let decorated = format!("{head}{}{}", indent("@app", by), indent(&function, by));
    let twin = [
        label(&decorated, old, d + 1, d + 3),
        label(&decorated, old, d + 1, d + 4),
    ];
    assert_eq!(got, twin, "{src}");
    got
}

/// The headers that write `{}` before the block they open.
const HEADERS: [&str; 10] = [
    "for {} in z:",
    "async for {} in z:",
    "for k, {} in z:",
    "for (k, *{}) in z:",
    "for [k, ({}, j)] in z:",
    "for k in ({} := z):",
    "if ({} := c):",
    "if c and q({} := z):",
    "while ({} := c):",
    "while any(({} := n) for n in z):",
];

#[test]
fn g08_a_header_that_writes_another_spelling_of_the_name() {
    let mut rows = Vec::new();
    for header in HEADERS {
        for (head, old, written) in [
            // U+FF58 normalizes to `x`, U+017F to `s`.
            ("", "x", "\u{ff58}"),
            ("", "\u{ff58}", "x"),
            ("", "s", "\u{17f}"),
            // Inside class `C`, `__x` is `_C__x`.
            ("class C:\n", "__x", "_C__x"),
            ("class C:\n", "_C__x", "__x"),
        ] {
            let header = header.replace("{}", written);
            rows.push((format!("{old}: {header}"), spelled(head, old, &header, old)));
        }
    }
    expect(["incomplete"; 2], rows);
}

/// The class can stand anywhere around the function: a method's nested function mangles too.
#[test]
fn g09_mangling_reaches_nested_functions() {
    for (head, by, owners) in [
        ("class C:\n    def m(self):\n", 8, 2),
        ("class B:\n    class C:\n", 8, 1),
        ("def o():\n    class C:\n        def m(self):\n", 12, 3),
    ] {
        let body = "def f(c, z):\n    __x = 1\n    for _C__x in z:\n        @register(__x)\n        def inner():\n            pass\n    return c\n";
        let src = format!("{head}{}", indent(body, by));
        let d = head.lines().count() + 2;
        let got = labels(&src, "__x", d, d + 2);
        assert_eq!(got, vec!["incomplete"; owners], "{src}");
    }
}

/// Accepted cost: the check does not normalize, and does not ask what the header writes.
#[test]
fn g10_a_read_that_needs_a_second_spelling_is_refused_alone() {
    let mut rows = Vec::new();
    for (head, name) in [("", "\u{ff58}"), ("", "caf\u{e9}"), ("class C:\n", "__x")] {
        rows.push((name.to_owned(), spelled(head, name, "for i in z:", name)));
    }
    expect(["incomplete"; 2], rows);
}

#[test]
fn control_g11_names_with_one_spelling() {
    for (head, old, header) in [
        // No class, no mangling: two names.
        ("", "__x", "for _C__x in z:"),
        ("", "_C__x", "for __x in z:"),
        ("", "__x", "for i in z:"),
        // Not private: one underscore, or two at the end.
        ("class C:\n", "_x", "for i in z:"),
        ("class C:\n", "__x__", "for i in z:"),
        ("class C:\n", "_C__x", "for i in z:"),
        ("class C:\n", "x", "for i in z:"),
    ] {
        assert_eq!(
            spelled(head, old, header, old),
            ["exact"; 2],
            "{old} {header}"
        );
    }
    // The member of an attribute and the name of a keyword argument are no names of the scope.
    for read in ["x.__p", "q(x, __k=1)", "x.\u{ff58}"] {
        assert_eq!(
            spelled("class C:\n", "x", "for i in z:", read)[1],
            "exact",
            "{read}"
        );
    }
}

// --- guard 3: below a class body ---

/// `v = 11`, then `if a: v = 13` with `container` (a `{}` for the block of the header) after it:
/// the label of `v = 11` into the decorator and the default. Python only ever sees 13 there.
fn below(container: &str, header: &str) -> [&'static str; 2] {
    below_reading(container, header, "v")
}

fn below_reading(container: &str, header: &str, read: &str) -> [&'static str; 2] {
    let line = container.lines().find(|l| l.contains("{}")).unwrap();
    let by = line.len() - line.trim_start().len();
    let tail = if header == "try:" {
        "finally:\n    pass\n"
    } else {
        ""
    };
    let block = indent(
        &format!("{header}\n    @r({read})\n    def m(self, w={read}):\n        pass\n{tail}"),
        by,
    );
    let inner = container.replace(&format!("{line}\n"), &block);
    let src = format!(
        "async def f(a, b, q):\n    v = 11\n    if a:\n        v = 13\n{}    return v\n",
        indent(&inner, 8)
    );
    let u = src.lines().position(|l| l.contains("@r(")).unwrap() + 1;
    [both(&src, "v", 2, u), both(&src, "v", 2, u + 1)]
}

#[test]
fn g12_a_header_below_a_class_body() {
    let mut rows = Vec::new();
    for header in ["if b:", "for i in b:", "while b:", "try:"] {
        for container in [
            "class K:\n    {}\n",
            "class K:\n    z = 1\n    {}\n",
            "class J:\n    class K:\n        {}\n",
            "with q():\n    class K:\n        {}\n",
            "class K:\n    with q():\n        {}\n",
            "class K:\n    if b:\n        {}\n",
            "class K:\n    for i in b:\n        pass\n    else:\n        {}\n",
        ] {
            rows.push((format!("{container}{header}"), below(container, header)));
        }
    }
    expect(["incomplete"; 2], rows);
}

/// The nested definition can be a class, and the outer header can write the name.
#[test]
fn g13_a_decorated_class_below_a_class_body_and_an_outer_target() {
    let class = "def f(a, b):\n    v = 11\n    if a:\n        v = 13\n        class K:\n            if b:\n                @r(v)\n                class M:\n                    pass\n    return v\n";
    assert_eq!(both(class, "v", 2, 7), "incomplete");
    let target = "def f(a, b):\n    v = 11\n    for v in a:\n        class K:\n            if b:\n                @r(v)\n                def m(self):\n                    pass\n    return v\n";
    assert_ne!(both(target, "v", 2, 6), "exact");
}

/// Other containers are statements of the CFG, and a class around the function does not matter.
#[test]
fn control_g14_other_containers_and_a_class_outside() {
    for container in [
        "{}\n",
        "with q():\n    {}\n",
        "async with q():\n    {}\n",
        "while b:\n    {}\n",
        "match b:\n    case 1:\n        {}\n",
    ] {
        for header in ["if b:", "async for i in b:"] {
            assert_eq!(
                below(container, header),
                ["killed"; 2],
                "{container}{header}"
            );
        }
    }
    // A decorated class is a capture as a whole.
    let decorated = "@app\nclass K(q):\n    {}\n";
    assert_eq!(below(decorated, "if b:"), ["incomplete"; 2]);
    let method = "class K:\n    def m(self, b):\n        v = 11\n        if b:\n            @r(v)\n            def h(w=v):\n                return w\n        return v\n";
    assert_eq!(label(method, "v", 3, 5), "exact");
    assert_eq!(label(method, "v", 3, 6), "exact");
    let local = "def f(b):\n    class K:\n        def m(self):\n            v = 11\n            if b:\n                @r(v)\n                def h():\n                    pass\n            return v\n    return K\n";
    assert_eq!(labels(local, "v", 4, 6), ["exact", "incomplete"]);
}
