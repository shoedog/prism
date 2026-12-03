//! Rule (iv), PR 3 fold 1 (review r1): Go method expressions, JS adapter spellings, the
//! destructure key certificate, value containment, tagged templates, the TS instantiation
//! wrapper in a spread prefix, the Python constructor call and the pinned known limit
//! `L-iv-fence-whole-read`. Every refusal has a control that stays `Proved`.

use super::walk_proofs::Verdict;
use super::walk_proofs_slot_rest_tests::{rest, Sink, JS};
use super::walk_proofs_slot_tests::assert_refused;
use super::walk_proofs_slot_unit_tests::{js, proved, refused, verdict, Ask};
use crate::languages::Language;

fn unknown(verdict: Verdict) {
    assert!(matches!(verdict, Verdict::Unknown(_)), "{verdict:?}");
}

// ---- 1. Go method expressions ------------------------------------------------------------------

const GO: &str = "package main\n\ntype A struct{}\n\nfunc (a *A) Run(c string) {\n\tsink(c)\n}\n\ntype G[T any] struct{}\n\nfunc (g G[T]) Run(c string) {\n\tsink(c)\n}\n\nfunc main() {\n\tt := acquire()\n\tvar a A\n\tCALL\n}\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";

fn go_run(call: &str, leaf: (&'static str, usize, usize)) -> Verdict {
    let src = GO.replace("CALL", call);
    verdict(
        Language::Go,
        "go",
        &src,
        &Ask {
            site: call,
            actual: ("t,", 0, 1),
            slot: 0,
            leaf,
        },
    )
}

#[test]
fn go_method_expression_with_the_receiver_first_is_refused() {
    let leaf = ("Run(c", 4, 1);
    for call in [
        "(*A).Run(t, \"fixed\")",
        "A.Run(t, \"fixed\")",
        "(*A).Run(t, \"fixed\"\n)",
    ] {
        refused(go_run(call, leaf));
    }
    // Generic receiver type (the second `Run(c` is the generic type's method).
    let src = GO.replace("CALL", "G[int].Run(t, \"fixed\")");
    refused(verdict(
        Language::Go,
        "go",
        &src,
        &Ask {
            site: "G[int].Run(t, \"fixed\")",
            actual: ("t,", 0, 1),
            slot: 0,
            leaf: ("G[T]) Run(c", 10, 1),
        },
    ));
}

#[test]
fn go_ordinary_bound_method_call_stays_proved() {
    let src = GO.replace("CALL", "a.Run(t)");
    proved(verdict(
        Language::Go,
        "go",
        &src,
        &Ask {
            site: "a.Run(t)",
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: ("Run(c", 4, 1),
        },
    ));
}

// ---- 2. JS adapters through a static string key --------------------------------------------------

#[test]
fn bracketed_call_apply_bind_are_refused_like_the_dot_spelling() {
    for call in [
        "run[\"call\"](t, \"x\")",
        "run['apply'](t, \"x\")",
        "run[\"bind\"](t, \"x\")",
        "run[`call`](t, \"x\")",
    ] {
        let src = js("a", call, "");
        refused(verdict(
            Language::JavaScript,
            "js",
            &src,
            &Ask {
                site: call,
                actual: ("t, ", 0, 1),
                slot: 0,
                leaf: ("run(a", 4, 1),
            },
        ));
    }
    // Controls: an unrelated static key and the plain call are proved.
    for call in ["run[\"other\"](t, \"x\")", "run(t, \"x\")"] {
        let src = js("a", call, "");
        proved(verdict(
            Language::JavaScript,
            "js",
            &src,
            &Ask {
                site: call,
                actual: ("t, ", 0, 1),
                slot: 0,
                leaf: ("run(a", 4, 1),
            },
        ));
    }
}

// ---- 3. destructure key certificate -------------------------------------------------------------

fn ts(formal: &str, call: &str) -> String {
    format!("function run({formal}: any) {{\n  observe(cmd);\n}}\nfunction main() {{\n  const t = acquire();\n  {call};\n}}\n")
}

fn destructure(formal: &str, call: &str, actual: (&str, usize)) -> Verdict {
    let src = ts(formal, call);
    verdict(
        Language::TypeScript,
        "ts",
        &src,
        &Ask {
            site: call,
            actual: (actual.0, actual.1, 1),
            slot: 0,
            leaf: ("cmd}", 0, 3),
        },
    )
}

#[test]
fn a_later_key_that_is_not_plain_is_refused() {
    for call in [
        "run({cmd: t, \"\\x63md\": \"fixed\"})",
        "run({cmd: t, c\\u006dd: \"fixed\"})",
        "run({cmd: t, 1: \"fixed\"})",
    ] {
        refused(destructure("{cmd}", call, ("cmd: t", 5)));
    }
    // Controls: plain later keys, and an unplain key BEFORE the winner, stay proved.
    for call in [
        "run({cmd: t, other: \"x\"})",
        "run({cmd: t, \"other\": \"x\"})",
        "run({\"\\x63md\": 1, cmd: t})",
    ] {
        proved(destructure("{cmd}", call, ("cmd: t", 5)));
    }
}

#[test]
fn a_proto_key_is_never_a_witness() {
    refused(destructure(
        "{__proto__: cmd}",
        "run({__proto__: t})",
        ("__proto__: t", 11),
    ));
    refused(destructure(
        "{\"__proto__\": cmd}",
        "run({\"__proto__\": t})",
        ("\"__proto__\": t", 13),
    ));
}

// ---- 4. containment: only a value-producing child ------------------------------------------------

#[test]
fn a_destructure_value_that_only_contains_the_actual_is_unknown() {
    for (call, needle, delta) in [
        ("run({cmd: (t, \"fixed\")})", "(t,", 1),
        ("run({cmd: c ? t : \"fixed\"})", "t :", 0),
        ("run({cmd: c && t})", "t}", 0),
        ("run({cmd: c || t})", "t}", 0),
        ("run({cmd: c ?? t})", "t}", 0),
        ("run({cmd: void t})", "t}", 0),
    ] {
        unknown(destructure("{cmd}", call, (needle, delta)));
    }
    for (call, needle, delta) in [
        ("run({cmd: t})", "cmd: t", 5),
        ("run({cmd: (t)})", "(t)", 1),
        ("run({cmd: t as string})", "cmd: t", 5),
        ("run({cmd: t!})", "cmd: t", 5),
        ("run({cmd: <string>t})", "t}", 0),
    ] {
        proved(destructure("{cmd}", call, (needle, delta)));
    }
}

#[test]
fn a_spread_element_that_only_contains_the_actual_is_unknown() {
    for (call, needle, delta) in [
        ("run(...[void t])", "t]", 0),
        ("run(...[(t, \"fixed\")])", "t,", 0),
        ("run(...[c ? t : 1])", "t :", 0),
        ("run(...[c && t])", "t]", 0),
    ] {
        let src = js("a", call, "");
        unknown(verdict(
            Language::TypeScript,
            "ts",
            &src,
            &Ask {
                site: call,
                actual: (needle, delta, 1),
                slot: 0,
                leaf: ("run(a", 4, 1),
            },
        ));
    }
    for (call, needle, delta) in [
        ("run(...[t])", "t]", 0),
        ("run(...[(t)])", "t)", 0),
        ("run(...[t as string])", "t as", 0),
    ] {
        let src = js("a", call, "");
        proved(verdict(
            Language::TypeScript,
            "ts",
            &src,
            &Ask {
                site: call,
                actual: (needle, delta, 1),
                slot: 0,
                leaf: ("run(a", 4, 1),
            },
        ));
    }
}

// ---- 5. tagged templates ------------------------------------------------------------------------

#[test]
fn a_tagged_template_site_is_refused() {
    let call = "run`${t}`";
    let src = js("a", call, "");
    refused(verdict(
        Language::JavaScript,
        "js",
        &src,
        &Ask {
            site: call,
            actual: ("t}`", 0, 1),
            slot: 0,
            leaf: ("run(a", 4, 1),
        },
    ));
}

// ---- 6. TS/TSX instantiation expression in a dense spread prefix ---------------------------------

#[test]
fn an_instantiation_wrapped_dense_spread_prefix_proves_the_fixed_slot() {
    for (language, ext) in [(Language::TypeScript, "ts"), (Language::Tsx, "tsx")] {
        let call = "run(...([0] as G)<number>, t)";
        let src = format!("function run(a, b) {{\n  observe(a);\n  observe(b);\n}}\nfunction main(xs) {{\n  const t = acquire();\n  {call};\n}}\n");
        proved(verdict(
            language,
            ext,
            &src,
            &Ask {
                site: call,
                actual: ("t)", 0, 1),
                slot: 1,
                leaf: ("a, b", 3, 1),
            },
        ));
        // Control: the slot the prefix occupies is not the formal that `t` is bound to.
        refused(verdict(
            language,
            ext,
            &src,
            &Ask {
                site: call,
                actual: ("t)", 0, 1),
                slot: 1,
                leaf: ("run(a", 4, 1),
            },
        ));
    }
}

// ---- 7. Python constructor call (L-iv-ctor) -------------------------------------------------------

#[test]
fn a_python_constructor_call_into_init_is_unknown() {
    let src = "class C:\n    def __init__(self, p):\n        sink(p)\n\n\ndef main():\n    t = acquire()\n    C(t)\n";
    unknown(verdict(
        Language::Python,
        "py",
        src,
        &Ask {
            site: "C(t)",
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: ("p)", 0, 1),
        },
    ));
}

// ---- L-iv-fence-whole-read -------------------------------------------------------------------------

/// Known limit, pinned: `sh(t)` flows `t` to `exec` through `p.join(' ')`, and the element
/// fence cuts every whole-array read (`join`, a bare `xs`, `for..of`, `.at`, `.map`, a computed
/// index). True flow lost under iv, material to default promotion.
#[test]
fn l_iv_fence_whole_read_is_cut_today() {
    let (case, root, sink) = rest(
        JS,
        ("...p", "exec(p.join(' '));", "run(t)"),
        ("p)", 0, 1),
        Sink::Use("exec(p.join", 5, "p.join"),
    );
    assert_refused("L-iv-fence-whole-read", &case, root, sink);
}
