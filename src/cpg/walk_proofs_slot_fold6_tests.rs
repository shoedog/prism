//! Rule (iv), PR 3 round 7 (owner decision 2026-12-03, option B, issue 1026 row
//! `L-iv-fence-one-entry`): the element fence is experimental. It leaves the `iv` arm and runs only
//! behind its own token (`iv,fence`), which needs `iv`. Under `iv` and `iv+unknown` no local cut
//! exists, so a true flow through a rest parameter that two routes enter is never cut.

use petgraph::graph::NodeIndex;

use super::trace_proofs::WalkProofs;
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_rest_tests::{rest, Sink, JS};
use super::walk_proofs_slot_tests::{
    assert_admitted_without_fence, at, files_case, run, run_fenced, var, var_span,
};
use super::VarAccess::{Def, Use};
use crate::languages::Language;

const REAL: &str = "PRISM_TAINT_WALK_PROOFS_REAL";

fn parse(value: &str) -> Result<Option<WalkProofs>, String> {
    WalkProofs::from_parts_real(None, None, Some(value), false)
}

// ---- the switch token -----------------------------------------------------------------------

#[test]
fn the_fence_token_is_accepted_beside_iv() {
    for value in [
        "iv,fence",
        "iv,fence+unknown",
        "fence,iv",
        "iv, fence",
        "i-v,fence",
        "i,ii,iii,iv,v,fence+unknown",
    ] {
        let proofs = parse(value).unwrap_or_else(|error| panic!("`{value}`: {error}"));
        assert!(proofs.is_some(), "`{value}` switches rules on");
    }
}

#[test]
fn the_fence_token_without_iv_is_a_configuration_error_naming_both() {
    for value in ["fence", "i,ii,fence", "i,ii,iii,v,fence+unknown"] {
        let error = parse(value).expect_err(value);
        assert!(error.contains(REAL), "{value}: {error}");
        assert!(
            error.contains("fence") && error.contains("`iv`"),
            "{value}: {error}"
        );
    }
    // Alone with `+unknown` there is no rule at all; still an error.
    assert!(parse("fence+unknown").is_err());
}

#[test]
fn a_misspelled_token_is_still_an_unknown_rule() {
    let error = parse("iv,fences").expect_err("fences");
    assert!(error.contains("unknown rule `fences`"), "{error}");
}

// ---- the fence runs only behind its token ------------------------------------------------------

/// `run('fixed', t)` into `run(...xs)` reading the sibling index `xs[0]` (row
/// `s3-js-rest-sibling-index`): the fence's one purpose.
fn sibling_index() -> (Case, NodeIndex, NodeIndex) {
    rest(
        JS,
        (
            "...xs",
            "const value = xs[0]; observe(value);",
            "run('fixed', t)",
        ),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    )
}

fn reached(case: &Case, root: NodeIndex, sink: NodeIndex, arm: &str) -> bool {
    case.walk(Some(arm), root)
        .frontier_by_root
        .get(&root)
        .is_some_and(|frontier| frontier.contains(&sink))
}

#[test]
fn iv_alone_makes_no_local_cut_and_the_fence_token_restores_it() {
    let (case, root, sink) = sibling_index();
    for arm in ["iv", "iv+unknown", "i-v", "i-v+unknown"] {
        assert!(
            reached(&case, root, sink, arm),
            "{arm}: no fence without its token"
        );
    }
    for arm in ["iv,fence", "iv,fence+unknown", "i-v,fence"] {
        assert!(!reached(&case, root, sink, arm), "{arm}: the fence cuts");
    }
    let got = run(&case, root, sink);
    assert!(got.off && got.on && got.strict, "{got:?}");
    assert!(got.cut.is_empty(), "no local cut under iv: {got:?}");
    let got = run_fenced(&case, root, sink);
    assert!(got.off && !got.on && !got.strict, "{got:?}");
}

#[test]
fn all_is_not_a_way_to_turn_the_fence_on() {
    // `all` names rules this binary does not implement: it stays a configuration error.
    let error = parse("all").expect_err("all");
    assert!(error.contains("not implemented"), "{error}");
}

#[test]
fn the_summary_line_changes_only_when_the_token_is_present() {
    let line = |value: &str| parse(value).unwrap().unwrap().summary();
    let plain = line("iv");
    assert!(
        plain.ends_with("real=iv unknown=false compare=false\n"),
        "{plain}"
    );
    assert!(!plain.contains("fence"), "{plain}");
    assert!(!line("i-v+unknown").contains("fence"));
    let fenced = line("iv,fence");
    assert!(fenced.contains("fence=true"), "{fenced}");
}

// ---- the one-entry collisions are not cut under iv ---------------------------------------------

/// A two-function program; `t` is acquired in `entry` (source) and `ys[1]` is read in `finish`.
fn collision(src: &str, source: &str, sink: (&str, usize)) -> (Case, NodeIndex, NodeIndex) {
    let case = files_case(Language::JavaScript, "js", &[("a", src)]);
    let root = var(&case.cpg, "a.js", at(src, source, 0), Def);
    let start = at(src, sink.0, sink.1);
    let sink = var_span(&case.cpg, "a.js", (start, start + 2), Use);
    (case, root, sink)
}

/// `finish(t, "A"); finish("B", t)`: `t` enters the same rest Def at index 0 and then at index
/// 1, and the sink reads `ys[1]`. (Controller fixture `direct01`.)
const DIRECT01: &str = "function finish(...ys) {
  console.log(ys[1]);
}
function acquire() { return 'FLOW_VALUE'; }
function entry() {
  const t = acquire();
  finish(t, \"A\");
  finish(\"B\", t);
}
entry();
";

#[test]
fn two_direct_calls_entering_one_rest_def_are_not_cut() {
    let (case, root, sink) = collision(DIRECT01, "t = acquire();\n  finish", ("ys[1]", 0));
    assert_admitted_without_fence("direct01", &case, root, sink);
}

/// The other call order: a control that always reached.
#[test]
fn two_direct_calls_in_the_other_order_are_not_cut() {
    let src = DIRECT01.replace(
        "finish(t, \"A\");\n  finish(\"B\", t);",
        "finish(\"B\", t);\n  finish(t, \"A\");",
    );
    let (case, root, sink) = collision(&src, "t = acquire();\n  finish", ("ys[1]", 0));
    assert_admitted_without_fence("direct10", &case, root, sink);
}

/// Round 6 (sol), `wrapped-two-routes`: an earlier route reads `(xs[0])` and passes it to `finish`
/// at index 0; the true route carries `xs[1]` through two locals to `finish` at index 1.
const SOL: &str = "function finish(...ys) {
  console.log(ys[1]);
}
function run(...xs) {
  const wrong = (xs[0]);
  finish(wrong, \"FIXED_WRONG_SECOND\");
  const right = xs[1];
  const later = right;
  const latest = later;
  finish(\"FIXED_TRUE_FIRST\", latest);
}
function acquire() { return 'FLOW_VALUE'; }
function entry() {
  const t = acquire();
  run('FIXED_FIRST', t);
}
entry();
";

#[test]
fn a_parenthesised_read_on_an_earlier_route_does_not_cut_the_true_route() {
    let (case, root, sink) = collision(SOL, "t = acquire();\n  run", ("ys[1]", 0));
    assert_admitted_without_fence("sol", &case, root, sink);
}

/// The same with a computed index (`xs[k]`) in place of the parentheses.
#[test]
fn a_computed_read_on_an_earlier_route_does_not_cut_the_true_route() {
    let src = SOL.replace(
        "const wrong = (xs[0]);",
        "const k = 0; const wrong = xs[k];",
    );
    let (case, root, sink) = collision(&src, "t = acquire();\n  run", ("ys[1]", 0));
    assert_admitted_without_fence("computed", &case, root, sink);
}
