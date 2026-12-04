//! Rule (iv), PR 3 fold 3 (owner adjudication 2026-12-03, issue 1026): the element fence cuts
//! only a contradiction (F1), a callee NAMED call/apply/bind is an ordinary method (F2), Go
//! field-chain receivers (F3), and a non-empty spread operand into a rest formal proves membership
//! (F5). Every refusal has a control that stays `Proved`.

use petgraph::graph::NodeIndex;

use super::walk_proofs::{self, SiteCert, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_rest_tests::{rest, Sink, JS};
use super::walk_proofs_slot_tests::{
    assert_admitted, assert_fence_refused, at, ensure_edge, files_case, run, run_fenced, var,
    var_span,
};
use super::walk_proofs_slot_unit_tests::{proved, refused, verdict, Ask};
use super::LossReason;
use super::VarAccess::{Def, Use};
use crate::languages::Language;

fn family_of(verdict: &Verdict) -> &'static str {
    match verdict {
        Verdict::Proved(cert) => cert.family,
        Verdict::Refused(_, family) | Verdict::Unknown(family) => family,
        Verdict::VersionProved(family) => family,
    }
}

fn proved_as(verdict: Verdict, family: &str) {
    assert!(matches!(verdict, Verdict::Proved(_)), "{verdict:?}");
    assert_eq!(family_of(&verdict), family, "{verdict:?}");
}

fn refused_as(verdict: Verdict, family: &str) {
    refused(verdict.clone());
    assert_eq!(family_of(&verdict), family, "{verdict:?}");
}

// ---- F1. the element fence cuts only a contradiction -------------------------------------------

/// `run(...xs)` entered by `CALL`, with the read `READ` on one line and `observe(value)` after it.
fn fence_walk(call: &str, read: &str) -> (Case, NodeIndex, NodeIndex) {
    let body = format!("const value = {read}; observe(value);");
    rest(
        JS,
        ("...xs", &body, call),
        ("xs)", 0, 2),
        Sink::Use("observe(value", 8, "value"),
    )
}

/// The supplied element is `xs[1]` (`run('fixed', t)`).
const KNOWN: &str = "run('fixed', t)";
/// The supplied element's index is unknown (`run('x', ...xs, t)`).
const UNKNOWN: &str = "run('x', ...xs, t)";

#[test]
fn a_read_that_is_no_contradiction_passes_the_fence() {
    for read in [
        "xs",
        "xs.join(' ')",
        "xs.map(String)",
        "xs.at(0)",
        "f(...xs)",
        "xs[i]",
        "xs[0x1]",
        "xs[01]",
        "xs[00]",
        "xs[\"1\"]",
        "xs['0']",
        "xs[1.0]",
        "xs[1e0]",
        "xs[0o1]",
        "xs[1_0]",
        "xs[(0)]",
        "xs[1]",
    ] {
        let (case, root, sink) = fence_walk(KNOWN, read);
        assert_admitted(read, &case, root, sink);
    }
}

#[test]
fn a_for_of_over_the_rest_array_passes_the_fence() {
    let (case, root, sink) = rest(
        JS,
        ("...xs", "for (const x of xs) { observe(x); }", KNOWN),
        ("xs)", 0, 2),
        Sink::Use("observe(x", 8, "x"),
    );
    assert_admitted("for_of", &case, root, sink);
}

#[test]
fn a_contradicting_read_is_cut() {
    for read in ["xs[0]", "xs[2]", "xs[10]", "xs.length"] {
        let (case, root, sink) = fence_walk(KNOWN, read);
        assert_fence_refused(read, &case, root, sink);
    }
}

#[test]
fn one_passing_read_among_several_on_the_line_passes_the_use() {
    let (case, root, sink) = fence_walk(KNOWN, "xs[0] + xs.length");
    assert_fence_refused("two_contradictions", &case, root, sink);
    let (case, root, sink) = fence_walk(KNOWN, "xs[0] + xs.join('')");
    assert_admitted("contradiction_plus_method", &case, root, sink);
    let (case, root, sink) = fence_walk(KNOWN, "xs[0] + xs[1]");
    assert_admitted("contradiction_plus_witness", &case, root, sink);
}

#[test]
fn with_an_unknown_index_only_length_is_cut_and_literals_are_unknown() {
    // `.length` is a contradiction whatever the supplied index.
    let (case, root, sink) = fence_walk(UNKNOWN, "xs.length");
    assert_fence_refused("unknown_length", &case, root, sink);
    // Every other read passes, also under iv+unknown.
    for read in [
        "xs",
        "xs.join('')",
        "xs.at(0)",
        "xs[i]",
        "xs[0x1]",
        "xs[\"1\"]",
    ] {
        let (case, root, sink) = fence_walk(UNKNOWN, read);
        assert_admitted(read, &case, root, sink);
    }
    // A literal subscript stays `Unknown("element_index_unknown")`: iv passes, iv+unknown cuts.
    let (case, root, sink) = fence_walk(UNKNOWN, "xs[0]");
    let got = run_fenced(&case, root, sink);
    assert!(got.off && got.on && !got.strict, "{got:?}");
}

/// The fence's own verdict (`element_fence`) for the hop `Def(r) -> Use(r)` of `run(...r)`.
fn fence(call: &str, read: &str) -> Option<Verdict> {
    let src = format!(
        "function run(...r) {{\n  {read}\n}}\nfunction main(xs) {{\n  const t = acquire();\n  {call};\n}}\n"
    );
    let mut case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let from = var(
        &case.cpg,
        "a.js",
        at(&src, call, call.find("t)").unwrap()),
        Use,
    );
    let start = at(&src, "...r", 3);
    let def = var_span(&case.cpg, "a.js", (start, start + 1), Def);
    ensure_edge(&mut case.cpg, from, def);
    let start = at(&src, "observe(r", 8);
    let next = var_span(&case.cpg, "a.js", (start, start + 1), Use);
    walk_proofs::element_fence(
        &case.cpg,
        &case.view(),
        (from, super::Relation::CallDescent),
        def,
        next,
    )
}

#[test]
fn the_fence_verdict_is_none_for_a_pass_and_refused_for_a_contradiction() {
    let cut = Verdict::Refused(LossReason::UnprovenSlot, "element_not_witnessed");
    // Known index 0 (`run(t)`).
    for read in [
        "observe(r);",
        "observe(r[0]);",
        "observe(r[0x0]);",
        "observe(r[i]);",
    ] {
        assert_eq!(fence("run(t)", read), None, "{read}");
    }
    assert_eq!(fence("run(t)", "observe(r[1]);"), Some(cut.clone()));
    assert_eq!(fence("run(t)", "observe(r.length);"), Some(cut.clone()));
    // Unknown index.
    let call = "run(...xs, t)";
    assert_eq!(fence(call, "observe(r);"), None);
    assert_eq!(fence(call, "observe(r[i]);"), None);
    assert_eq!(fence(call, "observe(r.length);"), Some(cut));
    assert_eq!(
        fence(call, "observe(r[0]);"),
        Some(Verdict::Unknown("element_index_unknown"))
    );
}

// ---- F2. a callee NAMED call/apply/bind is an ordinary method ---------------------------------

fn method_src(shape: &str, name: &str, call: &str) -> String {
    let holder = match shape {
        "class" => {
            format!("class Client {{\n  {name}(payload) {{\n    observe(payload);\n  }}\n}}\n")
        }
        _ => {
            format!("const client = {{\n  {name}(payload) {{\n    observe(payload);\n  }},\n}};\n")
        }
    };
    let make = if shape == "class" {
        "  const client = new Client();\n"
    } else {
        ""
    };
    format!("{holder}function main() {{\n  const t = acquire();\n{make}  {call};\n}}\n")
}

fn method_verdict(language: Language, ext: &str, shape: &str, name: &str, call: &str) -> Verdict {
    let src = method_src(shape, name, call);
    verdict(
        language,
        ext,
        &src,
        &Ask {
            site: call,
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: ("(payload)", 1, 7),
        },
    )
}

#[test]
fn a_method_named_call_apply_or_bind_takes_the_plain_positional_proof() {
    for (language, ext) in [
        (Language::JavaScript, "js"),
        (Language::TypeScript, "ts"),
        (Language::Tsx, "tsx"),
    ] {
        for shape in ["class", "object"] {
            for name in ["call", "apply", "bind"] {
                let call = format!("client.{name}(t)");
                proved_as(
                    method_verdict(language, ext, shape, name, &call),
                    "plain_positional",
                );
            }
        }
    }
}

#[test]
fn a_bracket_spelling_of_a_method_named_call_stays_refused() {
    for (name, call) in [
        ("call", "client[\"call\"](t)"),
        ("apply", "client['apply'](t)"),
        ("bind", "client[`bind`](t)"),
    ] {
        refused(method_verdict(
            Language::JavaScript,
            "js",
            "class",
            name,
            call,
        ));
    }
    // Control: the dot spelling of the same method is proved.
    proved(method_verdict(
        Language::JavaScript,
        "js",
        "class",
        "call",
        "client.call(t)",
    ));
}

/// `function TARGET(a, b)` called as `CALL` (formal `b` is the leaf).
fn adapter(target: &str, call: &str, actual: (&str, usize)) -> Verdict {
    let src = format!(
        "function {target}(a, b) {{\n  observe(a);\n  observe(b);\n}}\nfunction main() {{\n  const t = acquire();\n  {call};\n}}\n"
    );
    verdict(
        Language::JavaScript,
        "js",
        &src,
        &Ask {
            site: call,
            actual: (actual.0, actual.1, 1),
            slot: 1,
            leaf: ("a, b", 3, 1),
        },
    )
}

#[test]
fn an_adapter_spelling_with_another_target_name_stays_refused() {
    for (target, call, actual) in [
        ("run", "run.call(null, t)", ("t)", 0)),
        ("run", "run.apply(null, [t])", ("[t]", 1)),
        ("run", "run.bind(null, t)", ("t)", 0)),
        // The property is `call` and the target is named `apply` (and the other pairs).
        ("apply", "apply.call(null, t)", ("t)", 0)),
        ("call", "call.apply(null, [t])", ("[t]", 1)),
        ("bind", "bind.call(null, t)", ("t)", 0)),
    ] {
        let got = adapter(target, call, actual);
        refused_as(got, "call_apply_bind_adapter");
    }
    // Control: a plain call of the same function is proved.
    let src = "function run(a, b) {\n  observe(a);\n  observe(b);\n}\nfunction main() {\n  const t = acquire();\n  run(0, t);\n}\n";
    proved(verdict(
        Language::JavaScript,
        "js",
        src,
        &Ask {
            site: "run(0, t)",
            actual: ("t)", 0, 1),
            slot: 1,
            leaf: ("a, b", 3, 1),
        },
    ));
}

// ---- F3. Go field-chain receivers --------------------------------------------------------------

const GO: &str = "package main\n\ntype Svc struct{}\n\nfunc (s *Svc) Run(c string) {\n\tsink(c)\n}\n\nfunc Fn(c string) {\n\tsink(c)\n}\n\ntype Mid struct{ svc *Svc }\n\ntype S struct {\n\tsvc *Svc\n\tmid *Mid\n}\n\nfunc (h *S) entry(p *S, hs []S) {\n\tt := acquire()\n\tvar v S\n\tw := &S{}\n\tCALL\n}\n\nfunc f() *S { return nil }\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";

fn go_call(call: &str, leaf: (&str, usize)) -> Verdict {
    let site = call
        .lines()
        .find(|line| line.contains("(t)"))
        .unwrap()
        .trim();
    let src = GO.replace("CALL", call);
    verdict(
        Language::Go,
        "go",
        &src,
        &Ask {
            site,
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: (leaf.0, leaf.1, 1),
        },
    )
}

const RUN: (&str, usize) = ("Run(c", 4);

#[test]
fn a_chain_rooted_at_a_value_binding_is_a_value_receiver() {
    for call in [
        "h.svc.Run(t)",
        "h.mid.svc.Run(t)",
        "p.svc.Run(t)",
        "p.mid.svc.Run(t)",
        "v.svc.Run(t)",
        "v.mid.svc.Run(t)",
        "w.svc.Run(t)",
        "w.mid.svc.Run(t)",
        "for _, r := range hs {\n\t\tr.svc.Run(t)\n\t}",
        "for _, r := range hs {\n\t\tr.mid.svc.Run(t)\n\t}",
    ] {
        proved_as(go_call(call, RUN), "go_method_call");
    }
}

#[test]
fn a_chain_with_another_root_is_refused() {
    for (call, family) in [
        ("pkg.svc.Run(t)", "go_method_expression"),
        ("pkg.mid.svc.Run(t)", "go_method_expression"),
        ("S.svc.Run(t)", "go_method_expression"),
        ("Svc.svc.Run(t)", "go_method_expression"),
        ("(h).svc.Run(t)", "callee_shape"),
        ("f().svc.Run(t)", "callee_shape"),
        ("hs[0].svc.Run(t)", "callee_shape"),
        ("(*h).svc.Run(t)", "callee_shape"),
    ] {
        refused_as(go_call(call, RUN), family);
    }
    // A chain whose target is a plain function, not a method.
    refused_as(go_call("h.svc.Fn(t)", ("Fn(c", 3)), "callee_shape");
}

#[test]
fn plain_identifier_receivers_behave_as_before() {
    proved_as(go_call("v.Run(t)", RUN), "go_method_call");
    proved_as(go_call("h.Run(t)", RUN), "go_method_call");
    proved_as(go_call("Fn(t)", ("Fn(c", 3)), "plain_positional");
    refused_as(go_call("Svc.Run(t)", RUN), "go_method_expression");
    refused_as(go_call("pkg.Run(t)", RUN), "go_method_expression");
    refused_as(go_call("(v).Run(t)", RUN), "callee_shape");
}

// ---- F5. a non-empty spread operand into a rest formal proves membership -----------------------

/// `pack` with `formals` (every one read in the body), reached from `wrap(WRAP)` whose block is
/// `pre` then `call`. The caller `t` is a separate function, so the block holds no call before
/// the spread (the producer's `at_spread` proof needs an inert prefix).
fn alias(
    ext: &str,
    (formals, leaf): (&str, (&str, usize, usize)),
    (wrap, pre, call): (&str, &str, &str),
    (actual, slot): ((&str, usize, usize), usize),
) -> Verdict {
    let names: Vec<_> = formals
        .split(',')
        .map(|n| n.trim().trim_start_matches("..."))
        .collect();
    let reads: String = names.iter().map(|n| format!("  observe({n});\n")).collect();
    let src = format!(
        "function pack({formals}) {{\n{reads}}}\nfunction entry() {{\n  const t = acquire();\n  return wrap(t);\n}}\nfunction wrap({wrap}) {{\n  {pre}\n  {call};\n}}\n"
    );
    let case = files_case(
        if ext == "ts" {
            Language::TypeScript
        } else {
            Language::JavaScript
        },
        ext,
        &[("a", &src)],
    );
    let file = format!("a.{ext}");
    let span = |(needle, delta, len): (&str, usize, usize)| {
        let start = at(&src, needle, delta);
        (start, start + len)
    };
    let caller = var(&case.cpg, &file, at(&src, "t = acquire", 0), Def);
    let to = var_span(&case.cpg, &file, span(leaf), Def);
    let site = at(&src, call, 0);
    let cert = SiteCert {
        file: file.clone(),
        caller: case.cpg.node_file_fn(caller).unwrap(),
        site: (site, site + call.len()),
        actual: span(actual),
        slot,
        target: case.cpg.node_file_fn(to).unwrap(),
        family: "ordinary_actual",
    };
    walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, to)
}

const REST: (&str, (&str, usize, usize)) = ("first, ...rest", ("...rest", 3, 4));
const XS: ((&str, usize, usize), usize) = (("...xs)", 3, 2), 1);

#[test]
fn a_non_empty_spread_alias_into_a_rest_formal_is_membership() {
    for ext in ["js", "ts"] {
        proved_as(
            alias(
                ext,
                REST,
                ("t", "const xs = [t, 'x'];", "pack('p', ...xs)"),
                XS,
            ),
            "rest_membership_spread",
        );
    }
    // A rest formal that starts at the spread's position (`minimum == ordinal == 0`).
    proved_as(
        alias(
            "js",
            ("...rest", ("...rest", 3, 4)),
            ("t", "const xs = [t, 'x'];", "pack(...xs)"),
            (("...xs)", 3, 2), 0),
        ),
        "rest_membership_spread",
    );
    // A copy of the literal is as good as the literal.
    proved_as(
        alias(
            "js",
            REST,
            (
                "t",
                "const xs = [t, 'x']; const ys = xs;",
                "pack('p', ...ys)",
            ),
            (("...ys)", 3, 2), 1),
        ),
        "rest_membership_spread",
    );
}

#[test]
fn a_spread_that_proves_nothing_stays_refused_opaque() {
    // The operand is a parameter of the caller: an unknown yield (the old pinned shape).
    refused_as(
        alias("js", REST, ("t, xs", "", "pack('p', ...xs)"), XS),
        "opaque_spread",
    );
    // The array is empty.
    refused_as(
        alias("js", REST, ("t", "const xs = [];", "pack('p', ...xs)"), XS),
        "opaque_spread",
    );
    // The array is mutated before the call (the prefix is no longer inert).
    refused_as(
        alias(
            "js",
            REST,
            ("t", "const xs = [t, 'x']; xs.push(t);", "pack('p', ...xs)"),
            XS,
        ),
        "opaque_spread",
    );
}

#[test]
fn a_spread_before_the_rest_start_or_into_a_fixed_formal_stays_refused() {
    // The rest starts after the spread (`minimum 0 < ordinal 1`).
    refused(alias(
        "js",
        REST,
        ("t", "const xs = [t, 'x'];", "pack(...xs, 'p')"),
        (("...xs,", 3, 2), 0),
    ));
    // A fixed (non-rest) destination formal.
    refused(alias(
        "js",
        ("first, second", ("second)", 0, 6)),
        ("t", "const xs = [t, 'x'];", "pack('p', ...xs)"),
        XS,
    ));
}
