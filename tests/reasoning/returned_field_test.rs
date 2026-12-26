//! Go: a field returned directly (`return p.Name`) keeps the result of the call (#1259).
//!
//! The endpoint of such an operand is the Use of `p.Name`, and a whole definition of `p` reaches
//! only the Use of `p`. A certified call drops the same-line hop from the argument to the result,
//! so the flow was lost. Rows as in `keyed_common.rs`: seed `@S`, sink `@K`, default walk. Each
//! doc comment states the verdict of main before #1259.

use super::keyed_common::{row, verdict_at, Verdict::*};

const DECLS: &str = "type In struct{ Name string }\n\ntype T struct {\n\tName, Other string\n\tAge   int\n\tInner In\n}\n\nfunc use(v ...any) {}";

/// The caller most rows use: `d := src` is the seed, `a` the result of `get(d)`.
const CALLER: &str = "func c(src T) {\n\td := src // @S\n\ta := get(d)\n\tsink(a)  // @K\n}";

fn go(caller: &str, callee: &str) -> String {
    format!("package main\n\n{DECLS}\n\n{caller}\n\n{callee}\n")
}

fn plain(callee: &str) -> String {
    go(CALLER, callee)
}

const BARE_THEN_FIELD: &str = "func get(p T) string {\n\tuse(p)\n\treturn p.Name\n}";

// ---- Lost on main, kept by the returned field -------------------------------------------------

row!(
    /// Main: NotReached.
    formal_read_bare,
    "m.go",
    &plain(BARE_THEN_FIELD),
    Reached
);
row!(
    /// Main: NotReached.
    pointer_formal,
    "m.go",
    &go(
        "func c(src *T) {\n\td := src // @S\n\ta := get(d)\n\tsink(a)  // @K\n}",
        "func get(p *T) string {\n\tuse(p)\n\treturn p.Name\n}"
    ),
    Reached
);
row!(
    /// Main: NotReached.
    nested_path,
    "m.go",
    &plain("func get(p T) string {\n\tuse(p)\n\treturn p.Inner.Name\n}"),
    Reached
);
row!(
    /// A local copy of the formal. Main: NotReached.
    local_copy,
    "m.go",
    &plain("func get(q T) string {\n\tuse(q)\n\td := q\n\treturn d.Name\n}"),
    Reached
);

const TWO_SLOTS_CALLER: &str =
    "func c(src T) {\n\td := src // @S\n\tn, a := get(d)\n\tsink(n)  // @K\n\tsink(a)  // @L\n}";
const TWO_SLOTS: &str = "func get(p T) (string, int) {\n\tuse(p)\n\treturn p.Name, p.Age\n}";

row!(
    /// Main: NotReached.
    two_slots_first,
    "m.go",
    &go(TWO_SLOTS_CALLER, TWO_SLOTS),
    Reached
);
row!(
    /// Main: NotReached.
    two_slots_second,
    "m.go",
    &go(TWO_SLOTS_CALLER, TWO_SLOTS),
    "@L",
    Reached
);

const TWO_FORMALS: &str =
    "func get(p, q T) int {\n\t_ = p\n\t_ = q\n\tprintln(q.Other)\n\treturn p.Age\n}";

row!(
    /// Both formals are read bare, so the call is certified. Main: NotReached.
    two_formals_from_p,
    "m.go",
    &go(
        "func c(src, other T) {\n\te := other\n\td := src // @S\n\ta := get(d, e)\n\tsink(a)  // @K\n}",
        TWO_FORMALS
    ),
    Reached
);

const TWO_CALLERS: &str = "func c(src, other T) {\n\td1 := src // @S\n\td2 := other\n\ta := get(d1)\n\tb := get(d2)\n\tsink(a)  // @K\n\tsink(b)  // @L\n}";

row!(
    /// The seeded caller's result. Main: NotReached.
    two_callers_seeded,
    "m.go",
    &go(TWO_CALLERS, BARE_THEN_FIELD),
    Reached
);
row!(
    /// The other caller's result: the walk returns to the call it entered. Main: NotReached.
    two_callers_other,
    "m.go",
    &go(TWO_CALLERS, BARE_THEN_FIELD),
    "@L",
    NotReached
);

// ---- Same verdict before and after ------------------------------------------------------------

const SEED_E: &str =
    "func c(src, other T) {\n\td := other\n\te := src // @S\n\ta := get(d, e)\n\tsink(a)  // @K\n}";
const SEED_D: &str =
    "func c(src, other T) {\n\te := other\n\td := src // @S\n\ta := get(d, e)\n\tsink(a)  // @K\n}";
/// The same program without `_ = q`: the call is not certified and the same-line hop stays.
const ONE_BARE_FORMAL: &str =
    "func get(p, q T) int {\n\t_ = p\n\tprintln(q.Other)\n\treturn p.Age\n}";

row!(
    /// The other argument of the certified call. Main: NotReached.
    two_formals_from_q,
    "m.go",
    &go(SEED_E, TWO_FORMALS),
    NotReached
);
row!(
    /// Uncertified site, untouched. Main: Reached.
    two_formals_uncertified_from_d,
    "m.go",
    &go(SEED_D, ONE_BARE_FORMAL),
    Reached
);
row!(
    /// Uncertified site, untouched. Main: Reached.
    two_formals_uncertified_from_e,
    "m.go",
    &go(SEED_E, ONE_BARE_FORMAL),
    Reached
);

/// The caller stores `v` into one field of `e` and passes `e`.
fn store_at_the_site(store: &str) -> String {
    go(
        &format!(
            "func c(src string) {{\n\tv := src // @S\n\tvar e T\n\t{store}\n\ta := get(e)\n\tsink(a) // @K\n}}"
        ),
        BARE_THEN_FIELD,
    )
}

row!(
    /// The argument carries only another field. Main: NotReached.
    sibling_store_at_the_site,
    "m.go",
    &store_at_the_site("e.Other = v"),
    NotReached
);
row!(
    /// Truth: a flow. A site that stores into any field of the argument gains nothing.
    /// Main: NotReached.
    known_limit_same_field_store_at_the_site,
    "m.go",
    &store_at_the_site("e.Name = v"),
    NotReached
);

const STRING_CALLER: &str =
    "func c(src string) {\n\td := src // @S\n\ta := get(d)\n\tsink(a)  // @K\n}";

row!(
    /// The returned field is not the one the literal fills. Main: NotReached.
    literal_defined_base,
    "m.go",
    &go(
        STRING_CALLER,
        "func get(s string) string {\n\tuse(s)\n\td := T{Other: s}\n\treturn d.Name\n}"
    ),
    NotReached
);
row!(
    /// A keyed literal behind `&`. Main: NotReached.
    literal_address_defined_base,
    "m.go",
    &go(
        STRING_CALLER,
        "func get(s string) string {\n\tuse(s)\n\tvar d = &T{Other: s}\n\treturn d.Name\n}"
    ),
    NotReached
);
row!(
    /// Truth: no flow. Only the literal's own name is refused; a copy of it is not followed
    /// back, so the whole-container taint travels one step further. Main: NotReached.
    known_limit_literal_copied_further_up,
    "m.go",
    &go(
        STRING_CALLER,
        "func get(s string) string {\n\tuse(s)\n\te := T{Other: s}\n\td := e\n\treturn d.Name\n}"
    ),
    Reached
);
row!(
    /// Truth: no flow. The literal is filled in the caller, and its whole value is passed on.
    /// Main: NotReached.
    known_limit_literal_at_the_caller,
    "m.go",
    &go(
        "func c(src string) {\n\tv := src // @S\n\td := T{Other: v}\n\ta := get(d)\n\tsink(a) // @K\n}",
        BARE_THEN_FIELD
    ),
    Reached
);
row!(
    /// Truth: no flow. The same with the literal as the argument. Main: Reached.
    known_limit_literal_argument,
    "m.go",
    &go(
        "func c(src string) {\n\tv := src // @S\n\ta := get(T{Other: v})\n\tsink(a) // @K\n}",
        BARE_THEN_FIELD
    ),
    Reached
);
row!(
    /// Main: NotReached.
    address_taken,
    "m.go",
    &plain("func get(p T) string {\n\tuse(p)\n\tq := &p\n\tq.Name = \"x\"\n\treturn p.Name\n}"),
    NotReached
);
row!(
    /// Truth: a flow. The name is declared twice. Main: NotReached.
    known_limit_shadowed_base,
    "m.go",
    &plain("var cond bool\n\nfunc other() T { return T{} }\n\nfunc get(p T) string {\n\tuse(p)\n\tif cond {\n\t\tp := other()\n\t\tuse(p)\n\t}\n\treturn p.Name\n}"),
    NotReached
);
row!(
    /// Truth: no flow. Main reaches it through the base read on the store line, and no second
    /// pair is published. Main: Reached.
    known_limit_overwritten_field,
    "m.go",
    &plain("func get(p T) string {\n\tuse(p)\n\tp.Name = \"x\"\n\treturn p.Name\n}"),
    Reached
);
row!(
    /// Main: Reached.
    conditional_write,
    "m.go",
    &plain("var cond bool\n\nfunc get(p T) string {\n\tuse(p)\n\tif cond {\n\t\tp.Name = \"x\"\n\t}\n\treturn p.Name\n}"),
    Reached
);
row!(
    /// Main: Reached.
    independent_field_source,
    "m.go",
    &go(
        "func c(src string, p T) {\n\ts := src // @S\n\ta := get(p, s)\n\tsink(a)  // @K\n}",
        "func get(p T, s string) string {\n\tuse(p, s)\n\tvar d T\n\td.Name = s\n\treturn d.Name\n}"
    ),
    Reached
);
row!(
    /// Main: Reached.
    bare_name,
    "m.go",
    &plain("func get(p T) T {\n\tuse(p)\n\treturn p\n}"),
    Reached
);
row!(
    /// Main: Reached.
    through_a_local,
    "m.go",
    &plain("func get(p T) string {\n\tuse(p)\n\tn := p.Name\n\treturn n\n}"),
    Reached
);
row!(
    /// Main: Reached.
    through_a_call,
    "m.go",
    &plain("func f(s string) string { return s }\n\nfunc get(p T) string {\n\tuse(p)\n\treturn f(p.Name)\n}"),
    Reached
);
row!(
    /// The result of a call given to another call. Main: Reached.
    nested_call_result,
    "m.go",
    &go(
        "func c(src T) {\n\td := src // @S\n\tx := fmt.Sprint(get(d))\n\tsink(x)  // @K\n}",
        BARE_THEN_FIELD
    ),
    Reached
);
row!(
    /// No definition at the formal: the call is not certified. Main: Reached.
    formal_read_only_through_fields,
    "m.go",
    &plain("func get(p T) string {\n\treturn p.Name\n}"),
    Reached
);
row!(
    /// Python is unchanged. Main: NotReached.
    python_unchanged,
    "m.py",
    "def get(p):\n    print(p)\n    return p.name\n\n\ndef c(src):\n    d = src  # @S\n    a = get(d)\n    sink(a)  # @K\n",
    NotReached
);
row!(
    /// JavaScript is unchanged. Main: NotReached.
    js_unchanged,
    "m.js",
    "function get(p) {\n  print(p);\n  return p.name;\n}\n\nfunction c(src) {\n  const d = src; // @S\n  const a = get(d);\n  sink(a); // @K\n}\n",
    NotReached
);

/// The result `a := get(d)` with `return p.Name` is reached only where the variable `x` is after
/// `x := p.Name` in the function itself. Both hold one scalar, so the operand is compared, not the
/// line. The forms are those the walk follows into `x` although Go has no flow: writes by a
/// callee, through an alias or by a deferred call, and a value that stands in another field.
#[test]
fn a_returned_field_is_reached_as_a_copy_of_it_in_the_function_is() {
    let forms = [
        ("*T", "p.reset()"),
        ("T", "p.reset()"),
        ("*T", "clear(p)"),
        ("*T", "q := p\n\tq.Name = \"r\""),
        ("*T", "defer func() { out = \"r\" }()"),
        ("string", "p := T{\"c\", s, 0, In{}}"),
        ("string", "e := T{Other: s}\n\tp := e"),
        ("string", "p := []T{{Other: s}}[0]"),
    ];
    let helpers = "func (t *T) reset() { t.Name = \"r\" }\n\nfunc clear(t *T) { t.Name = \"r\" }";
    for (ty, body) in forms {
        let formal = if ty == "string" { "s" } else { "p" };
        let verdict = |code: &str, operand: &str| {
            let source = format!("package main\n\n{DECLS}\n\n{helpers}\n\n{code}\n");
            verdict_at("m.go", &source, "@K", Some(operand))
        };
        let within = format!(
            "func one(src {ty}) (out string) {{\n\t{formal} := src // @S\n\t{body}\n\tuse(p)\n\tx := p.Name\n\tsink(x) // @K\n\treturn \"\"\n}}"
        );
        assert_eq!(verdict(&within, "x"), Reached, "within: {ty} {body}");
        let across = format!(
            "func get({formal} {ty}) (out string) {{\n\t{body}\n\tuse(p)\n\treturn p.Name\n}}\n\nfunc c(src {ty}) {{\n\td := src // @S\n\ta := get(d)\n\tsink(a) // @K\n}}"
        );
        assert_eq!(verdict(&across, "a"), Reached, "across: {ty} {body}");
    }
}

row!(
    /// Truth: a flow. The line has one Use of `p.Name`, the first operand; the second operand is
    /// not one path of its own. On two lines it is reached. Main: NotReached.
    known_limit_same_field_twice_on_a_line,
    "m.go",
    &go(
        "func c(src T) {\n\td := src // @S\n\t_, a := get(d)\n\tsink(a)  // @K\n}",
        "func get(p T) (string, string) {\n\tuse(p)\n\treturn p.Name, p.Name\n}"
    ),
    NotReached
);

row!(
    /// Truth: no flow, the second `return` is never run (`go vet` reports it). A returned operand
    /// is modelled in dead code too, `return s` on main as well. Main: NotReached.
    known_limit_unreachable_return,
    "m.go",
    &plain("func get(p T) string {\n\tuse(p)\n\treturn \"\"\n\treturn p.Name\n}"),
    Reached
);
