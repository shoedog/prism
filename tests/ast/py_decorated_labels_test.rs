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

/// `with .. as` and `except .. as` targets have no producer def; the binding facts note their lines
/// so that a pair they may cut takes the flat sets. Parity rows: they fail on the base through the
/// formals and do not separate this list from the capture rule.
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
fn control_c02_a_decorator_reading_an_enclosing_name_keeps_its_label() {
    // The line of a nested definition is no statement of the enclosing owner, decorated or not.
    let l = py("def outer(x):\n    k = 1\n    @deco(x)\n    def inner(a=x):\n        z = a\n        return z\n    return inner\n");
    assert_eq!(label(&l, "x", 1, 3), ["incomplete"], "{l:?}");
    assert_eq!(label(&l, "x", 1, 4), ["incomplete"], "{l:?}");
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
