//! Rule (iv) for JS/TS rest formals and the element-value fence (DESIGN 5.2 (iv), the fence runs only
//! under `iv,fence` since round 7): a rest hop
//! proves membership only, so onward flow from the rest Def is cut only by a contradiction of
//! the supplied element (`xs.length` or a sibling literal index `xs[j]`); every other read,
//! a computed index included, passes (fold 3). Controls (admitted) sit beside every refusal.

use petgraph::graph::NodeIndex;

use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_tests::{
    assert_admitted, assert_fence_refused, assert_refused, at, ensure_edge, files_case, var,
    var_span,
};
use super::VarAccess::{Def, Use};
use crate::languages::Language;

/// What the sink is: a `Use` spelled `name` after `needle` (+delta), or the formal Def itself.
pub(super) enum Sink<'a> {
    Use(&'a str, usize, &'a str),
    Formal,
}

/// `function run(PARAMS) { BODY }` called as `CALL` from `main(xs)`, with `t` flowing from the
/// call into the formal spelled at `formal` (needle, delta, name length) and on to `sink`.
#[allow(clippy::too_many_arguments)]
pub(super) fn rest(
    (language, ext): (Language, &str),
    (params, body, call): (&str, &str, &str),
    formal: (&str, usize, usize),
    sink: Sink<'_>,
) -> (Case, NodeIndex, NodeIndex) {
    let xs = if ext == "ts" { "xs: string[]" } else { "xs" };
    // One statement per line: a same-line chain is demoted by the base graph before the rule runs.
    let body = body.replace("; ", ";\n  ");
    let src = format!("function run({params}) {{\n  {body}\n}}\nfunction main({xs}) {{\n  const t = acquire();\n  {call};\n}}\n");
    let mut case = files_case(language, ext, &[("a", &src)]);
    let file = format!("a.{ext}");
    let root = var(&case.cpg, &file, at(&src, "t = acquire", 0), Def);
    let rel = [" t", "(t", "[t"]
        .iter()
        .find_map(|m| call.find(m))
        .unwrap()
        + 1;
    let from = var(&case.cpg, &file, at(&src, call, rel), Use);
    let (needle, delta, len) = formal;
    let start = at(&src, needle, delta);
    let to = var_span(&case.cpg, &file, (start, start + len), Def);
    ensure_edge(&mut case.cpg, from, to);
    let sink = match sink {
        Sink::Formal => to,
        Sink::Use(needle, delta, name) => {
            let start = at(&src, needle, delta);
            var_span(&case.cpg, &file, (start, start + name.len()), Use)
        }
    };
    (case, root, sink)
}

pub(super) const JS: (Language, &str) = (Language::JavaScript, "js");
pub(super) const TS: (Language, &str) = (Language::TypeScript, "ts");

macro_rules! rest_cases {
    ($($name:ident: $lang:ident, ($params:literal, $body:literal, $call:literal), ($fneedle:literal, $fdelta:literal, $flen:literal), $sink:expr, $verdict:ident;)*) => {$(
        #[test]
        fn $name() {
            let (case, root, sink) = rest($lang, ($params, $body, $call), ($fneedle, $fdelta, $flen), $sink);
            $verdict(stringify!($name), &case, root, sink);
        }
    )*};
}

rest_cases! {
    // tr1-js-rest: `t` is args[0].
    rest_formal_takes_the_first_argument_and_its_element_zero:
        JS, ("...args", "observe(args[0]);", "run(t)"), ("args)", 0, 4), Sink::Use("observe(args", 8, "args"), assert_admitted;
    // s3-js-rest-before-inner-call: `'fixed'` is xs[0], `t` is xs[1].
    supplied_element_index_one_reaches_xs_one:
        JS, ("...xs", "const value = xs[1]; observe(value);", "run('fixed', t)"), ("xs)", 0, 2), Sink::Use("observe(value", 8, "value"), assert_admitted;
    sibling_index_zero_is_no_witness_for_element_one:
        JS, ("...xs", "const value = xs[0]; observe(value);", "run('fixed', t)"), ("xs)", 0, 2), Sink::Use("observe(value", 8, "value"), assert_fence_refused;
    length_is_no_witness_for_the_supplied_element:
        JS, ("...xs", "observe(xs.length);", "run(...['fixed', t])"), ("xs)", 0, 2), Sink::Use("observe(xs.length", 8, "xs.length"), assert_fence_refused;
    computed_index_passes_the_fence:
        JS, ("...xs", "const i = 1; const value = xs[i]; observe(value);", "run('fixed', t)"), ("xs)", 0, 2), Sink::Use("observe(value", 8, "value"), assert_admitted;
    dense_spread_element_one_reaches_xs_one:
        JS, ("...xs", "const value = xs[1]; observe(value);", "run(...['fixed', t])"), ("xs)", 0, 2), Sink::Use("observe(value", 8, "value"), assert_admitted;
    dense_spread_sibling_index_is_no_witness:
        JS, ("...xs", "const value = xs[0]; observe(value);", "run(...['fixed', t])"), ("xs)", 0, 2), Sink::Use("observe(value", 8, "value"), assert_fence_refused;
    // Rest ordinal r = 1: `t` at runtime position 1 is r[0].
    rest_after_a_fixed_formal_indexes_from_the_rest_start:
        JS, ("a, ...r", "const v = r[0]; observe(v);", "run('x', t)"), ("r)", 0, 1), Sink::Use("observe(v", 8, "v"), assert_admitted;
    rest_after_a_fixed_formal_sibling_index_is_no_witness:
        JS, ("a, ...r", "const v = r[1]; observe(v);", "run('x', t)"), ("r)", 0, 1), Sink::Use("observe(v", 8, "v"), assert_fence_refused;
    // Position 0 is formal a, not the rest.
    first_actual_never_enters_a_rest_that_starts_at_one:
        JS, ("a, ...r", "observe(a); observe(r);", "run(t)"), ("r)", 0, 1), Sink::Formal, assert_refused;
    first_actual_enters_the_fixed_formal_before_the_rest:
        JS, ("a, ...r", "observe(a); observe(r);", "run(t)"), ("a, ...r", 0, 1), Sink::Use("observe(a", 8, "a"), assert_admitted;
    // An unknown-length prefix proves membership once enough fixed arguments precede it.
    unknown_spread_after_enough_arguments_proves_rest_membership:
        JS, ("a, ...r", "observe(r);", "run('x', ...xs, t)"), ("r)", 0, 1), Sink::Formal, assert_admitted;
    unknown_spread_alone_cannot_prove_rest_membership:
        JS, ("a, ...r", "observe(r);", "run(...xs, t)"), ("r)", 0, 1), Sink::Formal, assert_refused;
    // TS `this` is no formal: rest ordinal 0, fixed formal ordinal 0.
    ts_this_parameter_is_excluded_from_the_rest_ordinal:
        TS, ("this: object, ...args: string[]", "observe(args);", "run(t)"), ("args:", 0, 4), Sink::Formal, assert_admitted;
    ts_this_parameter_is_excluded_from_fixed_ordinals:
        TS, ("this: object, a: string", "observe(a);", "run(t)"), ("a: string", 0, 1), Sink::Use("observe(a", 8, "a"), assert_admitted;
}
