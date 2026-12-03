//! Rule (iv), PR 3 fold 2 (review r2): closed positive lists for the JS callee and the Go
//! receiver, independent refusals ahead of containment `Unknown`, the `__proto__` shorthand, and
//! the pinned limits of DESIGN "PR 3 as built". Every refusal has a control that stays `Proved`.

use super::walk_proofs::Verdict;
use super::walk_proofs_slot_unit_tests::{js, proved, refused, verdict, Ask};
use crate::languages::Language;

fn unknown(verdict: Verdict) {
    assert!(matches!(verdict, Verdict::Unknown(_)), "{verdict:?}");
}

/// Like `js`, with every named formal read in the body (a Def exists for each).
fn reads(formals: &str, call: &str) -> String {
    let names: Vec<_> = formals
        .split(',')
        .map(|n| n.trim().trim_start_matches("..."))
        .collect();
    let body: String = names.iter().map(|n| format!("  observe({n});\n")).collect();
    format!("function run({formals}) {{\n{body}}}\nfunction main(xs) {{\n  const t = acquire();\n  {call};\n}}\n")
}

fn call_js(
    language: Language,
    ext: &str,
    formals: &str,
    call: &str,
    actual: (&str, usize, usize),
    leaf: (&str, usize),
) -> Verdict {
    let src = reads(formals, call);
    verdict(
        language,
        ext,
        &src,
        &Ask {
            site: call,
            actual,
            slot: 0,
            leaf: (leaf.0, leaf.1, 1),
        },
    )
}

// ---- A. JS/TS/TSX callee: plain identifier or dot member, never call/apply/bind -------------------

#[test]
fn only_a_plain_identifier_or_a_dot_member_callee_is_proved() {
    for call in [
        "run[\"call\"](t, \"x\")",
        "(run)(t, \"x\")",
        "(run[\"call\"])(t, \"x\")",
        "run.call(t, \"x\")",
        "run.apply(t, \"x\")",
        "run.bind(t, \"x\")",
        "run[k](t, \"x\")",
        "run[\"c\\u0061ll\"](t, \"x\")",
        "run[`call`](t, \"x\")",
        "run.c\\u0061ll(t, \"x\")",
        "(0, run)(t, \"x\")",
    ] {
        refused(call_js(
            Language::JavaScript,
            "js",
            "a",
            call,
            ("t,", 0, 1),
            ("run(a", 4),
        ));
    }
    for (language, ext) in [
        (Language::JavaScript, "js"),
        (Language::TypeScript, "ts"),
        (Language::Tsx, "tsx"),
    ] {
        for call in ["run(t, \"x\")", "obj.run(t, \"x\")"] {
            proved(call_js(
                language,
                ext,
                "a",
                call,
                ("t,", 0, 1),
                ("run(a", 4),
            ));
        }
    }
}

// ---- B. Go: plain function or a value-receiver selector ------------------------------------------

const GO: &str = "package main\n\ntype A struct{}\n\nfunc (a *A) Run(p string, tail ...string) {\n\tsink(p)\n}\n\ntype B struct{}\n\nfunc (b B) Go(p string) {\n\tsink(p)\n}\n\ntype U = A\n\ntype G[T any] struct{}\n\nfunc (g G[T]) RunG(p string, tail ...string) {\n\tsink(p)\n}\n\nfunc f(p string) {\n\tsink(p)\n}\n\nfunc use(a *A, v B) {\n\tt := acquire()\n\tvar w A\n\tCALL\n}\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";

fn go_call(call: &str, leaf: (&str, usize)) -> Verdict {
    go_call_after("", call, leaf)
}

fn go_call_after(before: &str, call: &str, leaf: (&str, usize)) -> Verdict {
    let src = GO.replace("CALL", &format!("{before}{call}"));
    verdict(
        Language::Go,
        "go",
        &src,
        &Ask {
            site: call,
            actual: ("t,", 0, 1),
            slot: 0,
            leaf: (leaf.0, leaf.1, 1),
        },
    )
}

#[test]
fn go_method_expressions_and_non_value_receivers_are_refused() {
    for call in [
        "(*A).Run(t, \"fixed\")",
        "pkg.A.Run(t, \"fixed\")",
        "(*pkg.A).Run(t, \"fixed\")",
        "U.Run(t, \"fixed\")",
        "(a).Run(t, \"fixed\")",
        "(*a).Run(t, \"fixed\")",
        "A.Run(t, \"fixed\")",
        "pkg.Run(t, \"fixed\")",
    ] {
        refused(go_call(call, ("Run(p", 4)));
    }
    refused(go_call("G[int].RunG(t, \"fixed\")", ("RunG(p", 5)));
    refused(go_call("(f)(t,)", ("f(p", 2)));
}

#[test]
fn go_value_receivers_and_plain_functions_stay_proved() {
    // Parameter and local receivers, pointer and value method sets, a package function.
    proved(go_call("a.Run(t, \"x\")", ("Run(p", 4)));
    proved(go_call("w.Run(t, \"x\")", ("Run(p", 4)));
    proved(go_call("v.Go(t, )", ("Go(p", 3)));
    proved(go_call("f(t, )", ("f(p", 2)));
}

#[test]
fn l_iv_go_value_spelled_like_the_receiver_type_refuses() {
    // A local value `A` of type `*A` (legal: the type is read before the name is declared).
    refused(go_call_after(
        "A := &A{}\n\t",
        "A.Run(t, \"x\")",
        ("Run(p", 4),
    ));
}

// ---- C. independent refusals come before the containment Unknown ---------------------------------

#[test]
fn a_contained_spread_element_keeps_its_ordinal_and_later_aborts() {
    let ts = |formals: &str, call: &str, leaf: (&str, usize)| {
        let needle = if call.contains("[void t]") || call.contains("void t]") {
            "t]"
        } else {
            "t,"
        };
        call_js(
            Language::TypeScript,
            "ts",
            formals,
            call,
            (needle, 0, 1),
            leaf,
        )
    };
    // (1) The element index counts: `[(t, "fixed")]` sits at position 0, formal b is ordinal 1.
    refused(ts(
        "a, b",
        "run(...[(t, \"fixed\")], \"other\")",
        ("a, b", 3),
    ));
    refused(ts("a, b", "run(...[1, (t, \"fixed\")])", ("a, b", 0)));
    // (2) A contained element that starts before the rest start.
    refused(ts("a, ...r", "run(...[void t])", ("...r", 3)));
    // (3) A definite later abort.
    refused(ts("a", "run(...[void t], ...null)", ("run(a", 4)));
    // Controls: containment is the only unresolved fact.
    unknown(ts("a", "run(...[void t])", ("run(a", 4)));
    unknown(ts("a, b", "run(...[1, (t, \"fixed\")])", ("a, b", 3)));
}

#[test]
fn a_contained_destructure_value_still_hits_the_initializer_refusal() {
    let src = "function run({cmd = \"fixed\"}: any) {\n  observe(cmd);\n}\nfunction main() {\n  const t = acquire();\n  CALL;\n}\n";
    let ask = |call: &'static str, needle: &'static str| {
        let src = src.replace("CALL", call);
        verdict(
            Language::TypeScript,
            "ts",
            &src,
            &Ask {
                site: call,
                actual: (needle, 0, 1),
                slot: 0,
                leaf: ("cmd =", 0, 3),
            },
        )
    };
    refused(ask("run({cmd: void t})", "t}"));
    // Control: containment alone stays Unknown.
    unknown(ask("run({cmd: c ? t : \"x\"})", "t :"));
}

// ---- D. `__proto__` shorthand is an own data property ---------------------------------------------

#[test]
fn a_proto_shorthand_member_is_a_witness_but_a_pair_is_not() {
    let src = |call: &str| {
        format!("function run({{__proto__: cmd}}: any) {{\n  observe(cmd);\n}}\nfunction main() {{\n  const t = acquire();\n  const __proto__ = t;\n  {call};\n}}\n")
    };
    let ask = |call: &str, needle: &str, len: usize| {
        let src = src(call);
        verdict(
            Language::TypeScript,
            "ts",
            &src,
            &Ask {
                site: call,
                actual: (needle, 0, len),
                slot: 0,
                leaf: ("cmd}", 0, 3),
            },
        )
    };
    proved(ask("run({__proto__})", "__proto__})", 9));
    refused(ask("run({__proto__: t})", "t})", 1));
    refused(ask("run({\"__proto__\": t})", "t})", 1));
}

// ---- E. pinned limits ------------------------------------------------------------------------------

#[test]
fn l_iv_spread_rest_nonempty_operand_into_rest_is_refused() {
    refused(call_js(
        Language::JavaScript,
        "js",
        "a, ...r",
        "run(...xs)",
        ("...xs", 3, 2),
        ("...r", 3),
    ));
}

#[test]
fn l_iv_composed_values_are_containment_unknown() {
    let ask = |call: &str, needle: &str| {
        let src = format!("function run({{cmd}}: any) {{\n  observe(cmd);\n}}\nfunction main() {{\n  const t = acquire();\n  {call};\n}}\n");
        verdict(
            Language::TypeScript,
            "ts",
            &src,
            &Ask {
                site: call,
                actual: (needle, 0, 1),
                slot: 0,
                leaf: ("cmd}", 0, 3),
            },
        )
    };
    unknown(ask("run({cmd: \"ls \" + t})", "t}"));
    unknown(ask("run({cmd: `ls ${t}`})", "t}`"));
}
