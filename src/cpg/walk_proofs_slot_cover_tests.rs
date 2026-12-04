//! Coverage tests for the guards of rule (iv) (the slot proof, its destructure certificate, the
//! spread positions, the Python binding and the element fence) that the fixture and unit tests
//! leave unreached. Every refusal has a control that proves with the guarded input made
//! ordinary; certificates that the producer never draws are built on synthetic nodes cloned from
//! a real Def or Use, so only the bytes differ.

use petgraph::graph::NodeIndex;

use super::trace_proofs::Rule;
use super::walk_proofs::{self, SiteCert, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::walk_proofs_slot_rest_tests::{rest, Sink, JS};
use super::walk_proofs_slot_tests::{at, ensure_edge, files_case, run, run_fenced, var, var_span};
use super::walk_proofs_slot_unit_tests::{go, js, proved, refused, verdict, Ask};
use super::{CpgNode, LossReason, Relation, VarAccess, VarAccess::Def, VarAccess::Use};
use crate::languages::Language;

fn unknown(verdict: Verdict, family: &str) {
    assert!(
        matches!(verdict, Verdict::Unknown(f) if f == family),
        "expected Unknown({family}), got {verdict:?}"
    );
}

/// A new variable node that copies `like` and takes `span` and `access`.
fn clone_var(
    case: &mut Case,
    like: NodeIndex,
    span: (usize, usize),
    access: VarAccess,
) -> NodeIndex {
    let mut node = case.cpg.node(like).clone();
    let CpgNode::Variable {
        start_byte,
        end_byte,
        access: kind,
        ..
    } = &mut node
    else {
        panic!("not a variable");
    };
    (*start_byte, *end_byte, *kind) = (span.0, span.1, access);
    case.cpg.graph.add_node(node)
}

fn span_of(src: &str, needle: &str, delta: usize, len: usize) -> (usize, usize) {
    let start = at(src, needle, delta);
    (start, start + len)
}

/// The certificate for the call `site` of `src` (file `a.<ext>`) from the `t = acquire` Def.
fn cert(case: &Case, file: &str, src: &str, site: &str, to: NodeIndex) -> SiteCert {
    let caller = var(&case.cpg, file, at(src, "t = acquire", 0), Def);
    let start = at(src, site, 0);
    let arg = start + site.find('(').unwrap() + 1;
    SiteCert {
        file: file.to_owned(),
        caller: case.cpg.node_file_fn(caller).unwrap(),
        site: (start, start + site.len()),
        actual: (arg, arg + 1),
        slot: 0,
        target: case.cpg.node_file_fn(to).unwrap(),
        family: "ordinary_actual",
    }
}

// ---- slot.rs: Unknown answers ----------------------------------------------------------------

const RUN: &str = "function run(a) {\n  const z = 1;\n  observe(a);\n}\nfunction main() {\n  const t = acquire();\n  run(t);\n}\n";

#[test]
fn a_destination_that_is_no_variable_is_unknown() {
    let case = files_case(Language::JavaScript, "js", &[("a", RUN)]);
    let to = case
        .cpg
        .graph
        .node_indices()
        .find(|&id| !matches!(case.cpg.node(id), CpgNode::Variable { .. }))
        .unwrap();
    let from = var(&case.cpg, "a.js", at(RUN, "t = acquire", 0), Def);
    let mut cert = cert(&case, "a.js", RUN, "run(t)", from);
    cert.target = case.cpg.node_file_fn(from).unwrap();
    unknown(
        walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, to),
        "not_variable",
    );
}

#[test]
fn a_certificate_for_an_unparsed_file_is_unknown() {
    let case = files_case(Language::JavaScript, "js", &[("a", RUN)]);
    let to = var_span(&case.cpg, "a.js", span_of(RUN, "run(a", 4, 1), Def);
    let mut missing = cert(&case, "a.js", RUN, "run(t)", to);
    missing.file = "gone.js".into();
    unknown(
        walk_proofs::prove_slot(&case.cpg, &case.view(), &missing, to),
        "no_source",
    );
    // Control: the same certificate for the real file is proved.
    let ok = cert(&case, "a.js", RUN, "run(t)", to);
    proved(walk_proofs::prove_slot(&case.cpg, &case.view(), &ok, to));
}

#[test]
fn a_slot_past_the_arguments_is_unknown() {
    let case = files_case(Language::JavaScript, "js", &[("a", RUN)]);
    let to = var_span(&case.cpg, "a.js", span_of(RUN, "run(a", 4, 1), Def);
    let mut bad = cert(&case, "a.js", RUN, "run(t)", to);
    bad.slot = 5;
    unknown(
        walk_proofs::prove_slot(&case.cpg, &case.view(), &bad, to),
        "slot_unbound",
    );
}

#[test]
fn a_destination_that_is_no_formal_is_unknown() {
    let case = files_case(Language::JavaScript, "js", &[("a", RUN)]);
    let local = var_span(&case.cpg, "a.js", span_of(RUN, "z = 1", 0, 1), Def);
    let formal = var_span(&case.cpg, "a.js", span_of(RUN, "run(a", 4, 1), Def);
    let cert = cert(&case, "a.js", RUN, "run(t)", formal);
    unknown(
        walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, local),
        "no_formal_list",
    );
    proved(walk_proofs::prove_slot(
        &case.cpg,
        &case.view(),
        &cert,
        formal,
    ));
}

#[test]
fn a_call_across_languages_is_unknown() {
    let py = "def run(a):\n    sink(a)\n";
    let mut files =
        super::object_literal_arg_tests::parse_files(Language::JavaScript, &[("a", RUN)], "js");
    files.extend(super::object_literal_arg_tests::parse_files(
        Language::Python,
        &[("b", py)],
        "py",
    ));
    let cpg = super::CodePropertyGraph::build(&files);
    let case = Case { files, cpg };
    let to = var_span(&case.cpg, "b.py", span_of(py, "run(a", 4, 1), Def);
    let mut mixed = cert(&case, "a.js", RUN, "run(t)", to);
    mixed.target = case.cpg.node_file_fn(to).unwrap();
    unknown(
        walk_proofs::prove_slot(&case.cpg, &case.view(), &mixed, to),
        "cross_language",
    );
}

// ---- slot.rs: JS ------------------------------------------------------------------------------

const A: (&str, usize, usize) = ("run(a", 4, 1);

#[test]
fn an_opaque_spread_at_the_slot_is_refused() {
    let src = js("a, b", "run(...xs)", "");
    let ask = |slot| Ask {
        site: "run(...xs)",
        actual: ("...xs)", 3, 2),
        slot,
        leaf: A,
    };
    refused(verdict(Language::JavaScript, "js", &src, &ask(0)));
    // Control: the same formal fed by a plain argument.
    let plain = js("a, b", "run(t)", "");
    proved(verdict(
        Language::JavaScript,
        "js",
        &plain,
        &Ask {
            site: "run(t)",
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: A,
        },
    ));
}

#[test]
fn a_spread_inside_a_spread_array_gives_no_prefix() {
    let src = js("a, b", "run(...[...xs], t)", "");
    let ask = Ask {
        site: "run(...[...xs], t)",
        actual: ("t)", 0, 1),
        slot: 1,
        leaf: A,
    };
    refused(verdict(Language::JavaScript, "js", &src, &ask));
}

#[test]
fn an_array_pattern_or_rest_pattern_formal_is_refused() {
    for formals in ["[a, b]", "...[a, b]"] {
        let src = format!(
            "function run({formals}) {{\n  const z = 1;\n  observe(a);\n}}\nfunction main() {{\n  const t = acquire();\n  run(t);\n}}\n"
        );
        let mut case = files_case(Language::JavaScript, "js", &[("a", &src)]);
        let local = var_span(&case.cpg, "a.js", span_of(&src, "z = 1", 0, 1), Def);
        let leaf = clone_var(&mut case, local, span_of(&src, "[a", 1, 1), Def);
        let cert = cert(&case, "a.js", &src, "run(t)", leaf);
        let got = walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, leaf);
        assert!(
            matches!(
                got,
                Verdict::Refused(LossReason::UnprovenSlot, "destructured_formal")
            ),
            "{formals}: {got:?}"
        );
    }
}

// ---- slot.rs: Go ------------------------------------------------------------------------------

#[test]
fn go_pointer_receiver_method_call_is_proved() {
    let src = "package main\n\ntype A struct{}\n\nfunc (a *A) Run(c string) {\n\tsink(c)\n}\n\nfunc main() {\n\tt := acquire()\n\tvar a A\n\ta.Run(t)\n}\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";
    let ask = |site, slot, leaf| Ask {
        site,
        actual: ("t)", 0, 1),
        slot,
        leaf,
    };
    proved(verdict(
        Language::Go,
        "go",
        src,
        &ask("a.Run(t)", 0, ("Run(c", 4, 1)),
    ));
    // The same method expression through its pointer type puts the receiver first: refused.
    let expr = src.replace("a.Run(t)", "(*A).Run(&a, t)");
    refused(verdict(
        Language::Go,
        "go",
        &expr,
        &ask("(*A).Run(&a, t)", 1, ("Run(c", 4, 1)),
    ));
}

#[test]
fn go_argument_after_the_formal_ordinal_is_refused() {
    let src = go("Vari(\"x\", t)");
    let ask = |slot| Ask {
        site: "Vari(\"x\", t)",
        actual: ("t)", 0, 1),
        slot,
        leaf: ("Vari(a", 5, 1),
    };
    refused(verdict(Language::Go, "go", &src, &ask(1)));
    let first = go("Vari(t, \"x\")");
    proved(verdict(
        Language::Go,
        "go",
        &first,
        &Ask {
            site: "Vari(t, \"x\")",
            actual: ("t, ", 0, 1),
            slot: 0,
            leaf: ("Vari(a", 5, 1),
        },
    ));
}

// ---- destructure.rs ---------------------------------------------------------------------------

fn pattern(formal: &str, call: &str, extra: &str) -> String {
    format!("{extra}function run({formal}: any) {{\n  observe(cmd);\n  observe(c);\n}}\nfunction main() {{\n  const t = acquire();\n  {call};\n}}\n")
}

fn destructure(
    src: &str,
    site: &str,
    leaf: (&str, usize, usize),
    actual: (&str, usize, usize),
) -> Verdict {
    verdict(
        Language::TypeScript,
        "ts",
        src,
        &Ask {
            site,
            actual,
            slot: 0,
            leaf,
        },
    )
}

const T_ACTUAL: (&str, usize, usize) = ("cmd: t", 5, 1);

#[test]
fn a_leaf_after_other_pattern_members_takes_its_own_key() {
    // A defaulted, a renamed and a shorthand member precede the leaf: each is passed over.
    for (formal, leaf) in [
        ("{a = 'x', cmd}", ("cmd}", 0, 3)),
        ("{a: x, cmd}", ("cmd}", 0, 3)),
        ("{a, cmd}", ("cmd}", 0, 3)),
        ("{cmd: c = 'x'}", ("c = 'x'", 0, 1)),
    ] {
        let src = pattern(formal, "run({cmd: t})", "");
        let got = destructure(&src, "run({cmd: t})", leaf, T_ACTUAL);
        assert!(
            matches!(&got, Verdict::Proved(cert) if cert.family == "destructure_literal_key"),
            "{formal}: {got:?}"
        );
    }
}

#[test]
fn a_leaf_that_is_no_pattern_member_is_refused() {
    let src = pattern("{cmd}", "run({cmd: t})", "");
    let mut case = files_case(Language::TypeScript, "ts", &[("a", &src)]);
    let real = var_span(&case.cpg, "a.ts", span_of(&src, "{cmd}", 1, 3), Def);
    let inner = clone_var(&mut case, real, span_of(&src, "{cmd}", 1, 2), Def);
    let cert = cert(&case, "a.ts", &src, "run({cmd: t})", real);
    let cert = SiteCert {
        actual: span_of(&src, "cmd: t", 5, 1),
        ..cert
    };
    let got = walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, inner);
    assert!(
        matches!(
            got,
            Verdict::Refused(LossReason::UnprovenSlot, "destructure_leaf_unbound")
        ),
        "{got:?}"
    );
    // Control: the real leaf is proved.
    assert!(matches!(
        walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, real),
        Verdict::Proved(_)
    ));
}

#[test]
fn a_literal_method_or_comment_member_is_read_by_key() {
    // A method named `cmd` wins the key, but the reached `t` is not its value: refused.
    let method = pattern("{cmd}", "run({cmd() {}, other: t})", "");
    refused(destructure(
        &method,
        "run({cmd() {}, other: t})",
        ("{cmd}", 1, 3),
        ("other: t", 7, 1),
    ));
    // Control: a comment member beside the key changes nothing.
    let comment = pattern("{cmd}", "run({cmd: t, /* note */})", "");
    proved(destructure(
        &comment,
        "run({cmd: t, /* note */})",
        ("{cmd}", 1, 3),
        T_ACTUAL,
    ));
}

#[test]
fn a_shorthand_literal_member_with_another_name_is_passed_over() {
    let src = pattern("{cmd}", "run({other, cmd: t})", "const other = 1;\n");
    proved(destructure(
        &src,
        "run({other, cmd: t})",
        ("{cmd}", 1, 3),
        T_ACTUAL,
    ));
}

#[test]
fn undefined_into_a_defaulted_member_takes_the_initializer() {
    let src = pattern("{cmd = 'x'}", "run({cmd: undefined})", "");
    refused(destructure(
        &src,
        "run({cmd: undefined})",
        ("{cmd = 'x'}", 1, 3),
        ("undefined", 0, 9),
    ));
    let defined = pattern("{cmd = 'x'}", "run({cmd: t})", "");
    proved(destructure(
        &defined,
        "run({cmd: t})",
        ("{cmd = 'x'}", 1, 3),
        T_ACTUAL,
    ));
}

// ---- python_binding.rs ------------------------------------------------------------------------

fn pyc(params: &str, body: &str) -> String {
    format!("class C:\n    def run(self, a):\n        sink(a)\n\n\ndef main({params}):\n    t = acquire()\n    {body}\n")
}

fn py(src: &str, site: &str) -> Verdict {
    verdict(
        Language::Python,
        "py",
        src,
        &Ask {
            site,
            actual: ("t)", 0, 1),
            slot: 0,
            leaf: ("run(self, a", 10, 1),
        },
    )
}

#[test]
fn a_python_receiver_is_an_instance_only_when_proved() {
    let site = "c.run(t)";
    // A local bound once to the constructor, a formal annotated with the class, a constructor
    // call as the receiver.
    proved(py(&pyc("flag", "c = C()\n    c.run(t)"), site));
    proved(py(&pyc("c: C, flag", "c.run(t)"), site));
    proved(py(&pyc("flag", "C().run(t)"), "C().run(t)"));
    // A conditional write, another class, an attribute receiver and a rebound class name prove
    // nothing about the receiver.
    refused(py(
        &pyc("flag", "if flag:\n        c = C()\n    c.run(t)"),
        site,
    ));
    refused(py(&pyc("flag", "c: C\n    c.run(t)"), site));
    refused(py(&pyc("flag", "D().run(t)"), "D().run(t)"));
    refused(py(&pyc("flag", "flag.x.run(t)"), "flag.x.run(t)"));
    refused(py(&pyc("flag", "C = flag\n    C().run(t)"), "C().run(t)"));
}

#[test]
fn a_python_instance_method_without_a_positional_first_formal_is_refused() {
    let src = "class C:\n    def run(*args):\n        sink(args)\n\n\ndef main():\n    t = acquire()\n    c = C()\n    c.run(t)\n";
    let ask = |leaf| Ask {
        site: "c.run(t)",
        actual: ("t)", 0, 1),
        slot: 0,
        leaf,
    };
    refused(verdict(Language::Python, "py", src, &ask(("*args", 1, 4))));
    // Control: a positional receiver formal is proved.
    let ok = src
        .replace("*args", "self, a")
        .replace("sink(args)", "sink(a)");
    proved(verdict(
        Language::Python,
        "py",
        &ok,
        &ask(("self, a", 6, 1)),
    ));
}

#[test]
fn a_module_function_with_a_self_first_formal_binds_plainly() {
    let src = "def run(self, a):\n    sink(a)\n\n\ndef main():\n    t = acquire()\n    run(1, t)\n";
    let ask = Ask {
        site: "run(1, t)",
        actual: ("t)", 0, 1),
        slot: 1,
        leaf: ("run(self, a", 10, 1),
    };
    proved(verdict(Language::Python, "py", src, &ask));
}

#[test]
fn a_python_descriptor_decorator_is_rebound_by_an_enclosing_formal() {
    let src = |formal: &str| {
        format!("def outer({formal}):\n    class C:\n        @staticmethod\n        def run(a):\n            sink(a)\n\n    t = acquire()\n    C.run(t)\n")
    };
    let ask = Ask {
        site: "C.run(t)",
        actual: ("t)", 0, 1),
        slot: 0,
        leaf: ("run(a", 4, 1),
    };
    proved(verdict(Language::Python, "py", &src("k"), &ask));
    refused(verdict(Language::Python, "py", &src("staticmethod"), &ask));
}

#[test]
fn a_python_later_spread_of_none_aborts_the_call() {
    let src = |call: &str| {
        format!("def run(a, b):\n    sink(a)\n\n\ndef main(xs):\n    t = acquire()\n    {call}\n")
    };
    let ask = |site| Ask {
        site,
        actual: ("t,", 0, 1),
        slot: 0,
        leaf: ("run(a", 4, 1),
    };
    proved(verdict(
        Language::Python,
        "py",
        &src("run(t, *xs)"),
        &ask("run(t, *xs)"),
    ));
    refused(verdict(
        Language::Python,
        "py",
        &src("run(t, *None)"),
        &ask("run(t, *None)"),
    ));
}

// ---- trace_proofs.rs / fence.rs ---------------------------------------------------------------

#[test]
fn a_proved_version_hop_crosses_under_rule_v() {
    let src = "function run(a) {\n  observe(a);\n}\nfunction main() {\n  const t = acquire();\n  run(t);\n}\n";
    let case = files_case(Language::JavaScript, "js", &[("a", src)]);
    let root = var(&case.cpg, "a.js", at(src, "t = acquire", 0), Def);
    let sink = var(&case.cpg, "a.js", at(src, "observe(a", 8), Use);
    let reached = |rule| {
        let trace = case.walk(rule, root);
        trace
            .frontier_by_root
            .get(&root)
            .is_some_and(|f| f.contains(&sink))
    };
    assert!(reached(None), "OFF precondition");
    assert!(
        reached(Some("v")),
        "an Exact incoming edge proves the version"
    );
}

#[test]
fn an_unknown_element_index_passes_under_iv_and_is_cut_under_iv_plus_unknown() {
    // `run('x', ...xs, t)` puts `t` in the rest, at an unknown index; `r[0]` cannot be judged.
    let (case, root, sink) = rest(
        JS,
        (
            "a, ...r",
            "const v = r[0]; observe(v);",
            "run('x', ...xs, t)",
        ),
        ("r)", 0, 1),
        Sink::Use("observe(v", 8, "v"),
    );
    let got = run_fenced(&case, root, sink);
    assert!(
        got.off && got.on,
        "iv,fence passes an Unknown fence: {got:?}"
    );
    assert!(!got.strict, "iv,fence+unknown cuts it: {got:?}");
    // Without the fence token no local cut exists: both `iv` arms pass.
    let got = run(&case, root, sink);
    assert!(got.off && got.on && got.strict, "{got:?}");
}

/// `run(...r)` entered by `run('x', t)`; the Def of `r`, the actual `t`, and a Use of `r`.
fn fence_case(body: &str) -> (Case, String, NodeIndex, NodeIndex) {
    let src = format!(
        "function run(...r) {{\n  {body}\n}}\nfunction main(xs) {{\n  const t = acquire();\n  run(t);\n}}\n"
    );
    let mut case = files_case(Language::JavaScript, "js", &[("a", &src)]);
    let from = var(&case.cpg, "a.js", at(&src, "run(t", 4), Use);
    let def = var_span(&case.cpg, "a.js", span_of(&src, "...r", 3, 1), Def);
    ensure_edge(&mut case.cpg, from, def);
    (case, src, from, def)
}

#[test]
fn the_fence_does_not_apply_to_a_hop_it_cannot_place() {
    let (case, src, from, def) =
        fence_case("observe(r[0]);\n  const other = 1;\n  observe(other);");
    let view = case.view();
    let incoming = (from, Relation::CallDescent);
    let fence =
        |incoming, node, next| walk_proofs::element_fence(&case.cpg, &view, incoming, node, next);
    let read = var_span(&case.cpg, "a.js", span_of(&src, "observe(r", 8, 1), Use);
    // Control: the entering hop is a site, and `r[0]` for element 0 is a witness (no cut).
    assert!(fence(incoming, def, read).is_none());
    // Not entered by a call descent.
    assert!(fence((from, Relation::DataFlow), def, read).is_none());
    // The entering hop has no site: the Use is not an actual of any call.
    let other = var_span(&case.cpg, "a.js", span_of(&src, "observe(other", 8, 5), Use);
    assert!(fence((other, Relation::CallDescent), def, read).is_none());
    // A hop that is not Def -> Use.
    let call = case
        .cpg
        .graph
        .node_indices()
        .find(|&id| !matches!(case.cpg.node(id), CpgNode::Variable { .. }))
        .unwrap();
    assert!(fence(incoming, call, read).is_none());
    // A Use in another function.
    let outside = var(&case.cpg, "a.js", at(&src, "run(t", 4), Use);
    assert!(fence(incoming, def, outside).is_none());
    // A Use whose bytes spell no `r`: the array cannot be found.
    let got = fence(incoming, def, other).unwrap();
    assert!(
        matches!(got, Verdict::Unknown("element_use_unbound")),
        "{got:?}"
    );
}

#[test]
fn a_python_tuple_pattern_formal_is_refused() {
    let src = "def run(a, (b, c)):\n    x = 1\n    sink(b)\n\n\ndef main():\n    t = acquire()\n    run(1, t)\n";
    let mut case = files_case(Language::Python, "py", &[("a", src)]);
    let local = var_span(&case.cpg, "a.py", span_of(src, "x = 1", 0, 1), Def);
    let leaf = clone_var(&mut case, local, span_of(src, "(b, c)", 1, 1), Def);
    let mut cert = cert(&case, "a.py", src, "run(1, t)", leaf);
    cert.slot = 1;
    cert.actual = span_of(src, "1, t)", 3, 1);
    let got = walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, leaf);
    assert!(
        matches!(
            got,
            Verdict::Refused(LossReason::UnprovenSlot, "destructured_formal")
        ),
        "{got:?}"
    );
}
