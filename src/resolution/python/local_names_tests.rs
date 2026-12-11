use super::local_names::{extract, PyLocalNames};
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeMap;

fn facts(source: &str) -> BTreeMap<String, PyLocalNames> {
    let path = "m.py".to_string();
    let parsed = ParsedFile::parse(&path, source, Language::Python).unwrap();
    extract([(&path, &parsed)])
        .into_iter()
        .map(|(id, names)| (id.name, names))
        .collect()
}

fn sorted(words: &str) -> Vec<String> {
    let mut v: Vec<String> = words.split(' ').map(String::from).collect();
    v.sort();
    v
}

fn names(source: &str, function: &str) -> Vec<String> {
    facts(source)
        .get(function)
        .map(|l| l.names.iter().cloned().collect())
        .unwrap_or_default()
}

#[test]
fn every_binding_form_of_the_function_scope_counts() {
    let src = "\
def f(a, b=1, *c, d, e: int = 2, f2: str = 'x', **g):
    h = 1
    i: int = 2
    j: int
    k += 1
    for l, (m, *n) in z: pass
    with ctx() as o: pass
    try: pass
    except E as p: pass
    if (q := 1): pass
    case_ = 0
";
    assert_eq!(
        names(src, "f"),
        sorted("a b c d e f2 g h i j k l m n o p q case_")
    );
}

#[test]
fn typed_parameter_annotation_is_not_a_binding() {
    assert_eq!(names("def f(a: Callable): pass\n", "f"), ["a"]);
}

#[test]
fn match_captures_are_bound_and_classes_and_values_are_not() {
    let src = "\
def f(v):
    match v:
        case Point(x=a, y=[b, *rest]) as whole: pass
        case {'k': c, **others}: pass
        case Color.RED | other: pass
        case d: pass
";
    assert_eq!(names(src, "f"), sorted("a b c d other others rest v whole"));
}

#[test]
fn imports_defs_and_classes_keep_the_route() {
    let src = "\
def f():
    import a.b
    import c as d
    from m import e, g as h
    from n import *
    def i(): pass
    class J: pass
";
    assert!(names(src, "f").is_empty());
}

#[test]
fn global_keeps_and_nonlocal_defers_outward() {
    let src = "\
def f(x):
    global x2
    x2 = 1
    def g():
        nonlocal x
        x = 2
    def h():
        nonlocal y
        y = 1
    return g
";
    assert_eq!(names(src, "f"), ["x"]);
    assert_eq!(names(src, "g"), ["x"]);
    // `y` is nonlocal and no enclosing function binds it; `x` is the closure's.
    assert_eq!(names(src, "h"), ["x"]);
}

#[test]
fn an_inner_import_hides_an_outer_parameter() {
    let src = "\
def f(x):
    def g():
        from m import x
        x()
";
    assert_eq!(names(src, "f"), ["x"]);
    assert!(names(src, "g").is_empty());
}

#[test]
fn class_scope_is_not_visible_to_a_nested_function() {
    let src = "\
def f():
    class K:
        helper = 1
        def m(self):
            helper()
";
    assert!(names(src, "m").len() == 1 && names(src, "m")[0] == "self");
}

#[test]
fn lambda_and_comprehension_variables_are_scoped_to_their_expression() {
    let src = "def f(fns):\n    g = lambda w: w()\n    return [h() for h in fns]\n";
    let l = &facts(src)["f"];
    assert!(!l.names.contains("w") && !l.names.contains("h"));
    assert_eq!(l.scoped.len(), 3);
    let lambda = &l.scoped[0];
    assert_eq!(&src[lambda.0..lambda.1], "w()");
    assert!(lambda.2.contains("w"));
    // The comprehension is split around its first iterable, which the enclosing scope evaluates.
    let (head, tail) = (&l.scoped[1], &l.scoped[2]);
    assert!(src[head.0..head.1].starts_with("[h() for h in "));
    assert_eq!(&src[tail.0..tail.1], "]");
    assert!(head.2.contains("h") && tail.2.contains("h"));
}

#[test]
fn other_languages_contribute_nothing() {
    let path = "m.js".to_string();
    let parsed = ParsedFile::parse(&path, "function f(a) { a(); }", Language::JavaScript).unwrap();
    assert!(extract([(&path, &parsed)]).is_empty());
}

#[test]
fn a_decorated_function_has_facts() {
    let src = "@deco(1)\ndef f(webhook):\n    webhook()\n";
    let all = facts(src);
    assert_eq!(all["f"].names.iter().collect::<Vec<_>>(), ["webhook"]);
    let nested = "def g():\n    @deco\n    def f(webhook): pass\n";
    assert!(facts(nested).contains_key("f"));
}

#[test]
fn attribute_and_subscript_targets_bind_no_name() {
    let src = "\
def f(obj):
    obj.a = 1
    table[0] = 2
    for self.x in z: pass
    helper = 3
";
    assert_eq!(names(src, "f"), sorted("helper obj"));
}

#[test]
fn parenthesized_and_unpacked_targets_bind_their_names() {
    let src = "\
def f():
    (a) = 1
    for (b) in z: pass
    for c, in z: pass
    [d, e] = z
    for (f2, g), h in z: pass
";
    assert_eq!(names(src, "f"), sorted("a b c d e f2 g h"));
}

#[test]
fn lambda_owners_and_module_level_code_have_no_function_facts() {
    let src = "\
handler = lambda cb: cb(1)
class K:
    method = lambda self, cb: cb(2)
def g(): pass
";
    let all = facts(src);
    assert!(
        all.keys().all(|k| k != "handler" && k != "method"),
        "{all:?}"
    );
    assert!(!all.contains_key("g"));
}

#[test]
fn with_unpacking_targets_bind_their_names() {
    let src = "\
def f():
    with open_pair() as (a, b): pass
    with open_pair() as [c, *d]: pass
";
    assert_eq!(names(src, "f"), sorted("a b c d"));
}

#[test]
fn a_name_that_is_also_a_nested_def_keeps_the_route() {
    let src = "\
def f():
    def inner(): pass
    inner = wrap(inner)
    helper = 1
";
    assert_eq!(names(src, "f"), ["helper"]);
}

fn covered(source: &str, function: &str, needle: &str) -> Vec<bool> {
    let at = source.find(needle).unwrap();
    facts(source)[function]
        .scoped
        .iter()
        .map(|(s, e, _)| *s <= at && at < *e)
        .collect()
}

#[test]
fn the_first_comprehension_iterable_and_lambda_defaults_are_outside_the_local_scope() {
    let comp = "def f():\n    return [x for x in items() if keep(x)]\n";
    assert!(!covered(comp, "f", "items()").iter().any(|b| *b));
    assert!(covered(comp, "f", "keep(x)").iter().any(|b| *b));
    let lam = "def f():\n    return lambda h=helper(): h(1)\n";
    assert!(!covered(lam, "f", "helper()").iter().any(|b| *b));
    assert!(covered(lam, "f", "h(1)").iter().any(|b| *b));
}
