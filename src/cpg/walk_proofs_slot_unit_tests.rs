//! `prove_slot` on synthetic certificates, for the shapes whose crossing the base walk never
//! draws or already refuses (call/apply/bind and Go sites are not listed callers, a call-result
//! or member argument supplies no actual of the destination call, `undefined` carries no taint),
//! plus the switch and compare-mode surface of rule (iv). Each refusal has a control with the
//! same cert shape that is `Proved`.

use std::process::{Command, Output};

use super::trace_proofs::WalkProofs;
use super::walk_proofs::{self, SiteCert, Verdict};
use super::walk_proofs_slot_tests::{
    assert_admitted, assert_refused, at, ensure_edge, files_case, probe, var, var_span,
};
use super::{
    LossReason,
    VarAccess::{Def, Use},
};
use crate::languages::Language;

/// What a synthetic `prove_slot` call is asked: the call `site` (needle), the reached `actual`
/// (needle, delta, length), the argument `slot` and the destination formal `leaf` Def.
pub(super) struct Ask<'a> {
    pub(super) site: &'a str,
    pub(super) actual: (&'a str, usize, usize),
    pub(super) slot: usize,
    pub(super) leaf: (&'a str, usize, usize),
}

pub(super) fn verdict(language: Language, ext: &str, src: &str, ask: &Ask<'_>) -> Verdict {
    let case = files_case(language, ext, &[("a", src)]);
    let file = format!("a.{ext}");
    let span = |(needle, delta, len): (&str, usize, usize)| {
        let start = at(src, needle, delta);
        (start, start + len)
    };
    let caller = ["t = acquire", "t := acquire"]
        .iter()
        .find_map(|needle| src.find(needle))
        .unwrap();
    let caller = var(&case.cpg, &file, caller, Def);
    let to = var_span(&case.cpg, &file, span(ask.leaf), Def);
    let site_start = at(src, ask.site, 0);
    let cert = SiteCert {
        file: file.clone(),
        caller: case.cpg.node_file_fn(caller).unwrap(),
        site: (site_start, site_start + ask.site.len()),
        actual: span(ask.actual),
        slot: ask.slot,
        target: case.cpg.node_file_fn(to).unwrap(),
        family: "ordinary_actual",
    };
    walk_proofs::prove_slot(&case.cpg, &case.view(), &cert, to)
}

pub(super) fn proved(verdict: Verdict) {
    assert!(matches!(verdict, Verdict::Proved(_)), "{verdict:?}");
}

pub(super) fn refused(verdict: Verdict) {
    assert!(
        matches!(verdict, Verdict::Refused(LossReason::UnprovenSlot, _)),
        "{verdict:?}"
    );
}

pub(super) fn js(formals: &str, call: &str, extra: &str) -> String {
    format!("{extra}function run({formals}) {{\n  observe(a);\n}}\nfunction main(xs) {{\n  const t = acquire();\n  {call};\n}}\n")
}

macro_rules! synthetic {
    ($($name:ident: $lang:ident, $ext:literal, $src:expr, $ask:expr => $outcome:ident;)*) => {$(
        #[test]
        fn $name() {
            $outcome(verdict(Language::$lang, $ext, &$src, &$ask));
        }
    )*};
}

const A: (&str, usize, usize) = ("run(a", 4, 1);

synthetic! {
    // A JS default fed `undefined` or `void 0` takes the initializer: no witness.
    undefined_argument_takes_the_default: JavaScript, "js", js("a = 'x'", "run(undefined)", ""),
        Ask { site: "run(undefined)", actual: ("undefined", 0, 9), slot: 0, leaf: A } => refused;
    void_zero_argument_takes_the_default: JavaScript, "js", js("a = 'x'", "run(void 0)", ""),
        Ask { site: "run(void 0)", actual: ("void 0", 0, 6), slot: 0, leaf: A } => refused;
    literal_argument_overrides_the_default: JavaScript, "js", js("a = 'x'", "run(1)", ""),
        Ask { site: "run(1)", actual: ("1)", 0, 1), slot: 0, leaf: A } => proved;
    // Adapters carry their own mapping, even onto the formal the arguments name.
    call_adapter_is_refused_for_the_right_formal: JavaScript, "js", js("a, b", "run.call(null, t)", ""),
        Ask { site: "run.call(null, t)", actual: ("t)", 0, 1), slot: 1, leaf: A } => refused;
    apply_adapter_is_refused_for_the_right_formal: JavaScript, "js", js("a, b", "run.apply(null, [t])", ""),
        Ask { site: "run.apply(null, [t])", actual: ("[t]", 1, 1), slot: 1, leaf: A } => refused;
    bind_adapter_is_refused_for_the_right_formal: JavaScript, "js", js("a, b", "run.bind(null, t)()", ""),
        Ask { site: "run.bind(null, t)", actual: ("t)", 0, 1), slot: 1, leaf: A } => refused;
    plain_call_with_the_same_cert_shape_is_proved: JavaScript, "js", js("a, b", "run(t, 0)", ""),
        Ask { site: "run(t, 0)", actual: ("t, 0", 0, 1), slot: 0, leaf: A } => proved;
}

/// `run({cmd})` shapes of the destructure certificate that the base walk cannot draw.
fn ts(call: &str, extra: &str) -> String {
    format!("{extra}function run({{cmd}}: {{cmd: string}}) {{\n  observe(cmd);\n}}\nfunction main() {{\n  const t = acquire();\n  {call};\n}}\n")
}

const CMD: (&str, usize, usize) = ("{cmd}", 1, 3);

synthetic! {
    literal_actual_is_proved: TypeScript, "ts", ts("run({cmd: t})", ""),
        Ask { site: "run({cmd: t})", actual: ("cmd: t", 5, 1), slot: 0, leaf: CMD } => proved;
    shorthand_property_actual_is_proved: TypeScript, "ts", ts("run({cmd})", "const cmd = acquire();\n"),
        Ask { site: "run({cmd})", actual: ("{cmd})", 1, 3), slot: 0, leaf: CMD } => proved;
    other_key_actual_is_refused: TypeScript, "ts", ts("run({other: t})", ""),
        Ask { site: "run({other: t})", actual: ("other: t", 7, 1), slot: 0, leaf: CMD } => refused;
    member_argument_is_refused: TypeScript, "ts", ts("run(w.inner)", "const w = {inner: {cmd: acquire()}};\n"),
        Ask { site: "run(w.inner)", actual: ("w.inner", 0, 7), slot: 0, leaf: CMD } => refused;
    call_result_argument_is_refused: TypeScript, "ts", ts("run(make(t))", "function make(v: string) { return {cmd: v}; }\n"),
        Ask { site: "run(make(t))", actual: ("t))", 0, 1), slot: 0, leaf: CMD } => refused;
    conditional_argument_is_refused: TypeScript, "ts", ts("run(c ? {cmd: t} : {cmd: 'x'})", "const c = true;\n"),
        Ask { site: "run(c ? {cmd: t} : {cmd: 'x'})", actual: ("cmd: t", 5, 1), slot: 0, leaf: CMD } => refused;
    array_literal_argument_is_refused: TypeScript, "ts", ts("run([t])", ""),
        Ask { site: "run([t])", actual: ("t])", 0, 1), slot: 0, leaf: CMD } => refused;
}

const GO: &str = "package main\n\ntype A struct{}\n\nfunc (a A) Run(c string) {\n\tsink(c)\n}\n\nfunc Vari(a string, xs ...string) {\n\tsink(a)\n\tsink(xs[0])\n}\n\nfunc main() {\n\tt := acquire()\n\tvar a A\n\tCALL\n}\n\nfunc acquire() string { return \"\" }\nfunc sink(string) {}\n";

pub(super) fn go(call: &str) -> String {
    GO.replace("CALL", call)
}

synthetic! {
    go_method_call_offsets_the_receiver_and_is_proved: Go, "go", go("a.Run(t)"),
        Ask { site: "a.Run(t)", actual: ("t)", 0, 1), slot: 0, leaf: ("Run(c", 4, 1) } => proved;
    go_method_expression_is_refused: Go, "go", go("A.Run(a, t)"),
        Ask { site: "A.Run(a, t)", actual: ("t)", 0, 1), slot: 1, leaf: ("Run(c", 4, 1) } => refused;
    go_fixed_prefix_before_a_variadic_tail_is_proved: Go, "go", go("Vari(t, \"x\")"),
        Ask { site: "Vari(t, \"x\")", actual: ("t, \"x\"", 0, 1), slot: 0, leaf: ("Vari(a", 5, 1) } => proved;
    go_variadic_slot_is_refused: Go, "go", go("Vari(\"x\", t)"),
        Ask { site: "Vari(\"x\", t)", actual: ("t)", 0, 1), slot: 1, leaf: ("xs ...", 0, 2) } => refused;
}

const REAL: &str = "PRISM_TAINT_WALK_PROOFS_REAL";
const COMPARE: &str = "PRISM_TAINT_WALK_PROOFS_COMPARE";
const CASE: &str = "PRISM_IWALK_PR3_TEST_CASE";

/// Child-process body: the walk over a `run(a, b)` fixture with `t` bound to formal `a` by the
/// call (`ok`) or to formal `b` by a wrong edge (`wrong`); prints the trace.
#[test]
fn compare_case() {
    let Ok(case) = std::env::var(CASE) else {
        return;
    };
    let (case, root, _) = match case.as_str() {
        "ok" => probe(Language::JavaScript, "js", ("a, b", "run(t, 0)"), 0),
        "wrong" => probe(Language::JavaScript, "js", ("a, b", "run(t, 0)"), 1),
        other => panic!("unknown case {other}"),
    };
    let trace = case.cpg.taint_trace_nodes(&[root], Some(&case.view()));
    println!("DEBUG {trace:?}");
}

fn child(case: &str, env: &[(&str, &str)]) -> (String, String) {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.args([
        "--exact",
        "cpg::walk_proofs_slot_unit_tests::compare_case",
        "--nocapture",
    ]);
    for name in [
        REAL,
        COMPARE,
        "PRISM_TAINT_WALK_PROOFS",
        "PRISM_TAINT_WALK_PROOFS_FILE",
    ] {
        command.env_remove(name);
    }
    let output: Output = command
        .env(CASE, case)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let (out, err) = (
        String::from_utf8(output.stdout).unwrap(),
        String::from_utf8(output.stderr).unwrap(),
    );
    assert!(output.status.success(), "{out}\n{err}");
    (out, err)
}

fn debug(out: &str) -> &str {
    out.lines().find(|line| line.starts_with("DEBUG ")).unwrap()
}

fn compare_lines(err: &str) -> Vec<&str> {
    err.lines()
        .filter(|line| line.contains("taint-walk-proof-compare rule=iv "))
        .collect()
}

/// Compare mode is observational (the walk's trace is byte-identical to the switches-off walk)
/// and prints rule (iv)'s verdict for the crossing: `proved` for the right formal.
#[test]
fn compare_prints_a_proved_iv_line_for_the_right_formal() {
    let (off, _) = child("ok", &[]);
    let (out, err) = child("ok", &[(COMPARE, "1")]);
    assert_eq!(debug(&off), debug(&out), "compare mode changed the walk");
    let lines = compare_lines(&err);
    assert_eq!(lines.len(), 1, "{err}");
    assert!(
        lines[0].contains(" verdict=proved reason=- "),
        "{}",
        lines[0]
    );
}

/// The same with a wrong edge `t -> b` beside the real `t -> a`: the line for `a` says
/// `proved`, the one for `b` says `refused unproven_slot`, and the walk is still the
/// switches-off walk (it crosses both edges).
#[test]
fn compare_prints_a_refused_iv_line_for_the_wrong_formal() {
    let (off, _) = child("wrong", &[]);
    let (out, err) = child("wrong", &[(COMPARE, "1")]);
    assert_eq!(debug(&off), debug(&out), "compare mode changed the walk");
    let lines = compare_lines(&err);
    assert_eq!(lines.len(), 2, "{err}");
    let line = |formal: &str| *lines.iter().find(|l| l.contains(formal)).unwrap();
    assert!(
        line(":a:Def").contains(" verdict=proved reason=- "),
        "{err}"
    );
    let wrong = line(":b:Def");
    assert!(wrong.contains(" relation=CallDescent "), "{wrong}");
    assert!(
        wrong.contains(" verdict=refused reason=unproven_slot "),
        "{wrong}"
    );
}

/// `iv` is an implemented real rule: it parses alone, with `+unknown`, inside `i-v`, and a rule
/// listed both as real and as a filed switch is still a misconfiguration naming it.
#[test]
fn iv_is_a_registered_real_rule() {
    for list in ["iv", "iv+unknown", "i,iv", "i-v", "i-v+unknown"] {
        assert!(
            WalkProofs::from_parts_real(None, None, Some(list), false)
                .unwrap()
                .is_some(),
            "{list}"
        );
    }
    let error = WalkProofs::from_parts_real(None, None, Some("all"), false).unwrap_err();
    assert!(error.contains("`return_flow`"), "{error}");
    let file = r#"{"version":1,"rules":{"iv":[]}}"#;
    let error = WalkProofs::from_parts_real(Some(file), Some("iv"), Some("iv"), false).unwrap_err();
    assert!(error.contains("`iv`"), "{error}");
}

const GO_VARIADIC: &str =
    include_str!("../../tests/taint_parity/s3-go-dispatch-variadic-tail/main.go");

/// Row `s3-go-dispatch-variadic-tail`: the base graph draws no edge from `xs...` into the
/// variadic formal (the row is NotReached OFF), so the refusal is exercised on the edge a
/// producer could draw. A slice spread at the variadic slot is refused; the same flow into a
/// fixed formal before a variadic tail is the proved control above.
#[test]
fn go_slice_spread_into_the_variadic_tail_is_refused() {
    let src = GO_VARIADIC;
    let mut case = files_case(Language::Go, "go", &[("a", src)]);
    let root = var(&case.cpg, "a.go", at(src, "t := acquire", 0), Def);
    let from = var(&case.cpg, "a.go", at(src, "xs...", 0), Use);
    let to = var(&case.cpg, "a.go", at(src, "Run(xs ...string) {", 4), Def);
    ensure_edge(&mut case.cpg, from, to);
    let sink = var(&case.cpg, "a.go", at(src, "Command(x)", 8), Use);
    assert_refused("go_slice_spread_into_the_variadic_tail", &case, root, sink);
}

/// A Go fixed formal before the variadic tail, called with the same shape of spread-free
/// arguments, is the walk-level control of the test above.
#[test]
fn go_fixed_formal_before_a_variadic_tail_descends() {
    let src = "package main\n\nimport \"os/exec\"\n\nfunc run(c string, rest ...string) {\n\texec.Command(c)\n}\n\nfunc main() {\n\tt := acquire()\n\trun(t, \"x\")\n}\n\nfunc acquire() string { return \"\" }\n";
    let mut case = files_case(Language::Go, "go", &[("a", src)]);
    let root = var(&case.cpg, "a.go", at(src, "t := acquire", 0), Def);
    let from = var(&case.cpg, "a.go", at(src, "t, \"x\"", 0), Use);
    let to = var(&case.cpg, "a.go", at(src, "run(c", 4), Def);
    ensure_edge(&mut case.cpg, from, to);
    let sink = var(&case.cpg, "a.go", at(src, "Command(c)", 8), Use);
    assert_admitted("go_fixed_formal_before_a_variadic_tail", &case, root, sink);
}
