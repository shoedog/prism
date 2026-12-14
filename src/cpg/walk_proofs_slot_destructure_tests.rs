//! Rule (iv), the destructure certificate (DESIGN 5.2 (iv); RECOVERY.md `tr1-ts-destructure`):
//! an object-literal actual whose destination Def is the leaf of an object pattern is admitted
//! when the literal supplies the leaf's key (plain key, no spread, computed or non-plain key
//! AFTER it; one before it cannot override it).
//! Each covered form is a control; each refused form is the same fixture with one change and
//! must be refused `unproven_slot`. A site-less (JSX attribute) crossing is not decided here.

use petgraph::graph::NodeIndex;

use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_tests::{
    assert_admitted, assert_refused, at, ensure_edge, files_case, run, var, var_span,
};
use super::VarAccess::{Def, Use};
use crate::languages::Language;

/// `run(PATTERN)` exec'ing `SINK`, called from `main()` after `PRE` as `CALL`. `t` flows from
/// the `t` of `call_t` (a needle inside the source; its first byte is the Use) into the leaf Def
/// spelled by `leaf` (needle, delta, length) and on to the sink Use `sink`.
struct Fixture<'a> {
    pattern: &'a str,
    outer: &'a str,
    pre: &'a str,
    call: &'a str,
    from: (&'a str, usize),
    leaf: (&'a str, usize, usize),
    sink: &'a str,
}

fn build(f: &Fixture<'_>, edge: bool) -> (Case, NodeIndex, NodeIndex, NodeIndex) {
    let src = format!(
        "import {{ exec }} from 'child_process';\n{}function run({}) {{\n  exec({});\n}}\nfunction main() {{\n  const t = acquire();\n  {}\n  {};\n}}\n",
        f.outer, f.pattern, f.sink, f.pre, f.call
    );
    let mut case = files_case(Language::TypeScript, "ts", &[("a", &src)]);
    let root = var(&case.cpg, "a.ts", at(&src, "t = acquire", 0), Def);
    let from = var(&case.cpg, "a.ts", at(&src, f.from.0, f.from.1), Use);
    let (needle, delta, len) = f.leaf;
    let start = at(&src, needle, delta);
    let to = var_span(&case.cpg, "a.ts", (start, start + len), Def);
    if edge {
        ensure_edge(&mut case.cpg, from, to);
    }
    let sink_at = at(&src, &format!("exec({}", f.sink), 5);
    let sink = var_span(&case.cpg, "a.ts", (sink_at, sink_at + f.sink.len()), Use);
    (case, root, sink, from)
}

macro_rules! destructure {
    ($($name:ident: $verdict:ident, $fixture:expr;)*) => {$(
        #[test]
        fn $name() {
            let (case, root, sink, _) = build(&$fixture, true);
            $verdict(stringify!($name), &case, root, sink);
        }
    )*};
}

const SHORTHAND: Fixture<'static> = Fixture {
    pattern: "{cmd}: {cmd: string}",
    outer: "",
    pre: "",
    call: "run({cmd: t})",
    from: ("cmd: t", 5),
    leaf: ("{cmd}", 1, 3),
    sink: "cmd",
};

destructure! {
    // tr1-ts-destructure: the recovered flow.
    shorthand_with_a_ts_annotation_is_covered: assert_admitted, SHORTHAND;
    shorthand_default_is_covered: assert_admitted, Fixture {
        pattern: "{cmd = 'x'}: {cmd?: string}", leaf: ("{cmd =", 1, 3), ..SHORTHAND };
    rename_is_covered: assert_admitted, Fixture {
        pattern: "{cmd: c}: {cmd: string}", leaf: ("cmd: c", 5, 1), sink: "c", ..SHORTHAND };
    spread_before_the_key_is_covered: assert_admitted, Fixture {
        pre: "const extra = {cmd: 'x'};", call: "run({...extra, cmd: t})", from: ("cmd: t", 5), ..SHORTHAND };
    computed_key_before_the_key_is_covered: assert_admitted, Fixture {
        pre: "const k = 'cmd';", call: "run({[k]: 1, cmd: t})", from: ("cmd: t", 5), ..SHORTHAND };
    duplicate_key_last_wins_is_covered: assert_admitted, Fixture {
        call: "run({cmd: 'x', cmd: t})", from: ("cmd: t", 5), ..SHORTHAND };
    key_is_found_after_unrelated_plain_keys: assert_admitted, Fixture {
        pattern: "{cmd}: {cmd: string, n: number}", call: "run({n: 1, 'x': 2, cmd: t})", ..SHORTHAND };
    string_key_is_covered: assert_admitted, Fixture {
        call: "run({'cmd': t})", from: ("'cmd': t", 7), ..SHORTHAND };
    parenthesized_literal_is_covered: assert_admitted, Fixture {
        call: "run(({cmd: t}))", from: ("cmd: t", 5), ..SHORTHAND };
    asserted_literal_is_covered: assert_admitted, Fixture {
        call: "run({cmd: t} as {cmd: string})", from: ("cmd: t", 5), ..SHORTHAND };
    // Refused: the pattern member is not a plain leaf.
    rest_member_is_refused: assert_refused, Fixture {
        pattern: "{...r}: {cmd: string}", leaf: ("...r", 3, 1), sink: "r", ..SHORTHAND };
    nested_pattern_is_refused: assert_refused, Fixture {
        pattern: "{a: {b}}: {a: {b: string}}", call: "run({a: {b: t}})", from: ("b: t", 3),
        leaf: ("{b}}", 1, 1), sink: "b", ..SHORTHAND };
    computed_pattern_key_is_refused: assert_refused, Fixture {
        pattern: "{[k]: v}: Record<string, string>", outer: "const k = 'cmd';\n",
        leaf: ("[k]: v", 5, 1), sink: "v", ..SHORTHAND };
    // Refused: the literal does not prove the key.
    spread_after_the_key_is_refused: assert_refused, Fixture {
        pre: "const extra = {};", call: "run({cmd: t, ...extra})", ..SHORTHAND };
    computed_key_after_the_key_is_refused: assert_refused, Fixture {
        pre: "const k = 'cmd';", call: "run({cmd: t, [k]: 1})", ..SHORTHAND };
    wrong_key_is_refused: assert_refused, Fixture {
        pattern: "{cmd}: {cmd: string, other?: string}", call: "run({other: t})",
        from: ("other: t", 7), ..SHORTHAND };
    // Refused: the object is built elsewhere, so there is no key to check.
    identifier_argument_is_refused: assert_refused, Fixture {
        pre: "const o = {cmd: t};", call: "run(o)", from: ("run(o", 4), ..SHORTHAND };
}

/// Control: the same fixture with the first duplicate carrying `t` is no flow in either arm
/// (the last property wins), so the rule must not invent one.
#[test]
fn duplicate_key_first_loses_is_no_flow() {
    let fixture = Fixture {
        call: "run({cmd: t, cmd: 'x'})",
        ..SHORTHAND
    };
    let (case, root, sink, _) = build(&fixture, false);
    let got = run(&case, root, sink);
    assert!(!got.off && !got.on && !got.strict, "{got:?}");
}
