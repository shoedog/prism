//! Behaviour tests for the guards of the dispatch (iii), version (v) and formals proofs that the
//! other walk-proof tests leave unreached. Each refusal or `Unknown` test has a control that
//! proves with the guard's input made ordinary.

use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;

use super::object_literal_arg_tests::parse_files;
use super::trace_descent_tests::occurrence;
use super::trace_proofs::Rule;
use super::walk_proofs::{self, prove_version, ProofCache, ProofCtx, SiteCert, Verdict};
use super::walk_proofs_dispatch_tests::Case;
use super::{LossReason, Relation, SameLineOrderView, VarAccess};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use crate::resolution::ResolutionConfidence;

/// `(case, from, to, root)` of `acquire()`'s value reaching `g(t)`, with `middle` between them
/// and `tail` as the statement holding the call.
fn js_hop(middle: &str, call: &str) -> (Case, NodeIndex, NodeIndex) {
    let source = format!(
        "function g(p) {{ sink(p); }}\nfunction f(flag) {{\n  let t = acquire();\n  {middle}\n  {call}\n}}\n"
    );
    let case = Case::js(&source);
    let root = occurrence(
        &case.cpg,
        source.find("t = acquire").unwrap(),
        VarAccess::Def,
    );
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    (case, from, root)
}

fn version(case: &Case, from: NodeIndex, root: NodeIndex) -> Verdict {
    prove_version(&case.cpg, &case.view(), from, root)
}

const KILLED: Verdict = Verdict::Refused(LossReason::NoMatchingSite, "intervening_write");

#[test]
fn a_nested_function_body_is_not_the_owners_control_flow() {
    // The loop lives in a nested function: it does not make the owner's own order unknowable,
    // so the constant kill still refuses.
    let (case, from, root) = js_hop("t = 'fixed'; const h = () => { for (;;) {} };", "g(t);");
    assert_eq!(version(&case, from, root), KILLED);
    // Control: the same loop in the owner itself is control flow the lexical view cannot order.
    let (case, from, root) = js_hop("t = 'fixed'; for (;;) {}", "g(t);");
    assert_eq!(
        version(&case, from, root),
        Verdict::Unknown("scope_or_control")
    );
}

#[test]
fn a_read_that_is_not_a_use_has_no_version() {
    let (case, from, root) = js_hop("", "g(t);");
    let source = &case.files["a.js"].source;
    let def = occurrence(&case.cpg, source.find("p) {").unwrap(), VarAccess::Def);
    assert_eq!(
        version(&case, def, root),
        Verdict::Unknown("non_scalar_or_unbound")
    );
    assert_eq!(version(&case, from, root).describe().0, "proved");
}

#[test]
fn a_view_without_the_reads_file_leaves_the_version_unknown() {
    let (case, from, root) = js_hop("", "g(t);");
    let empty = BTreeMap::new();
    let view = AstOrderView::new(&case.cpg, &empty);
    assert_eq!(
        prove_version(&case.cpg, &view, from, root),
        Verdict::Unknown("no_source")
    );
    assert_eq!(version(&case, from, root).describe().0, "proved");
}

#[test]
fn bytes_the_view_cannot_resolve_leave_the_version_unknown() {
    let (case, from, root) = js_hop("t = 'fixed';", "g(t);");
    assert_eq!(version(&case, from, root), KILLED);
    // The view's file is shorter than the graph's: the read's bytes name no node.
    let files = parse_files(Language::JavaScript, &[("a", "")], "js");
    let view = AstOrderView::new(&case.cpg, &files);
    assert_eq!(
        prove_version(&case.cpg, &view, from, root),
        Verdict::Unknown("non_scalar_or_unbound")
    );
}

#[test]
fn a_view_whose_bytes_spell_another_name_leaves_the_version_unknown() {
    let (case, from, root) = js_hop("t = 'fixed';", "g(t);");
    assert_eq!(version(&case, from, root), KILLED);
    // Same length, so the bytes and owners line up; the identifier there is `u`, not `t`.
    let changed = case.files["a.js"].source.replace("g(t)", "g(u)");
    let files = parse_files(Language::JavaScript, &[("a", &changed)], "js");
    let view = AstOrderView::new(&case.cpg, &files);
    assert_eq!(
        prove_version(&case.cpg, &view, from, root),
        Verdict::Unknown("non_scalar_or_unbound")
    );
}

#[test]
fn a_read_under_a_condition_after_a_plain_write_is_unknown() {
    let (case, from, root) = js_hop("t = other();", "if (flag) { g(t); }");
    assert_eq!(
        version(&case, from, root),
        Verdict::Unknown("scope_or_control")
    );
    // Control: unguarded, the unmodelled call result stays an undecided incoming version.
    let (case, from, root) = js_hop("t = other();", "g(t);");
    assert_eq!(
        version(&case, from, root),
        Verdict::Unknown("unbound_incoming_version")
    );
}

#[test]
fn a_constant_write_in_an_inner_block_is_not_a_straight_line_kill() {
    let (case, from, root) = js_hop("{ t = 'fixed'; }", "g(t);");
    assert_eq!(
        version(&case, from, root),
        Verdict::Unknown("nested_scope_write")
    );
    // Control: the same write in the use's own block kills.
    let (case, from, root) = js_hop("t = 'fixed';", "g(t);");
    assert_eq!(version(&case, from, root), KILLED);
}

fn go_hop(middle: &str) -> (Case, NodeIndex, NodeIndex) {
    let source = format!(
        "package main\n\nfunc g(p string) {{ sink(p) }}\n\nfunc f() {{\n\tt := acquire()\n\t{middle}\n\tg(t)\n}}\n"
    );
    let case = Case::new(Language::Go, "go", &source);
    let root = occurrence(&case.cpg, source.find("t := ").unwrap(), VarAccess::Def);
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    (case, from, root)
}

#[test]
fn a_go_constant_assignment_kills_through_its_expression_list() {
    let (case, from, root) = go_hop("t = \"fixed\"");
    assert_eq!(version(&case, from, root), KILLED);
    // Control: a call result is not a fixed constant.
    let (case, from, root) = go_hop("t = other()");
    assert_eq!(
        version(&case, from, root),
        Verdict::Unknown("unbound_incoming_version")
    );
}

/// `(case, from, root)` for a read of the formal `t` in `owner_src` (a function whose formal is
/// spelled at `formal` and whose call `g(t)` reads it), with `g` declared before it.
fn formal_read(
    (language, ext): (Language, &str),
    prelude: &str,
    owner_src: &str,
    formal: &str,
) -> (Case, NodeIndex, NodeIndex) {
    let source = format!("{prelude}{owner_src}");
    let case = Case::new(language, ext, &source);
    let owner_at = prelude.len();
    let root = occurrence(
        &case.cpg,
        owner_at + owner_src.find(formal).unwrap(),
        VarAccess::Def,
    );
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    (case, from, root)
}

const SINGLE_FORMAL: Verdict = Verdict::VersionProved("single_formal_version");
const JS_G: &str = "function g(p) { sink(p); }\n";

#[test]
fn a_bare_arrow_parameter_is_a_formal() {
    let js = (Language::JavaScript, "js");
    let (case, from, root) = formal_read(js, JS_G, "const f = t => { g(t); };\n", "t =>");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
    // Control: the same read of a parenthesised formal.
    let (case, from, root) = formal_read(js, JS_G, "const f = (t) => { g(t); };\n", "t)");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
}

#[test]
fn a_rest_formal_binds_its_inner_name() {
    let js = (Language::JavaScript, "js");
    let (case, from, root) = formal_read(js, JS_G, "function f(a, ...t) { g(t); }\n", "t)");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
    let (case, from, root) = formal_read(js, JS_G, "function f(a, t) { g(t); }\n", "t)");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
}

#[test]
fn a_typescript_this_parameter_is_not_a_formal() {
    let ts = (Language::TypeScript, "ts");
    let src = "function f(this: Ctx, t: string) { g(t); }\n";
    let (case, from, root) = formal_read(ts, JS_G, src, "t:");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
}

#[test]
fn a_typed_python_parameter_is_a_formal_and_separators_are_not() {
    let py = (Language::Python, "py");
    let g = "def g(p):\n    sink(p)\n\n";
    let (case, from, root) = formal_read(py, g, "def f(a, /, t: int, *, k=1):\n    g(t)\n", "t:");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
    let (case, from, root) = formal_read(py, g, "def f(a, t):\n    g(t)\n", "t)");
    assert_eq!(version(&case, from, root), SINGLE_FORMAL);
}

// ---- dispatch (iii) -------------------------------------------------------------------------

/// Callers whose `.Run(..)` receiver is not a parameter typed as an interface that declares it.
const OTHER_CALLERS: &str = "
type Plain struct{}
type Empty interface{}
type Embeds interface{ Runner }
type Other interface{ Stop() }
type Holder struct{ r Runner }

var glob Runner
var pkg = glob.Run(\"at-package-level\")

func local() { var r Runner; r.Run(\"local-var\") }
func field(h Holder) { h.r.Run(\"field-receiver\") }
func missing(r Absent) { r.Run(\"undeclared-type\") }
func plain(r Plain) { r.Run(\"struct-type\") }
func empty(r Empty) { r.Run(\"empty-interface\") }
func embeds(r Embeds) { r.Run(\"embedded-interface\") }
func other(r Other) { r.Run(\"other-method-set\") }
";

/// A Go interface `Runner` with two implementers, called through `r` in `use`, and other
/// callers of a `.Run(..)` whose receiver is not a typed parameter of an interface.
fn go_runner(results: &str) -> String {
    format!(
        "package main\n\ntype Runner interface {{\n\tRun(c string){results}\n}}\n\ntype A struct{{}}\ntype B struct{{}}\n\nfunc (a A) Run(c string){results} {{\n\treturn zero(c)\n}}\n\nfunc (b B) Run(c string){results} {{\n\treturn zero(c)\n}}\n\nfunc use(r Runner) {{\n\tt := getInput()\n\tr.Run(t)\n}}\n\nfunc main() {{ use(A{{}}); use(B{{}}) }}\n{OTHER_CALLERS}"
    )
}

/// The verdict of the Run pool of `r.Run(t)` for the call at `site_at` (the real call when it
/// is `None`), judged against `view_source` when given (same-length edits only).
fn run_pool(source: &str, view_source: Option<&str>, site_at: Option<&str>) -> Verdict {
    let case = Case::new(Language::Go, "go", source);
    let real = case.site(source.find("r.Run(t)").unwrap());
    let pool = case.cpg.call_graph.resolve_call_site_full(real).resolved;
    assert_eq!(pool.len(), 2, "{pool:?}");
    assert!(pool
        .iter()
        .all(|entry| entry.confidence == ResolutionConfidence::Exact));
    let formal = source.find("(a A) Run(").unwrap() + "(a A) Run(".len();
    let target = occurrence(&case.cpg, formal, VarAccess::Def);
    let mut cert = case.cert(real, (real.end_byte - 2, real.end_byte - 1), target);
    if let Some(call) = site_at {
        let start = source.find(call).unwrap();
        cert.site = (start, start + call.len());
    }
    match view_source {
        Some(text) => {
            let files = parse_files(Language::Go, &[("a", text)], "go");
            let view = AstOrderView::new(&case.cpg, &files);
            walk_proofs::prove_pool(&view, &cert, &pool)
        }
        None => walk_proofs::prove_pool(&case.view(), &cert, &pool),
    }
}

const MEMBER: Verdict = Verdict::Refused(LossReason::NotExact, "multiple_member");

fn family(verdict: &Verdict) -> &'static str {
    verdict.describe().2
}

/// `source` with `from` replaced by `to` (the same length) in B's `Run` and nowhere else.
fn edit_b(source: &str, from: &str, to: &str) -> String {
    assert_eq!(from.len(), to.len());
    let (head, b) = source.split_once("func (b B)").unwrap();
    format!("{head}func (b B){}", b.replacen(from, to, 1))
}

#[test]
fn go_interface_results_are_part_of_the_method_signature() {
    for (results, from, to) in [
        (" (int, bool)", "bool)", "uint)"),
        (" (n int, ok bool)", "ok bool)", "ok uint)"),
        (" bool", "bool {", "uint {"),
    ] {
        let source = go_runner(results);
        assert_eq!(
            family(&run_pool(&source, None, None)),
            "go_interface_dispatch"
        );
        // Control: renaming a result name leaves the types, so the method set still matches.
        let renamed = edit_b(&source, "n int", "m int");
        assert_eq!(
            family(&run_pool(&source, Some(&renamed), None)),
            "go_interface_dispatch"
        );
        // A different result type of B.Run is a different method.
        let edited = edit_b(&source, from, to);
        assert_eq!(run_pool(&source, Some(&edited), None), MEMBER, "{results}");
    }
}

#[test]
fn go_interface_dispatch_needs_a_typed_interface_parameter_receiver() {
    let source = go_runner(" bool");
    assert_eq!(
        family(&run_pool(&source, None, None)),
        "go_interface_dispatch"
    );
    for (call, why) in [
        ("glob.Run(\"at-package-level\")", "no enclosing function"),
        (
            "h.r.Run(\"field-receiver\")",
            "receiver is not an identifier",
        ),
        (
            "r.Run(\"local-var\")",
            "receiver is a local, not a parameter",
        ),
        (
            "r.Run(\"undeclared-type\")",
            "no declaration of the type in the file",
        ),
        (
            "r.Run(\"struct-type\")",
            "declared type is not an interface",
        ),
        ("r.Run(\"empty-interface\")", "interface with no methods"),
        (
            "r.Run(\"embedded-interface\")",
            "interface with an embedded element",
        ),
        (
            "r.Run(\"other-method-set\")",
            "interface does not declare the method",
        ),
    ] {
        assert_eq!(run_pool(&source, None, Some(call)), MEMBER, "{why}");
    }
}

#[test]
fn go_interface_dispatch_needs_each_target_to_be_one_method_with_a_receiver() {
    let source = go_runner(" bool");
    let renamed = source.replacen("(b B) Run(", "(b B) Rux(", 1);
    assert_eq!(run_pool(&source, Some(&renamed), None), MEMBER);
    let receiverless = source.replacen("func (b B) Run(", "func (   ) Run(", 1);
    assert_eq!(receiverless.len(), source.len());
    assert_eq!(run_pool(&source, Some(&receiverless), None), MEMBER);
}

const SINGLE: &str = "function g(a, b) { sink(b); }\nfunction f(t) { g(0, t); }\n";

/// `(case, cert, from, to)` of `t` reaching the formal `b` of `g` through its only call.
fn single() -> (Case, SiteCert, NodeIndex, NodeIndex) {
    let case = Case::js(SINGLE);
    let from = occurrence(&case.cpg, SINGLE.find("t);").unwrap(), VarAccess::Use);
    let to = occurrence(&case.cpg, SINGLE.find("b)").unwrap(), VarAccess::Def);
    let site = case.site(SINGLE.find("g(0,").unwrap());
    let cert = case.cert(site, (site.end_byte - 2, site.end_byte - 1), to);
    (case, cert, from, to)
}

fn singleton_pool_verdict(case: &Case, cert: &SiteCert, empty: bool) -> Verdict {
    let site = case.site(cert.site.0);
    let pool = case.cpg.call_graph.resolve_call_site_full(site).resolved;
    assert_eq!(pool.len(), 1, "{pool:?}");
    walk_proofs::prove_pool(&case.view(), cert, if empty { &[] } else { &pool })
}

#[test]
fn an_empty_resolution_pool_is_unknown() {
    let (case, cert, ..) = single();
    assert_eq!(
        singleton_pool_verdict(&case, &cert, true),
        Verdict::Unknown("pool_unbound")
    );
    assert_eq!(
        family(&singleton_pool_verdict(&case, &cert, false)),
        "singleton_exact"
    );
}

#[test]
fn a_target_outside_the_pool_is_refused_or_unknown_by_identity() {
    let (case, cert, ..) = single();
    let mut moved = cert.clone();
    moved.target.2 += 1;
    assert_eq!(
        singleton_pool_verdict(&case, &moved, false),
        Verdict::Unknown("target_identity_unbound")
    );
    let mut renamed = cert.clone();
    renamed.target.1 = "h".to_owned();
    let outside = Verdict::Refused(LossReason::NotExact, "target_outside_pool");
    assert_eq!(singleton_pool_verdict(&case, &renamed, false), outside);
    let mut elsewhere = cert.clone();
    elsewhere.target.0 = "b.js".to_owned();
    assert_eq!(singleton_pool_verdict(&case, &elsewhere, false), outside);
    assert_eq!(
        family(&singleton_pool_verdict(&case, &cert, false)),
        "singleton_exact"
    );
}

#[test]
fn a_certificate_naming_no_call_site_is_unknown() {
    let (case, cert, ..) = single();
    let view = case.view();
    let mut bogus = cert.clone();
    bogus.site = (0, 1);
    assert_eq!(
        walk_proofs::prove_dispatch(&case.cpg, &view, &bogus),
        Verdict::Unknown("site_unbound")
    );
    assert_eq!(
        family(&walk_proofs::prove_dispatch(&case.cpg, &view, &cert)),
        "singleton_exact"
    );
}

const W09: &str = include_str!("../../tests/taint_parity/w09/a.js");

/// W09's two-entry, all-Exact free pool judged for `cert` edited by `edit`, in `view_files`.
fn w09_pool(edit: impl Fn(&mut SiteCert), empty_view: bool) -> Verdict {
    let case = Case::js(W09);
    let site = case.site(165);
    let root = occurrence(&case.cpg, 142, VarAccess::Def);
    let trace = case.walk(None, root);
    let target = trace
        .parents_by_root
        .iter()
        .find_map(|(&(_, target), &(_, relation))| {
            (relation == Relation::CallDescent).then_some(target)
        })
        .unwrap();
    let pool = case.cpg.call_graph.resolve_call_site_full(site).resolved;
    assert!(
        pool.len() == 2
            && pool
                .iter()
                .all(|e| e.confidence == ResolutionConfidence::Exact)
    );
    let mut cert = case.cert(site, (site.end_byte - 2, site.end_byte - 1), target);
    edit(&mut cert);
    if empty_view {
        let files = BTreeMap::new();
        walk_proofs::prove_pool(&AstOrderView::new(&case.cpg, &files), &cert, &pool)
    } else {
        walk_proofs::prove_pool(&case.view(), &cert, &pool)
    }
}

#[test]
fn a_multi_target_pool_needs_the_callers_source_and_a_real_call() {
    let free = Verdict::Refused(LossReason::NotExact, "multiple_free_or_local");
    assert_eq!(w09_pool(|_| {}, false), free);
    assert_eq!(w09_pool(|_| {}, true), Verdict::Unknown("no_source"));
    assert_eq!(
        w09_pool(|cert| cert.site = (0, 1), false),
        Verdict::Unknown("emission_unbound")
    );
}

#[test]
fn dispatch_is_unknown_for_a_hop_that_is_not_use_to_def() {
    let (case, _, from, to) = single();
    let view = case.view();
    let mut cache = ProofCache::default();
    let mut ctx = ProofCtx {
        view: Some(&view),
        label: None,
        cache: &mut cache,
    };
    let go = |ctx: &mut ProofCtx<'_>, a, b| {
        walk_proofs::prove(Rule::Iii, &case.cpg, ctx, Relation::CallDescent, a, b)
    };
    // Reversed, the hop's ends are a Def then a Use: no call actual.
    assert_eq!(go(&mut ctx, to, from), Verdict::Unknown("no_site"));
    assert_eq!(family(&go(&mut ctx, from, to)), "singleton_exact");
    // The uncached rule entry answers the same.
    for (a, b, expected) in [(to, from, "unknown"), (from, to, "proved")] {
        let verdict = walk_proofs::prove_rule(Rule::Iii, &case.cpg, &view, a, b);
        assert_eq!(verdict.describe().0, expected);
    }
}

#[test]
fn a_repeated_dispatch_hop_is_answered_from_the_cache() {
    let (case, _, from, to) = single();
    let view = case.view();
    let mut cache = ProofCache::default();
    let mut verdicts = Vec::new();
    for _ in 0..2 {
        let mut ctx = ProofCtx {
            view: Some(&view),
            label: None,
            cache: &mut cache,
        };
        verdicts.push(walk_proofs::prove(
            Rule::Iii,
            &case.cpg,
            &mut ctx,
            Relation::CallDescent,
            from,
            to,
        ));
    }
    assert_eq!(verdicts[0], verdicts[1]);
    assert_eq!(cache.entries(), 1);
    // The same hop under another edge label is another entry.
    let mut ctx = ProofCtx {
        view: Some(&view),
        label: Some(super::FlowConfidence::Exact),
        cache: &mut cache,
    };
    walk_proofs::prove(
        Rule::Iii,
        &case.cpg,
        &mut ctx,
        Relation::CallDescent,
        from,
        to,
    );
    assert_eq!(cache.entries(), 2);
}

#[test]
#[should_panic(expected = "needs the walk's root")]
fn the_uncached_entry_refuses_a_version_proof_without_a_root() {
    let (case, _, from, to) = single();
    walk_proofs::prove_rule(Rule::V, &case.cpg, &case.view(), from, to);
}

#[test]
fn the_version_entry_needs_a_view_and_variable_ends() {
    let (case, _, from, to) = single();
    let root = from;
    let view = case.view();
    let mut cache = ProofCache::default();
    let run = |view: Option<&dyn super::SameLineOrderView>,
               cache: &mut ProofCache,
               (a, b): (NodeIndex, NodeIndex)| {
        let mut ctx = ProofCtx {
            view,
            label: None,
            cache,
        };
        walk_proofs::prove_for_root(
            Rule::V,
            &case.cpg,
            &mut ctx,
            Relation::CallDescent,
            (a, b, root),
        )
    };
    assert_eq!(
        run(None, &mut cache, (from, to)),
        Verdict::Unknown("no_view")
    );
    let function = case
        .cpg
        .graph
        .node_indices()
        .find(|&n| !matches!(case.cpg.node(n), super::CpgNode::Variable { .. }))
        .unwrap();
    assert_eq!(
        run(Some(&view), &mut cache, (function, function)),
        Verdict::Unknown("not_variable")
    );
    assert_ne!(
        run(Some(&view), &mut cache, (from, to)),
        Verdict::Unknown("not_variable")
    );
    assert_eq!(cache.entries(), 1);
}

#[test]
fn dispatch_is_unknown_for_bytes_that_are_not_a_call_actual() {
    // `t` is read by `t + 1`, not as an argument of any call.
    let source =
        "function g(a, b) { sink(b); }\nfunction f(t) {\n  let n;\n  n = t + 1;\n  g(0, t);\n}\n";
    let case = Case::js(source);
    let receiver = occurrence(&case.cpg, source.find("t + 1").unwrap(), VarAccess::Use);
    let actual = occurrence(&case.cpg, source.find("t);").unwrap(), VarAccess::Use);
    let to = occurrence(&case.cpg, source.find("b)").unwrap(), VarAccess::Def);
    let view = case.view();
    let prove = |from| walk_proofs::prove_rule(Rule::Iii, &case.cpg, &view, from, to);
    assert_eq!(prove(receiver), Verdict::Unknown("no_site"));
    assert_eq!(family(&prove(actual)), "singleton_exact");
    // A view that does not hold the caller's file certifies no site either.
    let files = BTreeMap::new();
    let empty = AstOrderView::new(&case.cpg, &files);
    let blind = walk_proofs::prove_rule(Rule::Iii, &case.cpg, &empty, actual, to);
    assert_eq!(blind, Verdict::Unknown("no_site"));
}

#[test]
fn go_interface_signature_ignores_parameter_names_but_not_types() {
    let source = go_runner(" bool").replacen("Run(c string)", "Run(string)", 1);
    assert_eq!(
        family(&run_pool(&source, None, None)),
        "go_interface_dispatch"
    );
    let edited = edit_b(&source, "c string", "c uint64");
    assert_eq!(run_pool(&source, Some(&edited), None), MEMBER);
}

fn go_multi(middle: &str) -> Verdict {
    let (case, from, root) = go_hop(middle);
    version(&case, from, root)
}

#[test]
fn a_go_multi_value_assignment_is_not_unwrapped_to_one_constant() {
    // Control: the single-value list is its one constant.
    assert_eq!(go_multi("t = \"x\""), KILLED);
    // Two values: the list is not a constant, whichever value is the constant.
    for middle in ["t, u = other(), \"x\"", "t, u = \"x\", other()"] {
        assert_eq!(
            go_multi(middle),
            Verdict::Unknown("unbound_incoming_version"),
            "{middle}"
        );
    }
}

#[test]
fn a_root_written_from_its_own_previous_value_is_not_killed_by_that_value() {
    let source = "function g(p) { sink(p); }\nfunction f() {\n  let t = 'x'; t = g(t);\n}\n";
    let case = Case::js(source);
    let from = occurrence(&case.cpg, source.find("g(t)").unwrap() + 2, VarAccess::Use);
    let first = occurrence(&case.cpg, source.find("t = 'x'").unwrap(), VarAccess::Def);
    let second = occurrence(&case.cpg, source.find("t = g(t)").unwrap(), VarAccess::Def);
    // The read sees the first write's version, which the first Def produced.
    assert_eq!(
        version(&case, from, first),
        Verdict::VersionProved("same_seed_version")
    );
    // The second Def is later than that write: the constant does not kill it.
    assert_eq!(
        version(&case, from, second),
        Verdict::Unknown("unbound_incoming_version")
    );
}

#[test]
fn an_unrefuted_version_keeps_the_ambiguous_site_reason() {
    let kill = include_str!("../../tests/taint_parity/l07/a.js");
    let keep = kill.replace("t='fixed'", "t=other()");
    let hop = |source: &str| {
        let case = Case::js(source);
        let root = occurrence(&case.cpg, source.find("t=acquire").unwrap(), VarAccess::Def);
        let to = occurrence(&case.cpg, source.find("a, b").unwrap(), VarAccess::Def);
        let reasons = |rule| {
            case.walk(rule, root)
                .boundary
                .iter()
                .filter(|hop| hop.to == to)
                .map(|hop| hop.reason)
                .collect::<Vec<_>>()
        };
        (reasons(None), reasons(Some("v")))
    };
    // Control: the constant kill refines the reason.
    let (off, on) = hop(kill);
    assert_eq!(
        (off, on),
        (
            vec![LossReason::AmbiguousSite],
            vec![LossReason::NoMatchingSite]
        )
    );
    let (off, on) = hop(&keep);
    assert_eq!(off, vec![LossReason::AmbiguousSite]);
    assert_eq!(on, off);
}

#[test]
fn a_cached_dispatch_verdict_is_not_recomputed_for_the_same_hop() {
    let source = go_runner(" bool");
    let case = Case::new(Language::Go, "go", &source);
    let from = occurrence(
        &case.cpg,
        source.find("r.Run(t)").unwrap() + 6,
        VarAccess::Use,
    );
    let formal = source.find("(a A) Run(").unwrap() + "(a A) Run(".len();
    let to = occurrence(&case.cpg, formal, VarAccess::Def);
    // A same-length edit that makes B.Run a different method: judged afresh, it refuses.
    let edited = parse_files(
        Language::Go,
        &[("a", &edit_b(&source, "bool {", "uint {"))],
        "go",
    );
    let (real, changed) = (case.view(), AstOrderView::new(&case.cpg, &edited));
    let prove = |view: &dyn SameLineOrderView, cache: &mut ProofCache| {
        let mut ctx = ProofCtx {
            view: Some(view),
            label: None,
            cache,
        };
        walk_proofs::prove(
            Rule::Iii,
            &case.cpg,
            &mut ctx,
            Relation::CallDescent,
            from,
            to,
        )
    };
    assert_eq!(
        family(&prove(&changed, &mut ProofCache::default())),
        "multiple_member"
    );
    let mut cache = ProofCache::default();
    assert_eq!(family(&prove(&real, &mut cache)), "go_interface_dispatch");
    // The hop already holds a verdict: the other view does not change it.
    assert_eq!(
        family(&prove(&changed, &mut cache)),
        "go_interface_dispatch"
    );
    assert_eq!(cache.entries(), 1);
}

#[test]
fn a_go_compound_assignment_or_a_jump_over_the_write_is_not_a_kill() {
    let (case, from, root) = go_hop("t += \"x\"");
    assert_eq!(
        version(&case, from, root),
        Verdict::Unknown("kill_not_straight_line")
    );
    let (case, from, root) = go_hop("if t == \"\" { goto L }\n\tt = \"fixed\"\nL:");
    assert_ne!(version(&case, from, root), KILLED);
}

#[test]
fn a_kill_the_owner_may_have_undone_through_another_name_is_not_certified() {
    let unknown = Verdict::Unknown("kill_not_straight_line");
    for middle in [
        "saved, p := t, &t\n\tt = \"fixed\"\n\t*p = saved",
        "restore := func() { t = \"z\" }\n\tt = \"fixed\"\n\trestore()",
        "t.Reset()\n\tt = \"fixed\"",
    ] {
        let (case, from, root) = go_hop(middle);
        assert_eq!(version(&case, from, root), unknown, "{middle}");
    }
    // Control: a plain read of the name beside the kill keeps the kill certified.
    let (case, from, root) = go_hop("saved := t\n\tt = \"fixed\"\n\t_ = saved");
    assert_eq!(version(&case, from, root), KILLED);
}

#[test]
fn a_shadowed_go_true_is_not_a_constant() {
    let (case, from, root) = go_hop("var true = t\n\tt = true");
    assert_ne!(version(&case, from, root), KILLED);
    // Control: the predeclared `true`, never rebound, is a constant.
    let (case, from, root) = go_hop("t = true");
    assert_eq!(version(&case, from, root), KILLED);
}
