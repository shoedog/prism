//! A frame of a pool ends where the value is stored outside plain local variables (#1382): a later
//! call of the same method can return it.
use super::pool_walks::without_pools;
use super::*;

/// `x.M(s)`, whose result is dropped, then `far := a.M("")`; `(*A).M` has the body `body`.
fn program(body: &str, more: &str) -> String {
    format!(
        "package p
type I interface {{ M(v string, p *string, c bool) (string, error) }}
type A struct{{ buf string; in *A }}
type B struct{{}}
var kept string
func id(q string) string {{ return q }}
func (a *A) M(v string, p *string, c bool) (string, error) {{
    {body}
}}
func (B) M(w string, p *string, c bool) (string, error) {{ return \"\", nil }}
{more}func Call(x I, a *A, s string, p *string) string {{
    x.M(s, p, true)
    far, _ := a.M(\"\", p, false)
    return far
}}
"
    )
}

/// Whether the walk from the argument `s` reaches the later call's result: as it is, and as it was
/// before #1382.
fn later_call(source: &str) -> (bool, bool) {
    let case = go(source);
    let root = case.use_(source, "x.M(s", 4);
    let far = case.def(source, "far, _", 0);
    let walk = || case.walk(true, true, &[root]).in_frontier(far);
    (walk(), without_pools(walk))
}

fn check_reached(body: &str) {
    let source = program(body, "");
    assert_eq!(later_call(&source), (true, true), "{body}");
}

fn check_refused(body: &str) {
    let source = program(body, "");
    assert_eq!(later_call(&source), (false, true), "{body}");
}

#[test]
fn a_value_stored_in_a_field_leaves_at_a_later_call() {
    check_reached("if v != \"\" { a.buf = v }\n    return a.buf, nil");
}

#[test]
fn a_value_stored_in_a_field_and_copied_through_a_local_leaves_at_a_later_call() {
    check_reached("if v != \"\" { a.buf = v }\n    t := a.buf\n    return t, nil");
}

#[test]
fn a_value_stored_in_a_package_variable_leaves_at_a_later_call() {
    check_reached("if v != \"\" { kept = v }\n    return kept, nil");
}

#[test]
fn a_result_stored_in_a_package_variable_leaves_at_a_later_call() {
    let source = program("if f != nil { kept = f(v) }\n    return kept, nil", "")
        .replace("p *string, c bool", "p *string, f func(string) string")
        .replace("p, true", "p, id")
        .replace("p, false", "p, nil");
    assert_eq!(later_call(&source), (true, true));
}

#[test]
fn a_value_stored_through_a_pointer_leaves_at_a_later_call() {
    check_reached("if v != \"\" { *p = v }\n    return *p, nil");
}

#[test]
fn a_value_stored_in_a_field_of_a_local_pointer_leaves_at_a_later_call() {
    check_reached("t := a.in\n    if v != \"\" { t.buf = v }\n    return t.buf, nil");
}

#[test]
fn a_value_stored_by_a_tuple_assignment_leaves_at_a_later_call() {
    check_reached(
        "var n int\n    if v != \"\" { n, a.buf = 1, v }\n    _ = n\n    return a.buf, nil",
    );
}

#[test]
fn a_direct_return_does_not_hide_the_stored_value() {
    check_reached("a.buf = v\n    if c { return v, nil }\n    return a.buf, nil");
}

#[test]
fn a_promoted_method_stores_as_the_method_itself() {
    let source = program(
        "if v != \"\" { a.buf = v }\n    return a.buf, nil",
        "type Wrap struct{ *A }\nfunc Use(a *A) string { return Call(Wrap{a}, a, \"\", nil) }\n",
    );
    assert_eq!(later_call(&source), (true, true));
}

#[test]
fn a_local_name_does_not_cover_the_package_variable_outside_its_block() {
    check_reached(
        "if c {\n        kept := \"\"\n        _ = kept\n    }\n    kept = v\n    return kept, nil",
    );
}

#[test]
fn a_store_changes_nothing_for_a_call_with_one_target() {
    let source =
        program("a.buf = v\n    return a.buf, nil", "").replace("func (B) M(", "func (B) N(");
    assert_eq!(later_call(&source), (false, false));
}

#[test]
fn a_store_inside_a_call_of_the_body_is_not_seen() {
    // Known limit: the value does not pass a write of `M` itself. The later call does return it.
    let set =
        "func (a *A) set(q string) string {\n    if q != \"\" { a.buf = q }\n    return a.buf\n}\n";
    let source = program("return a.set(v), nil", set);
    assert_eq!(later_call(&source), (false, true));
}

#[test]
fn plain_local_writes_keep_the_frame() {
    check_refused("return v, nil");
    for write in [
        "t := v",
        "var t = v",
        "var t string\n    t = v",
        "var t string\n    t, _ = v, 1",
        "var t string\n    if c { t = v }",
        "p, t := new(string), v\n    _ = p",
        "kept := \"\"\n    kept = v\n    t := kept",
        "for _, t := range []string{v} { return t, nil }\n    t := \"\"",
    ] {
        check_refused(&format!("{write}\n    return t, nil"));
    }
    check_refused("v = v + \"x\"\n    return v, nil");
}

#[test]
fn a_named_result_is_a_local() {
    let source = program("t = v\n    return t, nil", "").replacen(
        "c bool) (string, error) {\n",
        "c bool) (t string, err error) {\n",
        1,
    );
    assert_eq!(later_call(&source), (false, true));
}

#[test]
fn reading_a_field_of_the_argument_keeps_the_frame() {
    let source = "package p
type R struct{ Host string }
type I interface { M(r *R) string }
type A struct{}
type B struct{}
func (A) M(r *R) string {
    note(r)
    host := r.Host
    return host
}
func (B) M(w *R) string { return \"\" }
func note(n any) {}
func Call(x I, a A, s *R, t *R) string {
    x.M(s)
    far := a.M(t)
    return far
}
";
    let case = go(source);
    let root = case.use_(source, "x.M(s", 4);
    let far = case.def(source, "far :=", 0);
    let walk = || case.walk(true, true, &[root]).in_frontier(far);
    assert_eq!((walk(), without_pools(walk)), (false, true));
}
