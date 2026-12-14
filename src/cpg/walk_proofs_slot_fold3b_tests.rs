//! Rule (iv), PR 3 fold 3: the stderr tripwires for the refusal families deferred to issue 1026
//! (`walk_proofs/tripwire.rs`). The wiring tests drive `prove_slot` with a real refusing shape and
//! read the process-wide set; the set is shared by every test of the process, so no test asserts
//! that a kind is ABSENT from it (the unmapped families are pinned through `kind_for`).

use std::collections::BTreeSet;
use std::sync::Mutex;

use super::walk_proofs::tripwire::{kind_for, message, note_once_per_kind, seen, ISSUE};
use super::walk_proofs::Verdict;
use super::walk_proofs_slot_unit_tests::{js, refused, verdict, Ask};
use crate::languages::Language;

const MAPPED: [&str; 5] = [
    "non_builtin_decorator",
    "callee_shape",
    "go_method_expression",
    "later_spread_aborts",
    "destructure_proto_key",
];

#[test]
fn every_mapped_family_names_its_own_kind() {
    for family in MAPPED {
        assert_eq!(kind_for(family), Some(family), "{family}");
    }
}

#[test]
fn unmapped_families_have_no_tripwire() {
    for family in [
        "opaque_spread",
        "wrong_formal_ordinal",
        "keyword",
        "initializer_instead_of_actual",
        "call_apply_bind_adapter",
        "element_not_witnessed",
        "plain_positional",
        "rest_membership_spread",
        "go_method_call",
        "unknown_prefix",
        "",
    ] {
        assert_eq!(kind_for(family), None, "{family}");
    }
}

#[test]
fn the_message_is_one_line_naming_the_kind_and_the_issue() {
    assert_eq!(ISSUE, "https://github.com/shoedog/prism/issues/1026");
    for kind in MAPPED {
        let line = message(kind);
        assert!(line.contains(kind), "{line}");
        assert!(line.contains(ISSUE), "{line}");
        assert!(!line.contains('\n') && !line.is_empty(), "{line:?}");
    }
}

#[test]
fn a_kind_is_written_once_per_set() {
    let set = Mutex::new(BTreeSet::new());
    let written = Mutex::new(Vec::new());
    let note = |kind: &str| {
        note_once_per_kind(&set, kind, |line| {
            written.lock().unwrap().push(line.to_owned())
        })
    };
    assert!(note("callee_shape"));
    assert!(!note("callee_shape"));
    assert!(note("later_spread_aborts"));
    assert!(!note("later_spread_aborts"));
    assert!(!note("callee_shape"));
    let written = written.into_inner().unwrap();
    assert_eq!(written.len(), 2, "{written:?}");
    assert!(written[0].contains("callee_shape"), "{written:?}");
    assert!(written[1].contains("later_spread_aborts"), "{written:?}");
    assert!(set.lock().unwrap().contains("callee_shape"));
}

#[test]
fn a_set_that_already_holds_a_kind_writes_nothing() {
    let set = Mutex::new(BTreeSet::from(["callee_shape".to_owned()]));
    let mut wrote = false;
    assert!(!note_once_per_kind(&set, "callee_shape", |_| wrote = true));
    assert!(!wrote);
    // Another kind is still new to the set.
    assert!(note_once_per_kind(&set, "later_spread_aborts", |_| wrote = true));
    assert!(wrote);
}

fn assert_refused_as(verdict: Verdict, family: &str) {
    refused(verdict.clone());
    assert!(
        matches!(&verdict, Verdict::Refused(_, got) if *got == family),
        "{verdict:?}"
    );
}

#[test]
fn a_python_non_builtin_decorator_trips_its_wire() {
    let src = "import os\n\ndef deco(fn):\n    return fn\n\n@deco\ndef run(x):\n    os.system(x)\n\n\ndef main():\n    t = acquire()\n    run(t)\n";
    assert_refused_as(
        verdict(
            Language::Python,
            "py",
            src,
            &Ask {
                site: "run(t)",
                actual: ("t)", 0, 1),
                slot: 0,
                leaf: ("run(x)", 4, 1),
            },
        ),
        "non_builtin_decorator",
    );
    assert!(seen("non_builtin_decorator"));
}

#[test]
fn a_js_computed_callee_trips_its_wire() {
    let call = "(0, run)(t)";
    assert_refused_as(
        verdict(
            Language::JavaScript,
            "js",
            &js("a", call, ""),
            &Ask {
                site: call,
                actual: ("t)", 0, 1),
                slot: 0,
                leaf: ("run(a", 4, 1),
            },
        ),
        "callee_shape",
    );
    assert!(seen("callee_shape"));
}

#[test]
fn a_go_method_expression_trips_its_wire() {
    let src = "package main\n\ntype A struct{}\n\nfunc (a *A) Run(c string, d string) {\n\tsink(c)\n}\n\nfunc main() {\n\tt := acquire()\n\tA.Run(t, \"x\")\n}\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";
    assert_refused_as(
        verdict(
            Language::Go,
            "go",
            src,
            &Ask {
                site: "A.Run(t, \"x\")",
                actual: ("t,", 0, 1),
                slot: 0,
                leaf: ("Run(c", 4, 1),
            },
        ),
        "go_method_expression",
    );
    assert!(seen("go_method_expression"));
}

#[test]
fn a_later_spread_that_aborts_trips_its_wire() {
    let call = "run(t, ...null)";
    assert_refused_as(
        verdict(
            Language::JavaScript,
            "js",
            &js("a", call, ""),
            &Ask {
                site: call,
                actual: ("t,", 0, 1),
                slot: 0,
                leaf: ("run(a", 4, 1),
            },
        ),
        "later_spread_aborts",
    );
    assert!(seen("later_spread_aborts"));
}

#[test]
fn a_proto_key_into_a_destructured_formal_trips_its_wire() {
    let call = "handler({__proto__: t})";
    let src = format!("function handler({{__proto__: cmd}}: any) {{\n  observe(cmd);\n}}\nfunction main() {{\n  const t = acquire();\n  {call};\n}}\n");
    assert_refused_as(
        verdict(
            Language::TypeScript,
            "ts",
            &src,
            &Ask {
                site: call,
                actual: ("t})", 0, 1),
                slot: 0,
                leaf: ("cmd}", 0, 3),
            },
        ),
        "destructure_proto_key",
    );
    assert!(seen("destructure_proto_key"));
}
