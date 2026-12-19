//! K0 (design KEYED-REACH 2b): field rows in Go, Python attributes and JS members. The caller
//! stores `o.x = s` and passes `o`; the callee also reads `p` bare (so it has a Def) unless the
//! row says member-only. Seed `@S`, sink `@K`.
//!
//! Go has all four legs on main (a field store reaches the whole object, the binding is
//! whole-object, a field read reaches through the base use), so its sibling rows are wrong
//! today. Python attributes and JS members lack the member-to-whole edge: every cross-call row
//! is "not reached", so their true rows are recall gaps and their false rows are right by
//! accident. Those false rows are ordinary assertions that must keep holding when an attribute
//! recall edge is added (py-dfg D6) and the member path is tracked (K3).

use super::keyed_common::{row, Verdict::*};

/// Go: the caller stores through `store`, calls through `call`, and `rest` follows `caller`.
fn go(store: &str, call: &str, rest: &str) -> String {
    format!(
        "package main\n\ntype T struct{{ x, y string }}\n\nfunc caller() {{\n\to := T{{}}\n\t{store} // @S\n\t{call}\n}}\n\n{rest}\n"
    )
}

/// Go with declared nested members: `T.a` is an `A`, `A.b` a `B`, so `o.a.b`, `p.a.c` and
/// `p.a.b.c` are all valid selectors.
fn go_n(store: &str, call: &str, rest: &str) -> String {
    format!(
        "package main\n\ntype B struct{{ c string }}\n\ntype A struct{{ b B; c string }}\n\ntype T struct{{ x, y string; a A }}\n\nfunc caller() {{\n\to := T{{}}\n\t{store} // @S\n\t{call}\n}}\n\n{rest}\n"
    )
}

/// Python: same shape.
fn py(store: &str, call: &str, rest: &str) -> String {
    format!("def t():\n    o = Obj(y=\"clean\")\n    {store}  # @S\n    {call}\n\n{rest}\n")
}

/// Python with the nested member `o.a` initialised, so `o.a.b = s` does not raise.
fn py_n(store: &str, call: &str, rest: &str) -> String {
    format!("def t():\n    o = Obj(y=\"clean\")\n    o.a = Obj(c=\"clean\")\n    {store}  # @S\n    {call}\n\n{rest}\n")
}

/// JavaScript: same shape.
fn js(store: &str, call: &str, rest: &str) -> String {
    format!("function t() {{\n  const o = {{}};\n  {store}; // @S\n  {call};\n}}\n\n{rest}\n")
}

/// JavaScript with the nested member `o.a` initialised, so `o.a.b = s` does not throw.
fn js_n(store: &str, call: &str, rest: &str) -> String {
    format!(
        "function t() {{\n  const o = {{ a: {{ c: \"clean\" }} }};\n  {store}; // @S\n  {call};\n}}\n\n{rest}\n"
    )
}

// Callee bodies. `x`/`y` are the stored and the sibling field.
const GO_SAME: &str = "func f(p T) {\n\tlog(p)\n\tv := p.x\n\tsink(v) // @K\n}";
const GO_SIB: &str = "func f(p T) {\n\tlog(p)\n\tv := p.y\n\tsink(v) // @K\n}";
const PY_SAME: &str = "def f(p):\n    log(p)\n    v = p.x\n    sink(v)  # @K";
const PY_SIB: &str = "def f(p):\n    log(p)\n    v = p.y\n    sink(v)  # @K";
const JS_SAME: &str = "function f(p) {\n  log(p);\n  const v = p.x;\n  sink(v); // @K\n}";
const JS_SIB: &str = "function f(p) {\n  log(p);\n  const v = p.y;\n  sink(v); // @K\n}";

// ---- F01: the same field ---------------------------------------------------------------------

row!(
    /// F01 Go: same field `p.x`. Truth: reaches.
    f01_go_same_field_reached,
    "m.go",
    &go("o.x = src()", "f(o)", GO_SAME),
    Reached
);
row!(
    /// F01 Python: same attribute. Truth: reaches. Main misses it (no attribute-to-whole edge).
    known_limit_keyed_f01_py_same_field,
    "m.py",
    &py("o.x = src()", "f(o)", PY_SAME),
    NotReached
);
row!(
    /// F01 JS: same member. Truth: reaches. Main misses it (no member-to-whole edge).
    known_limit_keyed_f01_js_same_field,
    "m.js",
    &js("o.x = src()", "f(o)", JS_SAME),
    NotReached
);

// ---- F02: a sibling field --------------------------------------------------------------------

row!(
    /// F02 Go: sibling `p.y`. Truth: NOT reached. Main reaches it (whole-object binding).
    known_limit_keyed_f02_go_sibling_field,
    "m.go",
    &go("o.x = src()", "f(o)", GO_SIB),
    Reached
);
row!(
    /// F02 Python: sibling attribute. Truth: NOT reached. Right by accident (no recall edge).
    f02_py_sibling_field_not_reached,
    "m.py",
    &py("o.x = src()", "f(o)", PY_SIB),
    NotReached
);
row!(
    /// F02 JS: sibling member. Truth: NOT reached. Right by accident (no recall edge).
    f02_js_sibling_field_not_reached,
    "m.js",
    &js("o.x = src()", "f(o)", JS_SIB),
    NotReached
);

// ---- F03: store o.a.b, read the prefix p.a ---------------------------------------------------

row!(
    /// F03 Go: store `o.a.b`, read the prefix `p.a`. Truth: reaches.
    f03_go_store_nested_read_prefix_reached,
    "m.go",
    &go_n(
        "o.a.b = src()",
        "f(o)",
        "func f(p T) {\n\tlog(p)\n\tv := p.a\n\tsink(v) // @K\n}"
    ),
    Reached
);
row!(
    /// F03 Python: store `o.a.b`, read `p.a`. Truth: reaches. Main misses it.
    known_limit_keyed_f03_py_store_nested_read_prefix,
    "m.py",
    &py_n(
        "o.a.b = src()",
        "f(o)",
        "def f(p):\n    log(p)\n    v = p.a\n    sink(v)  # @K"
    ),
    NotReached
);
row!(
    /// F03 JS: store `o.a.b`, read `p.a`. Truth: reaches. Main misses it.
    known_limit_keyed_f03_js_store_nested_read_prefix,
    "m.js",
    &js_n(
        "o.a.b = src()",
        "f(o)",
        "function f(p) {\n  log(p);\n  const v = p.a;\n  sink(v); // @K\n}"
    ),
    NotReached
);

// ---- F04: store o.a.b, read the longer p.a.b.c -----------------------------------------------

row!(
    /// F04 Go: store `o.a.b`, read the longer `p.a.b.c`. Truth: reaches (design: not run).
    f04_go_store_nested_read_longer_reached,
    "m.go",
    &go_n(
        "o.a.b = src()",
        "f(o)",
        "func f(p T) {\n\tlog(p)\n\tv := p.a.b.c\n\tsink(v) // @K\n}"
    ),
    Reached
);
row!(
    /// F04 Python: store `o.a.b`, read `p.a.b.c`. Truth: reaches. Main misses it.
    known_limit_keyed_f04_py_store_nested_read_longer,
    "m.py",
    &py_n(
        "o.a.b = src()",
        "f(o)",
        "def f(p):\n    log(p)\n    v = p.a.b.c\n    sink(v)  # @K"
    ),
    NotReached
);
row!(
    /// F04 JS: store `o.a.b`, read `p.a.b.c`. Truth: reaches. Main misses it.
    known_limit_keyed_f04_js_store_nested_read_longer,
    "m.js",
    &js_n(
        "o.a.b = src()",
        "f(o)",
        "function f(p) {\n  log(p);\n  const v = p.a.b.c;\n  sink(v); // @K\n}"
    ),
    NotReached
);

// ---- F05: store o.a.b, read the sibling path p.a.c -------------------------------------------

row!(
    /// F05 Go: store `o.a.b`, read `p.a.c`. Truth: NOT reached. Main reaches it.
    known_limit_keyed_f05_go_nested_sibling,
    "m.go",
    &go_n(
        "o.a.b = src()",
        "f(o)",
        "func f(p T) {\n\tlog(p)\n\tv := p.a.c\n\tsink(v) // @K\n}"
    ),
    Reached
);
row!(
    /// F05 Python: store `o.a.b`, read `p.a.c`. Truth: NOT reached. Right by accident.
    f05_py_nested_sibling_not_reached,
    "m.py",
    &py_n(
        "o.a.b = src()",
        "f(o)",
        "def f(p):\n    log(p)\n    v = p.a.c\n    sink(v)  # @K"
    ),
    NotReached
);
row!(
    /// F05 JS: store `o.a.b`, read `p.a.c`. Truth: NOT reached. Right by accident.
    f05_js_nested_sibling_not_reached,
    "m.js",
    &js_n(
        "o.a.b = src()",
        "f(o)",
        "function f(p) {\n  log(p);\n  const v = p.a.c;\n  sink(v); // @K\n}"
    ),
    NotReached
);

// ---- F06: the whole object is read -----------------------------------------------------------

row!(
    /// F06 Go: the whole object is passed on. Truth: reaches.
    f06_go_whole_read_reached,
    "m.go",
    &go("o.x = src()", "f(o)", "func f(p T) {\n\tsink(p) // @K\n}"),
    Reached
);
row!(
    /// F06 Python: the whole object is passed on. Truth: reaches. Main misses it.
    known_limit_keyed_f06_py_whole_read,
    "m.py",
    &py("o.x = src()", "f(o)", "def f(p):\n    sink(p)  # @K"),
    NotReached
);
row!(
    /// F06 JS: the whole object is passed on. Truth: reaches. Main misses it.
    known_limit_keyed_f06_js_whole_read,
    "m.js",
    &js(
        "o.x = src()",
        "f(o)",
        "function f(p) {\n  sink(p); // @K\n}"
    ),
    NotReached
);

// ---- F07: member-only formal (no bare read, so no Def) ---------------------------------------

row!(
    /// F07 Go: member-only formal, `p.x`. Truth: reaches. Main misses it.
    known_limit_keyed_f07_go_member_only_same,
    "m.go",
    &go(
        "o.x = src()",
        "f(o)",
        "func f(p T) {\n\tv := p.x\n\tsink(v) // @K\n}"
    ),
    NotReached
);
row!(
    /// F07 Go: member-only formal, sibling `p.y`. Truth: NOT reached.
    f07_go_member_only_sibling_not_reached,
    "m.go",
    &go(
        "o.x = src()",
        "f(o)",
        "func f(p T) {\n\tv := p.y\n\tsink(v) // @K\n}"
    ),
    NotReached
);
row!(
    /// F07 Python: member-only formal, `p.x`. Truth: reaches. Main misses it.
    known_limit_keyed_f07_py_member_only_same,
    "m.py",
    &py(
        "o.x = src()",
        "f(o)",
        "def f(p):\n    v = p.x\n    sink(v)  # @K"
    ),
    NotReached
);
row!(
    /// F07 Python: member-only formal, sibling `p.y`. Truth: NOT reached.
    f07_py_member_only_sibling_not_reached,
    "m.py",
    &py(
        "o.x = src()",
        "f(o)",
        "def f(p):\n    v = p.y\n    sink(v)  # @K"
    ),
    NotReached
);
row!(
    /// F07 JS: member-only formal, `p.x`. Truth: reaches. Main misses it.
    known_limit_keyed_f07_js_member_only_same,
    "m.js",
    &js(
        "o.x = src()",
        "f(o)",
        "function f(p) {\n  const v = p.x;\n  sink(v); // @K\n}"
    ),
    NotReached
);
row!(
    /// F07 JS: member-only formal, sibling `p.y`. Truth: NOT reached.
    f07_js_member_only_sibling_not_reached,
    "m.js",
    &js(
        "o.x = src()",
        "f(o)",
        "function f(p) {\n  const v = p.y;\n  sink(v); // @K\n}"
    ),
    NotReached
);

// ---- F08: two calls, sibling field -----------------------------------------------------------

row!(
    /// F08 Go: `f(o)` hands its formal to `g`, which reads the sibling. Truth: NOT reached.
    /// Main reaches it.
    known_limit_keyed_f08_go_two_calls_sibling,
    "m.go",
    &go(
        "o.x = src()",
        "f(o)",
        "func f(p T) {\n\tg(p)\n}\n\nfunc g(q T) {\n\tlog(q)\n\tv := q.y\n\tsink(v) // @K\n}"
    ),
    Reached
);
row!(
    /// F08 Python: two calls, sibling attribute. Truth: NOT reached. Right by accident.
    f08_py_two_calls_sibling_not_reached,
    "m.py",
    &py(
        "o.x = src()",
        "f(o)",
        "def f(p):\n    g(p)\n\ndef g(q):\n    log(q)\n    v = q.y\n    sink(v)  # @K"
    ),
    NotReached
);
row!(
    /// F08 JS: two calls, sibling member. Truth: NOT reached. Right by accident.
    f08_js_two_calls_sibling_not_reached,
    "m.js",
    &js(
        "o.x = src()",
        "f(o)",
        "function f(p) {\n  g(p);\n}\n\nfunction g(q) {\n  log(q);\n  const v = q.y;\n  sink(v); // @K\n}"
    ),
    NotReached
);

// ---- F09: the callee writes the sibling field, the caller reads it ---------------------------

row!(
    /// F09 Go: the callee writes `p.y = p.x` through a pointer, the caller reads `o.y`. Truth:
    /// reaches. Main misses it (no mutation-return hop; K5).
    known_limit_keyed_f09_go_callee_copies_field,
    "m.go",
    "package main\n\ntype T struct{ x, y string }\n\nfunc caller() {\n\to := &T{}\n\to.x = src() // @S\n\tf(o)\n\tsink(o.y) // @K\n}\n\nfunc f(p *T) {\n\tp.y = p.x\n}\n",
    NotReached
);
row!(
    /// F09 Python: the callee writes `p.y = p.x`, the caller reads `o.y`. Truth: reaches. Main
    /// misses it.
    known_limit_keyed_f09_py_callee_copies_field,
    "m.py",
    "def t():\n    o = Obj()\n    o.x = src()  # @S\n    f(o)\n    sink(o.y)  # @K\n\ndef f(p):\n    p.y = p.x\n",
    NotReached
);
row!(
    /// F09 JS: the callee writes `p.y = p.x`, the caller reads `o.y`. Truth: reaches. Main
    /// misses it.
    known_limit_keyed_f09_js_callee_copies_field,
    "m.js",
    "function t() {\n  const o = {};\n  o.x = src(); // @S\n  f(o);\n  sink(o.y); // @K\n}\n\nfunction f(p) {\n  p.y = p.x;\n}\n",
    NotReached
);

// ---- F10: identity return, then a sibling read -----------------------------------------------

row!(
    /// F10 Go: `q := ident(o); q.y`. Truth: NOT reached. Main reaches it.
    known_limit_keyed_f10_go_identity_return_sibling,
    "m.go",
    "package main\n\ntype T struct{ x, y string }\n\nfunc caller() {\n\to := T{}\n\to.x = src() // @S\n\tq := ident(o)\n\tv := q.y\n\tsink(v) // @K\n}\n\nfunc ident(p T) T {\n\treturn p\n}\n",
    Reached
);
row!(
    /// F10 Python: `q = ident(o); q.y`. Truth: NOT reached. Right by accident.
    f10_py_identity_return_sibling_not_reached,
    "m.py",
    "def t():\n    o = Obj(y=\"clean\")\n    o.x = src()  # @S\n    q = ident(o)\n    v = q.y\n    sink(v)  # @K\n\ndef ident(p):\n    return p\n",
    NotReached
);
row!(
    /// F10 JS: `q = ident(o); q.y`. Truth: NOT reached. Right by accident.
    f10_js_identity_return_sibling_not_reached,
    "m.js",
    "function t() {\n  const o = {};\n  o.x = src(); // @S\n  const q = ident(o);\n  const v = q.y;\n  sink(v); // @K\n}\n\nfunction ident(p) {\n  return p;\n}\n",
    NotReached
);

// ---- F11: mixed key and field paths ----------------------------------------------------------

row!(
    /// F11 Python: `cfg["db"].host = s`, read `p["db"].host`. Truth: reaches. Main misses it.
    known_limit_keyed_f11_py_mixed_same,
    "m.py",
    "def t():\n    cfg = {\"db\": Obj(port=\"clean\"), \"cache\": Obj(host=\"clean\")}\n    cfg[\"db\"].host = src()  # @S\n    f(cfg)\n\ndef f(p):\n    log(p)\n    v = p[\"db\"].host\n    sink(v)  # @K\n",
    NotReached
);
row!(
    /// F11 Python: read the sibling field `p["db"].port`. Truth: NOT reached. Right by accident.
    f11_py_mixed_sibling_field_not_reached,
    "m.py",
    "def t():\n    cfg = {\"db\": Obj(port=\"clean\"), \"cache\": Obj(host=\"clean\")}\n    cfg[\"db\"].host = src()  # @S\n    f(cfg)\n\ndef f(p):\n    log(p)\n    v = p[\"db\"].port\n    sink(v)  # @K\n",
    NotReached
);
row!(
    /// F11 Python: read the sibling key `p["cache"].host`. Truth: NOT reached. Right by accident.
    f11_py_mixed_sibling_key_not_reached,
    "m.py",
    "def t():\n    cfg = {\"db\": Obj(port=\"clean\"), \"cache\": Obj(host=\"clean\")}\n    cfg[\"db\"].host = src()  # @S\n    f(cfg)\n\ndef f(p):\n    log(p)\n    v = p[\"cache\"].host\n    sink(v)  # @K\n",
    NotReached
);
row!(
    /// F11 Go: `o.A.B = s`, read `p.M["db"].C` (another field at the first step). Truth: NOT
    /// reached. Main reaches it.
    known_limit_keyed_f11_go_mixed_other_field,
    "m.go",
    "package main\n\ntype Inner struct{ B, C string }\n\ntype T struct{ A Inner; M map[string]Inner }\n\nfunc caller() {\n\to := T{}\n\to.A.B = src() // @S\n\tf(o)\n}\n\nfunc f(p T) {\n\tlog(p)\n\tv := p.M[\"db\"].C\n\tsink(v) // @K\n}\n",
    Reached
);
row!(
    /// F11 JS: `cfg["db"].host = s`, read `p["db"].host`. Truth: reaches. Main misses it.
    known_limit_keyed_f11_js_mixed_same,
    "m.js",
    "function t() {\n  const cfg = { db: { port: \"clean\" }, cache: { host: \"clean\" } };\n  cfg[\"db\"].host = src(); // @S\n  f(cfg);\n}\n\nfunction f(p) {\n  log(p);\n  const v = p[\"db\"].host;\n  sink(v); // @K\n}\n",
    NotReached
);
row!(
    /// F11 JS: read the sibling field `p["db"].port`. Truth: NOT reached. Right by accident.
    f11_js_mixed_sibling_field_not_reached,
    "m.js",
    "function t() {\n  const cfg = { db: { port: \"clean\" }, cache: { host: \"clean\" } };\n  cfg[\"db\"].host = src(); // @S\n  f(cfg);\n}\n\nfunction f(p) {\n  log(p);\n  const v = p[\"db\"].port;\n  sink(v); // @K\n}\n",
    NotReached
);
row!(
    /// F11 JS: read the sibling key `p["cache"].host`. Truth: NOT reached. Right by accident.
    f11_js_mixed_sibling_key_not_reached,
    "m.js",
    "function t() {\n  const cfg = { db: { port: \"clean\" }, cache: { host: \"clean\" } };\n  cfg[\"db\"].host = src(); // @S\n  f(cfg);\n}\n\nfunction f(p) {\n  log(p);\n  const v = p[\"cache\"].host;\n  sink(v); // @K\n}\n",
    NotReached
);

// ---- F12: no call ----------------------------------------------------------------------------

row!(
    /// F12 Go: no call, same field. Truth: reaches.
    f12_go_no_call_same_field_reached,
    "m.go",
    "package main\n\ntype T struct{ x, y string }\n\nfunc caller() {\n\to := T{}\n\to.x = src() // @S\n\tv := o.x\n\tsink(v) // @K\n}\n",
    Reached
);
row!(
    /// F12 Go: no call, sibling field. Truth: NOT reached.
    f12_go_no_call_sibling_field_not_reached,
    "m.go",
    "package main\n\ntype T struct{ x, y string }\n\nfunc caller() {\n\to := T{}\n\to.x = src() // @S\n\tv := o.y\n\tsink(v) // @K\n}\n",
    NotReached
);
row!(
    /// F12 Python: no call, same attribute. Truth: reaches.
    f12_py_no_call_same_field_reached,
    "m.py",
    "def t():\n    o = Obj(y=\"clean\")\n    o.x = src()  # @S\n    v = o.x\n    sink(v)  # @K\n",
    Reached
);
row!(
    /// F12 Python: no call, sibling attribute. Truth: NOT reached.
    f12_py_no_call_sibling_field_not_reached,
    "m.py",
    "def t():\n    o = Obj(y=\"clean\")\n    o.x = src()  # @S\n    v = o.y\n    sink(v)  # @K\n",
    NotReached
);
row!(
    /// F12 JS: no call, same member. Truth: reaches.
    f12_js_no_call_same_field_reached,
    "m.js",
    "function t() {\n  const o = {};\n  o.x = src(); // @S\n  const v = o.x;\n  sink(v); // @K\n}\n",
    Reached
);
row!(
    /// F12 JS: no call, sibling member. Truth: NOT reached.
    f12_js_no_call_sibling_field_not_reached,
    "m.js",
    "function t() {\n  const o = {};\n  o.x = src(); // @S\n  const v = o.y;\n  sink(v); // @K\n}\n",
    NotReached
);

// ---- F13: JS literal argument (#594), the binding itself is member-selective -----------------

row!(
    /// F13 JS: `const s = src(); f({x: s})`, callee reads `p.x` on a member-only formal. Truth: reaches. Main
    /// stops at a boundary (`BoundaryExited`), a recall gap.
    known_limit_keyed_f13_js_literal_argument_same_member_only,
    "m.js",
    "function t() {\n  const s = src(); // @S\n  f({ x: s });\n}\n\nfunction f(p) {\n  const v = p.x;\n  sink(v); // @K\n}\n",
    Boundary
);
row!(
    /// F13 JS: `const s = src(); f({x: s})`, callee reads `p.y` on a member-only formal. Truth: NOT reached.
    f13_js_literal_argument_sibling_member_only_not_reached,
    "m.js",
    "function t() {\n  const s = src(); // @S\n  f({ x: s });\n}\n\nfunction f(p) {\n  const v = p.y;\n  sink(v); // @K\n}\n",
    NotReached
);
row!(
    /// F13 JS: `const s = src(); f({x: s})`, callee reads `p.x` on a formal that is also read bare. Truth:
    /// reaches. Main misses it without a boundary verdict.
    known_limit_keyed_f13_js_literal_argument_same_formal_with_def,
    "m.js",
    "function t() {\n  const s = src(); // @S\n  f({ x: s });\n}\n\nfunction f(p) {\n  log(p);\n  const v = p.x;\n  sink(v); // @K\n}\n",
    NotReached
);
row!(
    /// F13 JS: `const s = src(); f({x: s})`, callee reads `p.y` on a formal that is also read bare. Truth: NOT
    /// reached.
    f13_js_literal_argument_sibling_formal_with_def_not_reached,
    "m.js",
    "function t() {\n  const s = src(); // @S\n  f({ x: s });\n}\n\nfunction f(p) {\n  log(p);\n  const v = p.y;\n  sink(v); // @K\n}\n",
    NotReached
);
