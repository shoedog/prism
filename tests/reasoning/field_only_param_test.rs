//! Go: a parameter that is read only through its fields (`sink(p.Name)`) has a definition, edges
//! to its field reads and the edge from a whole-value argument (#1259).
//!
//! Rows as in `keyed_common.rs`: seed `@S`, sink `@K`, default walk. Every row runs twice: as
//! written, and with `use(p)` as the last statement of the callee, which makes `p` an ordinary
//! parameter. In these rows a sink that is Reached as written must be Reached there too; the
//! known exceptions are pinned at the end of the file. The certification rows are excused:
//! there `use(p)` changes whether the call is certified. Each doc comment states the verdict of
//! the tree before this change.

use super::keyed_common::{verdict_at, Verdict, Verdict::*};

const DECLS: &str = "type In struct{ Name string }\n\ntype T struct {\n\tMarker, Name, Other string\n\tAge   int\n\tInner *In\n\tItems []string\n}\n\nfunc use(v ...any) {}";

/// The caller most rows use: `d := z` is the seed.
const CALLER: &str = "func c(z T) {\n\td := z // @S\n\tget(d)\n}";

/// The callee most rows use.
const CALLEE: &str = "func get(p T) {\n\tx := p.Name\n\tsink(x) // @K\n}";

fn program(helpers: &str, caller: &str, callee: &str) -> String {
    format!("package main\n\n{DECLS}\n\n{helpers}\n\n{caller}\n\n{callee}\n")
}

/// The callee with `use(p)` as the last statement of each of its functions.
fn ordinary(callee: &str) -> String {
    let mut out = String::new();
    for line in callee.lines() {
        if line == "}" {
            out.push_str("\tuse(p)\n");
        }
        out.push_str(line);
        out.push('\n');
    }
    assert_ne!(out.trim_end(), callee, "the callee has no closing line");
    out
}

fn verdict(helpers: &str, caller: &str, callee: &str) -> Verdict {
    verdict_at("m.go", &program(helpers, caller, callee), "@K", None)
}

#[track_caller]
fn check(helpers: &str, caller: &str, callee: &str, want: Verdict) {
    let as_written = verdict(helpers, caller, callee);
    let with_use = verdict(helpers, caller, &ordinary(callee));
    assert_eq!(as_written, want, "as written");
    if as_written == Reached {
        assert_eq!(with_use, Reached, "the ordinary parameter misses it");
    }
}

/// `name => caller, callee => verdict`, with the helpers a row needs in front.
macro_rules! twice {
    ($(#[$m:meta])* $name:ident, $caller:expr, $callee:expr, $want:expr) => {
        twice!($(#[$m])* $name, "", $caller, $callee, $want);
    };
    ($(#[$m:meta])* $name:ident, $helpers:expr, $caller:expr, $callee:expr, $want:expr) => {
        $(#[$m])*
        #[test]
        fn $name() {
            check($helpers, $caller, $callee, $want);
        }
    };
}

/// A row whose ordinary parameter answers the same.
macro_rules! same {
    ($(#[$m:meta])* $name:ident, $helpers:expr, $caller:expr, $callee:expr, $want:expr) => {
        $(#[$m])*
        #[test]
        fn $name() {
            assert_eq!(verdict($helpers, $caller, $callee), $want, "as written");
            assert_eq!(
                verdict($helpers, $caller, &ordinary($callee)),
                $want,
                "with use(p)"
            );
        }
    };
}

// ---- Controls written first ---------------------------------------------------------------------

twice!(
    /// Before: NotReached.
    plain_read,
    CALLER,
    CALLEE,
    Reached
);

const STORE_THEN_COPY: &str =
    "func c(z T, v string) {\n\td := z\n\td.Other = v // @S\n\tw := d\n\tget(w)\n}";

twice!(
    /// Truth: no flow. Before: NotReached.
    store_then_copy,
    STORE_THEN_COPY,
    CALLEE,
    NotReached
);
twice!(
    /// Truth: no flow. An ordinary parameter has one read per line, the first. Before: NotReached.
    two_reads_after_store_and_copy,
    "func sink(s string) {\n\tprintln(s) // @K\n}",
    STORE_THEN_COPY,
    "func get(p T) {\n\tuse(p.Marker); sink(p.Name)\n}",
    NotReached
);
twice!(
    /// Before: NotReached.
    copy_of_a_whole,
    "func c(z T) {\n\td := z // @S\n\tw := d\n\tget(w)\n}",
    CALLEE,
    Reached
);

// ---- Lost before, reached now -------------------------------------------------------------------

twice!(
    /// Before: NotReached.
    argument_read,
    CALLER,
    "func get(p T) {\n\tsink(p.Name) // @K\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    pointer,
    "func c(z *T) {\n\td := z // @S\n\tget(d)\n}",
    "func get(p *T) {\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    address_of_the_argument,
    "func c(z T) {\n\td := z // @S\n\tget(&d)\n}",
    "func get(p *T) {\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    nested_path,
    CALLER,
    "func get(p T) {\n\tx := p.Inner.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    second_read,
    CALLER,
    "func get(p T) {\n\tuse(p.Marker)\n\ty := p.Other\n\tuse(y)\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    loop_over_a_field,
    CALLER,
    "func get(p T) {\n\tfor _, i := range p.Items {\n\t\tsink(i) // @K\n\t}\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    read_in_a_function_literal,
    CALLER,
    "func get(p T) {\n\tf := func() {\n\t\tx := p.Name\n\t\tsink(x) // @K\n\t}\n\tf()\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    method_callee,
    "type S struct{}",
    "func c(z T, s S) {\n\td := z // @S\n\ts.get(d)\n}",
    "func (s S) get(p T) {\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// An interface with one implementation has one exact target. Before: NotReached.
    one_implementation,
    "type I interface{ Get(p T) }\n\ntype A struct{}",
    "func c(z T, i I) {\n\td := z // @S\n\ti.Get(d)\n}",
    "func (A) Get(p T) {\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// Before: NotReached.
    beside_a_method_call,
    "func (t T) M() {}",
    CALLER,
    "func get(p T) {\n\tp.M()\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
);
twice!(
    /// `var d T` brings no value and another definition remains. Before: NotReached.
    either_value,
    "func c(y T, q bool) {\n\tvar d T\n\tif q {\n\t\td = y // @S\n\t}\n\tget(d)\n}",
    CALLEE,
    Reached
);

// ---- Each kind of whole definition --------------------------------------------------------------

twice!(
    /// Before: NotReached.
    defined_by_a_call,
    "func mk(s T) T { return s }",
    "func c(z T) {\n\td := mk(z) // @S\n\tget(d)\n}",
    CALLEE,
    Reached
);
twice!(
    /// Before: NotReached.
    defined_by_a_range,
    "func c(zs []T) {\n\tfor _, d := range zs { // @S\n\t\tget(d)\n\t}\n}",
    CALLEE,
    Reached
);
twice!(
    /// Before: NotReached.
    defined_by_a_receive,
    "func c(ch chan T) {\n\td := <-ch // @S\n\tget(d)\n}",
    CALLEE,
    Reached
);
twice!(
    /// Before: NotReached.
    defined_by_a_type_switch,
    "func c(z any) {\n\tswitch d := z.(type) { // @S\n\tcase T:\n\t\tget(d)\n\t}\n}",
    CALLEE,
    Reached
);
twice!(
    /// Before: NotReached.
    defined_by_an_assertion,
    "func c(z any) {\n\td := z.(T) // @S\n\tget(d)\n}",
    CALLEE,
    Reached
);
twice!(
    /// Before: NotReached.
    defined_by_an_element,
    "func c(zs []T) {\n\td := zs[0] // @S\n\tget(d)\n}",
    CALLEE,
    Reached
);
twice!(
    /// Before: NotReached.
    defined_by_a_field,
    "type H struct{ F T }",
    "func c(h H) {\n\td := h.F // @S\n\tget(d)\n}",
    CALLEE,
    Reached
);
twice!(
    /// Two copies, each whole. Before: NotReached.
    copy_of_a_copy,
    "func c(z T) {\n\td := z // @S\n\tw := d\n\tx := w\n\tget(x)\n}",
    CALLEE,
    Reached
);

// ---- Refused at the site ------------------------------------------------------------------------

twice!(
    /// Truth: no flow. Before: NotReached.
    sibling_store,
    "func c(v string) {\n\tvar e T\n\te.Other = v // @S\n\tget(e)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: no flow. Before: NotReached.
    store_then_two_copies,
    "func c(z T, v string) {\n\td := z\n\td.Other = v // @S\n\tw := d\n\tx := w\n\tget(x)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: no flow. Before: NotReached.
    store_into_the_argument_of_a_call,
    "func same(s T) T { return s }",
    "func c(z T, v string) {\n\td := z\n\td.Other = v // @S\n\tw := same(d)\n\tget(w)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: no flow. Before: NotReached.
    store_after_the_copy,
    "func c(z T, v string) {\n\td := z\n\tw := d\n\td.Other = v // @S\n\tget(w)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: no flow. A literal with elements is refused. Before: NotReached.
    literal_other_field,
    "func c(v string) {\n\ts := v // @S\n\td := T{Other: s}\n\tget(d)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// The argument is a call. Before: NotReached.
    nested_result,
    "func mk(s T) T { return s }",
    "func c(z T) {\n\td := z // @S\n\tget(mk(d))\n}",
    CALLEE,
    NotReached
);
twice!(
    /// A receiver is not bound. Before: NotReached.
    receiver,
    "func c(z T) {\n\td := z // @S\n\td.get()\n}",
    "func (p T) get() {\n\tsink(p.Name) // @K\n}",
    NotReached
);

// ---- Refused at the parameter -------------------------------------------------------------------

macro_rules! refused_parameter {
    ($($(#[$m:meta])* $name:ident: $helpers:expr, $callee:expr;)*) => {
        $(twice!($(#[$m])* $name, $helpers, CALLER, $callee, NotReached);)*
    };
}

refused_parameter! {
    store_to_the_same_field: "", "func get(p T) {\n\tp.Name = \"x\"\n\tx := p.Name\n\tsink(x) // @K\n}";
    store_to_another_field: "", "func get(p T) {\n\tp.Other = \"x\"\n\tx := p.Name\n\tsink(x) // @K\n}";
    store_in_a_branch: "var q bool", "func get(p T) {\n\tif q {\n\t\tp.Name = \"x\"\n\t}\n\tx := p.Name\n\tsink(x) // @K\n}";
    store_in_a_function_literal: "", "func get(p T) {\n\tf := func() {\n\t\tp.Name = \"x\"\n\t}\n\tf()\n\tx := p.Name\n\tsink(x) // @K\n}";
    address_of_a_field: "", "func get(p T) {\n\tq := &p.Name\n\tuse(q)\n\tx := p.Name\n\tsink(x) // @K\n}";
    store_to_an_element: "", "func get(p T) {\n\tp.Items[0] = \"x\"\n\tx := p.Name\n\tsink(x) // @K\n}";
    increment_of_a_field: "", "func get(p T) {\n\tp.Age++\n\tx := p.Name\n\tsink(x) // @K\n}";
    redeclared_in_a_block: "func other() T { return T{} }", "func get(p T) {\n\t{\n\t\tp := other()\n\t\tx := p.Name\n\t\tsink(x) // @K\n\t}\n}";
    replaced: "func other() T { return T{} }", "func get(p T) {\n\tp = other()\n\tx := p.Name\n\tsink(x) // @K\n}";
    only_method_calls: "func (t T) M() string { return \"\" }", "func get(p T) {\n\tx := p.M()\n\tsink(x) // @K\n}";
    only_an_index: "", "func get(p T) {\n\tx := p.Items[0]\n\tsink(x) // @K\n}";
}

twice!(
    /// Truth: no flow, the read is of the literal's own result. The `p` of its result list counts
    /// as a bare read, so the parameter is an ordinary one, here and before. Before: Reached.
    known_limit_nested_result_name,
    CALLER,
    "func get(p T) {\n\tf := func() (p T) {\n\t\tsink(p.Name) // @K\n\t\treturn\n\t}\n\tf()\n}",
    Reached
);

// ---- Certification: the same verdict before and after -------------------------------------------

/// `a := get(d)` with the result on the sink line.
const RESULT_CALLER: &str = "func c(z T) {\n\td := z // @S\n\ta := get(d)\n\tsink(a) // @K\n}";

macro_rules! certification {
    ($($(#[$m:meta])* $name:ident: $caller:expr, $callee:expr, $want:expr;)*) => {
        $($(#[$m])*
        #[test]
        fn $name() {
            assert_eq!(verdict("", $caller, $callee), $want);
        })*
    };
}

const TWO_CALLER_DE: &str =
    "func c(z, y T) {\n\td := z // @S\n\te := y\n\ta := get(d, e)\n\tsink(a) // @K\n}";
const TWO_CALLER_ED: &str =
    "func c(z, y T) {\n\td := z // @S\n\te := y\n\ta := get(e, d)\n\tsink(a) // @K\n}";
const TWO_PARAMETERS: &str = "func get(p, q T) string {\n\tuse(q)\n\treturn p.Name\n}";

certification! {
    /// Truth: no flow; reached by the same-line step of an uncertified call.
    constant_result: RESULT_CALLER, "func get(p T) int {\n\tuse(p.Name)\n\treturn 7\n}", Reached;
    field_result: RESULT_CALLER, "func get(p T) string {\n\treturn p.Name\n}", Reached;
    two_parameters_first: TWO_CALLER_DE, TWO_PARAMETERS, Reached;
    two_parameters_second: TWO_CALLER_ED, TWO_PARAMETERS, Reached;
    returned_over_lines: "func c(z T) {\n\td := z // @S\n\ta := get(\n\t\td,\n\t)\n\tsink(a) // @K\n}",
        "func get(p T) string {\n\treturn p.Name\n}", Reached;
    /// An ordinary parameter certifies the call, and the constant is what returns.
    certified_bare: RESULT_CALLER, "func get(p T) int {\n\tuse(p)\n\treturn 7\n}", NotReached;
}

twice!(
    /// A key spelled like the parameter. Before: Reached.
    map_key,
    CALLER,
    "func get(p T) {\n\tm := map[T]string{p: \"x\"}\n\tuse(m)\n\tsink(p.Name) // @K\n}",
    Reached
);

// ---- Known limits: the truth is a flow, and it is still missed ----------------------------------

twice!(
    /// Truth: a flow. A site with a field store is not bound. Before: NotReached.
    known_limit_same_field_store,
    "func c(v string) {\n\tvar e T\n\te.Name = v // @S\n\tget(e)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: a flow. It needs a member-aware entry. Before: NotReached.
    known_limit_pointer_filled_by_store,
    "func c(v string) {\n\treq := &T{}\n\treq.Name = v // @S\n\tget(req)\n}",
    "func get(p *T) {\n\tx := p.Name\n\tsink(x) // @K\n}",
    NotReached
);
twice!(
    /// Truth: a flow, the value of `z` in `p.Name`. Before: NotReached.
    known_limit_whole_beside_a_store,
    "func c(z T, v string) {\n\td := z // @S\n\td.Other = v\n\tget(d)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: a flow. A literal with elements is refused. Before: NotReached.
    known_limit_literal_same_field,
    "func c(v string) {\n\ts := v // @S\n\td := T{Name: s}\n\tget(d)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: a flow when `q`. One definition is a literal with elements. Before: NotReached.
    known_limit_either_literal,
    "func c(y T, q bool) {\n\td := T{Name: \"a\"}\n\tif q {\n\t\td = y // @S\n\t}\n\tget(d)\n}",
    CALLEE,
    NotReached
);
twice!(
    /// Truth: a flow. Two targets are a pool. Before: NotReached.
    known_limit_two_implementations,
    "type I interface{ Get(p T) }\n\ntype A struct{}\n\ntype B struct{}",
    "func c(z T, i I) {\n\td := z // @S\n\ti.Get(d)\n}",
    "func (A) Get(p T) {\n\tx := p.Name\n\tsink(x) // @K\n}\n\nfunc (B) Get(p T) {\n\tx := p.Name\n\tuse(x)\n}",
    NotReached
);
twice!(
    /// Truth: a flow. A selector argument is not bound. Before: NotReached.
    known_limit_field_of_a_local,
    "func c(z T) {\n\td := z // @S\n\tget(d.Inner)\n}",
    "func get(p *In) {\n\tx := p.Name\n\tsink(x) // @K\n}",
    NotReached
);
same!(
    /// Truth: a flow. The second read on a line is not projected, and an ordinary parameter
    /// misses it too. Before: NotReached.
    known_limit_two_reads_whole,
    "func sink(s string) {\n\tprintln(s) // @K\n}",
    CALLER,
    "func get(p T) {\n\tuse(p.Marker); sink(p.Name)\n}",
    NotReached
);

// ---- Known limits: reached, the truth is no flow, and an ordinary parameter answers the same ----

same!(
    /// Truth: no flow, `p.Inner.Name` is "fixed". No write through an alias is modelled.
    /// Before: NotReached.
    known_limit_written_through_an_alias,
    "",
    CALLER,
    "func get(p T) {\n\tq := p.Inner\n\tq.Name = \"fixed\"\n\tx := p.Inner.Name\n\tsink(x) // @K\n}",
    Reached
);
same!(
    /// Truth: no flow. No write by a callee is modelled. Before: NotReached.
    known_limit_written_by_a_method,
    "func (i *In) Set() {\n\ti.Name = \"x\"\n}",
    CALLER,
    "func get(p T) {\n\tp.Inner.Set()\n\tx := p.Inner.Name\n\tsink(x) // @K\n}",
    Reached
);
same!(
    /// Truth: no flow. The store comes to `m` as a whole value. Before: NotReached.
    known_limit_store_handed_on,
    "func mid(m T) {\n\tget(m)\n}",
    "func c(v string) {\n\tvar e T\n\te.Other = v // @S\n\tmid(e)\n}",
    CALLEE,
    Reached
);

same! {
    /// A declared field of the parameter's name makes it an ordinary parameter, which takes every
    /// value: Reached before.
    same_name_as_a_declared_field, "",
    "func c(z T, v string) {\n\td := z\n\td.Other = v // @S\n\tget(d)\n}",
    "func get(p T) {\n\tvar row struct{ p int }\n\tuse(row)\n\tx := p.Name\n\tsink(x) // @K\n}",
    Reached
}
same! {
    /// Truth: no flow, `Other` is not `Name`. The store stands in `w` through a copy, and only
    /// the names on the right of `e` are asked, not where their value comes from. Before:
    /// NotReached.
    known_limit_field_of_a_copy_of_a_store, "type H struct{ T T }",
    "func c(z H, v string) {\n\td := z\n\td.T.Other = v // @S\n\tw := d\n\te := w.T\n\tget(e)\n}",
    CALLEE,
    Reached
}

/// Truth: no flow, `fixed` ignores its argument. The read on the later line is carried as the whole
/// path `p.Name`, and a call into a function that reads nothing of its argument is not certified (#1027),
/// so the read is carried in the caller to the call's result. A store `p.Name = v` before the same call was Reached before this change
/// and is; for this parameter the answer was NotReached, and is for one with a bare read.
#[test]
fn known_limit_constant_callee_over_lines() {
    let helpers = "func fixed(s string) string { return \"a\" }";
    let callee = "func get(p T) {\n\tr := fixed(\n\t\tp.Name,\n\t)\n\tsink(r) // @K\n}";
    assert_eq!(verdict(helpers, CALLER, callee), Reached);
    assert_eq!(verdict(helpers, CALLER, &ordinary(callee)), NotReached);
    let store = "func c(v string) {\n\tvar p T\n\tp.Name = v // @S\n\tr := fixed(\n\t\tp.Name,\n\t)\n\tsink(r) // @K\n}";
    assert_eq!(verdict(helpers, store, ""), Reached);
}

/// A read on a later line of its statement is carried as on one line, by its whole field path; the
/// edge of an ordinary parameter ends at the base `p` and is lost there. Truth: `1 + p.Age` is a flow, `0 & p.Age` is
/// none (no operator is modelled: it is Reached on one line for both kinds of parameter). Before:
/// NotReached.
#[test]
fn a_read_on_a_later_line_of_its_statement() {
    for operand in ["1 +", "0 &"] {
        let callee = |gap: &str| {
            format!("func get(p T) {{\n\tr := {operand}{gap}p.Age\n\tsink(r) // @K\n}}")
        };
        let (one, two) = (callee(" "), callee("\n\t\t"));
        assert_eq!(verdict("", CALLER, &one), Reached, "{operand} one line");
        assert_eq!(verdict("", CALLER, &two), Reached, "{operand} two lines");
        assert_eq!(verdict("", CALLER, &ordinary(&one)), Reached, "{operand}");
        assert_eq!(
            verdict("", CALLER, &ordinary(&two)),
            NotReached,
            "{operand}"
        );
    }
}

/// Truth: no flow, `get` returns 7. The calls of `get` keep the certificate they had, which is none;
/// a whole read of `p` certifies them. The value that now comes into `get` therefore goes on to `r`.
/// Before: NotReached.
#[test]
fn known_limit_uncertified_call_in_a_cycle() {
    let source = |whole: &str| {
        format!(
            "package main\n\ntype N struct{{ Next *N }}\n\nfunc get(p *N) int {{\n{whole}\tnext := p.Next\n\trelay(next)\n\treturn 7\n}}\n\n\
             func relay(next *N) {{\n\tif next != nil {{\n\t\tr := get(next)\n\t\tsink(r) // @K\n\t}}\n}}\n\n\
             func c(z *N) {{\n\td := z // @S\n\tget(d)\n}}\n"
        )
    };
    let verdict = |whole: &str| verdict_at("m.go", &source(whole), "@K", None);
    assert_eq!(verdict(""), Reached);
    assert_eq!(verdict("\t_ = p\n"), NotReached);
}

/// Truth: no flow in any row. Every parameter has these answers (#1304), so both kinds are asked.
/// Before: NotReached as written, Reached with a whole read.
#[test]
fn known_limits_shared_with_an_ordinary_parameter() {
    const TYPES: &str =
        "type V struct {\n\tName, Other string\n\tM map[string]string\n\tL []string\n\tQ chan V\n}\n\n\
         func (r *V) reset() { r.Name = \"fixed\" }\n\nfunc hand(d V) { get(d) }";
    let map = "\tm := p.M\n\tsink(m[\"a\"]) // @K\n";
    let list = "\tl := p.L\n\tsink(l[0]) // @K\n";
    let name = "\tsink(p.Name) // @K\n";
    let plain = "\td := z // @S\n\tget(d)\n";
    let stored = |rest: &str| format!("\td := z\n\td.Other = v // @S\n{rest}");
    let rows: Vec<(&str, String, String)> = vec![
        ("clear a map", format!("\tclear(p.M)\n{map}"), plain.into()),
        (
            "delete",
            format!("\tdelete(p.M, \"a\")\n{map}"),
            plain.into(),
        ),
        (
            "clear a slice",
            format!("\tclear(p.L)\n{list}"),
            plain.into(),
        ),
        (
            "copy",
            format!("\tcopy(p.L, []string{{\"f\"}})\n{list}"),
            plain.into(),
        ),
        (
            "append",
            format!("\t_ = append(p.L[:0], \"f\")\n{list}"),
            plain.into(),
        ),
        (
            "clear before the call",
            map.into(),
            "\td := z // @S\n\tclear(d.M)\n\tget(d)\n".into(),
        ),
        (
            "slice index",
            name.into(),
            stored("\tw := []V{d}\n\te := w[0]\n\tget(e)\n"),
        ),
        (
            "map index",
            name.into(),
            stored("\tw := map[string]V{\"a\": d}\n\te := w[\"a\"]\n\tget(e)\n"),
        ),
        (
            "range",
            name.into(),
            stored("\tw := []V{d}\n\tfor _, e := range w {\n\t\tget(e)\n\t}\n"),
        ),
        (
            "channel receive",
            name.into(),
            stored("\tw := d\n\te := <-w.Q\n\tget(e)\n"),
        ),
        (
            "function value called on a copy",
            name.into(),
            stored("\tw := d\n\tf := func(s V) V { return s }\n\te := f(w)\n\tget(e)\n"),
        ),
        (
            "delete before the call",
            map.into(),
            "\td := z // @S\n\tdelete(d.M, \"a\")\n\tget(d)\n".into(),
        ),
        (
            "copy before the call",
            list.into(),
            "\td := z // @S\n\tcopy(d.L, []string{\"f\"})\n\tget(d)\n".into(),
        ),
        (
            "append before the call",
            list.into(),
            "\td := z // @S\n\t_ = append(d.L[:0], \"f\")\n\tget(d)\n".into(),
        ),
        (
            "a write through an alias before the call",
            name.into(),
            "\td := z // @S\n\ta := &d\n\ta.Name = \"fixed\"\n\tget(d)\n".into(),
        ),
        (
            "a method that writes before the call",
            name.into(),
            "\td := z // @S\n\td.reset()\n\tget(d)\n".into(),
        ),
        (
            "a store of another field, handed on by a function",
            name.into(),
            stored("\thand(d)\n"),
        ),
        (
            "type assertion",
            name.into(),
            stored("\tw := any(d)\n\te := w.(V)\n\tget(e)\n"),
        ),
        (
            "type switch",
            name.into(),
            stored("\tw := any(d)\n\tswitch e := w.(type) {\n\tcase V:\n\t\tget(e)\n\t}\n"),
        ),
    ];
    for (row, callee, caller) in rows {
        let caller = format!("func c(z V, v string) {{\n{caller}}}");
        let callee = format!("func get(p V) {{\n{callee}}}");
        assert_eq!(verdict(TYPES, &caller, &callee), Reached, "{row}");
        assert_eq!(
            verdict(TYPES, &caller, &ordinary(&callee)),
            Reached,
            "{row}"
        );
    }
    let method = "func (r V) read(p V) {\n\tsink(p.Name) // @K\n}";
    for (seed, want) in [("d", Reached), ("e", NotReached)] {
        let mark = |name: &str| if name == seed { " // @S" } else { "" };
        let caller = format!(
            "func c(y, z V) {{\n\td := y{}\n\te := z{}\n\tV.read(d, e)\n}}",
            mark("d"),
            mark("e")
        );
        assert_eq!(verdict(TYPES, &caller, method), want, "from {seed}");
        assert_eq!(
            verdict(TYPES, &caller, &ordinary(method)),
            want,
            "from {seed}"
        );
    }
}

/// Truth: no flow, the call returns another value. As `known_limit_constant_callee_over_lines`, for
/// a callee that returns its other argument and for a function value. Before: NotReached.
#[test]
fn known_limit_uncertified_call_over_lines() {
    let other = "func other(s, t string) string { return t }";
    let callees = [
        "func get(p T) {\n\tr := other(\n\t\tp.Name,\n\t\t\"a\",\n\t)\n\tsink(r) // @K\n}",
        "func get(p T) {\n\tf := func(s string) string { return \"a\" }\n\tr := f(\n\t\tp.Name,\n\t)\n\tsink(r) // @K\n}",
    ];
    for callee in callees {
        assert_eq!(verdict(other, CALLER, callee), Reached, "{callee}");
        assert_eq!(
            verdict(other, CALLER, &ordinary(callee)),
            NotReached,
            "{callee}"
        );
    }
}
