//! Rule (iv), PR 3 fold 4 (round-3 findings, issue 1026): the element fence passes when the rest
//! array may have been mutated in place (F1), a Go package-level `var` is a value receiver (F2),
//! and the tripwire write never panics (F3). Every refusal has a control that stays as before.

use petgraph::graph::NodeIndex;

use super::walk_proofs::tripwire::write_best_effort;
use super::walk_proofs::Verdict;
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_rest_tests::{rest, Sink, JS};
use super::walk_proofs_slot_tests::{assert_admitted, assert_fence_refused};
use super::walk_proofs_slot_unit_tests::{proved, refused, verdict, Ask};
use crate::languages::Language;

// ---- F1. the fence passes when the rest array may be mutated in place --------------------------

/// The supplied element is `xs[1]` (`run('fixed', t)`).
const KNOWN: &str = "run('fixed', t)";

/// `BODY` then `const value = xs[0]` (a contradiction of the supplied element `xs[1]`).
fn mutated(body: &str) -> (Case, NodeIndex, NodeIndex) {
    let body = format!("{body} const value = xs[0]; observe(value);");
    rest(
        JS,
        ("...xs", &body, KNOWN),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    )
}

#[test]
fn a_method_mutator_of_the_rest_array_disables_the_cut() {
    for mutation in [
        "xs.shift();",
        "xs.unshift(0);",
        "xs.splice(0, 1);",
        "xs.reverse();",
        "xs.sort();",
        "xs.pop();",
        "xs.push(0);",
        "xs.fill(0);",
        "xs.copyWithin(0, 1);",
    ] {
        let (case, root, sink) = mutated(mutation);
        assert_admitted(mutation, &case, root, sink);
    }
}

#[test]
fn an_assignment_to_the_rest_array_disables_the_cut() {
    for mutation in [
        "xs[1] = 0;",
        "xs[0] = 0;",
        "xs.length = 0;",
        "xs[1]++;",
        "delete xs[0];",
        "xs.length--;",
    ] {
        let (case, root, sink) = mutated(mutation);
        assert_admitted(mutation, &case, root, sink);
    }
}

#[test]
fn a_non_mutating_use_or_another_array_keeps_the_cut() {
    for body in [
        "const n = xs.length;",
        "const y = xs[1];",
        "other.shift();",
        "other.push(0);",
        "other[1] = 0;",
        "other.length = 0;",
        "other = [];",
        "xsother.shift();",
    ] {
        let (case, root, sink) = mutated(body);
        assert_fence_refused(body, &case, root, sink);
    }
}

/// The fence cuts only when the function reads the rest array SOLELY by literal index or
/// `.length`, outside write and call positions: any other occurrence passes (fold 4, positive
/// certificate; the deny-list of mutator names missed every one of these).
#[test]
fn any_other_occurrence_of_the_rest_array_disables_the_cut() {
    for body in [
        "[xs[0], xs[1]] = [xs[1], xs[0]];",
        "xs['reverse']();",
        "const ys = xs; ys.reverse();",
        "mutate(xs);",
        "Array.prototype.reverse.call(xs);",
        "for (xs[0] of other) {}",
        "xs[0]();",
        "const o = { xs };",
        "const s = xs.slice(1);",
        "const m = xs.map(String);",
        "const j = xs.join('');",
        "const f = () => xs.reverse();",
        "const [a, b] = xs;",
        "forward(...xs);",
        "const p = (xs);",
        "xs[1] += 1;",
    ] {
        let (case, root, sink) = mutated(body);
        assert_admitted(body, &case, root, sink);
    }
}

#[test]
fn a_mutator_in_the_function_disables_the_cut_whatever_its_position() {
    // After the read, and in a nested statement: the whole function body counts.
    let (case, root, sink) = rest(
        JS,
        (
            "...xs",
            "const value = xs[0]; observe(value); xs.shift();",
            KNOWN,
        ),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    );
    assert_admitted("after", &case, root, sink);
    // A rebinding of the name (a write after the read: before it the base walk is killed).
    let (case, root, sink) = rest(
        JS,
        (
            "...xs",
            "const value = xs[0]; observe(value); xs = [];",
            KNOWN,
        ),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    );
    assert_admitted("rebinding", &case, root, sink);
    let (case, root, sink) = rest(
        JS,
        (
            "...xs",
            "if (flag) { xs.reverse(); } const value = xs[0]; observe(value);",
            KNOWN,
        ),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    );
    assert_admitted("nested", &case, root, sink);
}

// ---- F2. Go package-level value receivers ------------------------------------------------------

/// `DECLS` at file scope, `CALL` in `entry`.
const GO: &str = "package main\n\nimport pkg \"example.com/pkg\"\n\nDECLS\n\ntype Svc struct{}\n\nfunc (s *Svc) Run(c string) {\n\tsink(c)\n}\n\nfunc entry() {\n\tt := acquire()\n\tCALL\n}\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";

fn go_pkg(decls: &str, call: &str) -> Verdict {
    let src = GO.replace("DECLS", decls).replace("CALL", call);
    let site = call
        .lines()
        .find(|line| line.contains("(t)"))
        .unwrap()
        .trim();
    verdict(
        Language::Go,
        "go",
        &src,
        &Ask {
            site,
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: ("Run(c", 4, 1),
        },
    )
}

fn family_of(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Proved(cert) => cert.family,
        Verdict::Refused(_, family) | Verdict::Unknown(family) => family,
        Verdict::VersionProved(family) => family,
    }
}

#[test]
fn a_package_level_var_is_a_value_receiver() {
    for decls in [
        "var runner *Svc",
        "var runner = &Svc{}",
        "var runner *Svc = &Svc{}",
        "var other, runner *Svc",
        "var (\n\tother int\n\trunner *Svc\n)",
        "var (\n\trunner = &Svc{}\n)",
    ] {
        let got = go_pkg(decls, "runner.Run(t)");
        proved(got.clone());
        assert_eq!(family_of(&got), "go_method_call", "{decls}");
    }
}

#[test]
fn a_function_local_declaration_is_still_a_value_receiver() {
    let got = go_pkg("var unrelated int", "runner := &Svc{}\n\trunner.Run(t)");
    proved(got);
}

#[test]
fn an_import_name_a_type_name_or_a_top_level_const_stays_refused() {
    for (decls, call) in [
        ("var unrelated int", "pkg.Run(t)"),
        ("var unrelated int", "Svc.Run(t)"),
        ("const runner = 1", "runner.Run(t)"),
        ("type runner struct{}", "runner.Run(t)"),
        ("func runner() {}", "runner.Run(t)"),
        // A package var of ANOTHER name proves nothing for this root.
        ("var other *Svc", "runner.Run(t)"),
        // A var inside a function that is not the caller proves nothing.
        ("func g() { var runner *Svc; _ = runner }", "runner.Run(t)"),
    ] {
        let got = go_pkg(decls, call);
        refused(got.clone());
        assert_eq!(family_of(&got), "go_method_expression", "{decls} {call}");
    }
}

// ---- F3. the tripwire write must not panic -----------------------------------------------------

struct Failing;

impl std::io::Write for Failing {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::other("closed"))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Err(std::io::Error::other("closed"))
    }
}

#[test]
fn a_failing_writer_does_not_panic() {
    let got = std::panic::catch_unwind(|| write_best_effort(&mut Failing, "note"));
    assert!(
        got.is_ok(),
        "write_best_effort panicked on a failing writer"
    );
}

#[test]
fn a_working_writer_gets_the_line_and_a_newline() {
    let mut out = Vec::new();
    write_best_effort(&mut out, "note");
    assert_eq!(out, b"note\n");
}
