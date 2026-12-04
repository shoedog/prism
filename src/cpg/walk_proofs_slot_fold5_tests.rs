//! Rule (iv), PR 3 fold 5 (confirmation-round finding 1): the element fence cuts only when EVERY
//! spelling of the rest name is read in a value-reading position (a closed list of parent kinds).
//! A wrapped write target (parenthesis, TS non-null assertion, `as`, angle cast, a pattern element
//! behind a parenthesis, a write in a nested arrow) is not on the list, so the fence passes.

use petgraph::graph::NodeIndex;

use super::walk_proofs::read_only;
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_rest_tests::{rest, Sink, JS, TS};
use super::walk_proofs_slot_tests::{assert_admitted, assert_fence_refused};
use crate::languages::Language;

/// The supplied element is `xs[1]` (`run('fixed', t)`).
const KNOWN: &str = "run('fixed', t)";

/// `BODY` then `const value = xs[0]` (a sibling index, a contradiction of the supplied element).
fn wrapped(lang: (Language, &str), body: &str) -> (Case, NodeIndex, NodeIndex) {
    let body = format!("{body} const value = xs[0]; observe(value);");
    rest(
        lang,
        ("...xs", &body, KNOWN),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    )
}

macro_rules! passes {
    ($($name:ident: $lang:ident, $body:literal;)*) => {$(
        #[test]
        fn $name() {
            let (case, root, sink) = wrapped($lang, $body);
            assert_admitted($body, &case, root, sink);
        }
    )*};
}

passes! {
    f1_a_parenthesised_write_target_passes_the_fence: JS, "(xs[0]) = xs[1];";
    f2_a_non_null_write_target_passes_the_fence: TS, "xs[0]! = xs[1]!;";
    f3_an_as_cast_write_target_passes_the_fence: TS, "(xs[0] as string) = xs[1];";
    f4_an_angle_cast_write_target_passes_the_fence: TS, "(<any>xs[0]) = xs[1];";
    // F7: the parenthesised pattern element `[(xs[0])]` does not parse cleanly in the unit harness, so
    // the non-null form of the same shape stands in for it.
    f7_a_non_null_pattern_element_passes_the_fence: TS, "[xs[0]!] = [xs[1]];";
    // F8: the write is inside a nested arrow; `read_only` walks nested callables, and the target's
    // parent (a parenthesis) is not a value-reading position.
    f8_a_write_in_a_nested_arrow_passes_the_fence: JS, "const f = () => { (xs[0]) = xs[1]; }; f();";
    f10_a_parenthesised_augmented_target_passes_the_fence: JS, "(xs[0]) += xs[1];";
}

/// Census F6: truth is no flow (`t` never moves), so the pass is a label-only change in the safe
/// direction: a failing certificate only removes a cut.
#[test]
fn a_wrapped_update_passes_the_fence_which_is_the_safe_direction_with_no_true_flow() {
    let (case, root, sink) = wrapped(JS, "(xs[0])++;");
    assert_admitted("(xs[0])++", &case, root, sink);
}

/// The two control rows stay cut: every spelling is a value read in a listed position (the
/// declarator value, an element of `arguments`).
#[test]
fn the_sibling_index_and_length_controls_stay_cut() {
    let (case, root, sink) = wrapped(JS, "");
    assert_fence_refused("sibling index", &case, root, sink);
    let (case, root, sink) = rest(
        JS,
        ("...xs", "observe(xs.length);", "run(...['fixed', t])"),
        ("xs)", 0, 2),
        Sink::Use("observe(xs.length", 8, "xs.length"),
    );
    assert_fence_refused("length", &case, root, sink);
}

/// Every closed-list position still certifies: each is a value read, so the cut stays.
#[test]
fn each_listed_value_position_keeps_the_cut() {
    for body in [
        "const a = xs[1];",
        "let b; b = xs[1];",
        "let c = 0; c += xs[1];",
        "const d = xs[1] + xs.length;",
        "const e = `${xs[1]}`;",
        "observe(xs[1], xs.length);",
    ] {
        let (case, root, sink) = wrapped(JS, body);
        assert_fence_refused(body, &case, root, sink);
    }
}

/// F9, at the certificate: a graph walk reaches the sink through the witness read `xs[1]` that
/// feeds the loop, so the end-to-end harness cannot isolate the target; the certificate itself
/// must be withheld for `for ((xs[0]) of ys)`.
#[test]
fn f9_a_parenthesised_for_of_target_withholds_the_read_only_certificate() {
    let (case, _, _) = wrapped(JS, "for ((xs[0]) of [xs[1]]) {}");
    let parsed = &case.files["a.js"];
    let function = parsed.tree.root_node().named_child(0).unwrap();
    let rest = function
        .child_by_field_name("parameters")
        .unwrap()
        .named_child(0)
        .unwrap();
    let def = rest.named_child(0).unwrap();
    let bytes = (def.start_byte(), def.end_byte());
    assert!(!read_only(parsed, function, "xs", bytes));
    // The unwrapped control certifies.
    let (case, _, _) = wrapped(JS, "const y = xs[1];");
    let parsed = &case.files["a.js"];
    let function = parsed.tree.root_node().named_child(0).unwrap();
    let rest = function
        .child_by_field_name("parameters")
        .unwrap()
        .named_child(0)
        .unwrap();
    let def = rest.named_child(0).unwrap();
    assert!(read_only(
        parsed,
        function,
        "xs",
        (def.start_byte(), def.end_byte())
    ));
}
