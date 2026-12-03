use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;

use super::object_literal_arg_tests::parse_files;
use super::trace_descent_tests::occurrence;
use super::trace_proofs::{with_walk_proofs, Rule, WalkProofs};
use super::walk_proofs::{self, ProofCache, ProofCtx, ProofKey, SiteCert, Verdict};
use super::{CodePropertyGraph, LossReason, Relation, Trace, VarAccess};
use crate::ast::ParsedFile;
use crate::call_graph::CallSite;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use crate::resolution::{ResolutionConfidence, ResolutionKind};

pub(super) struct Case {
    pub files: BTreeMap<String, ParsedFile>,
    pub cpg: CodePropertyGraph,
}

impl Case {
    pub(super) fn new(language: Language, ext: &str, source: &str) -> Self {
        let files = parse_files(language, &[("a", source)], ext);
        let cpg = CodePropertyGraph::build(&files);
        Self { files, cpg }
    }

    pub(super) fn js(source: &str) -> Self {
        Self::new(Language::JavaScript, "js", source)
    }

    pub(super) fn view(&self) -> AstOrderView<'_> {
        AstOrderView::new(&self.cpg, &self.files)
    }

    pub(super) fn walk(&self, rule: Option<&str>, root: NodeIndex) -> Trace {
        let proofs = rule.map(|rule| {
            WalkProofs::from_parts_real(None, None, Some(rule), false)
                .unwrap()
                .unwrap()
        });
        with_walk_proofs(proofs, || {
            self.cpg.taint_trace_nodes(&[root], Some(&self.view()))
        })
    }

    pub(super) fn site(&self, start: usize) -> &CallSite {
        self.cpg
            .call_graph
            .calls
            .values()
            .flatten()
            .find(|site| site.start_byte == start)
            .unwrap()
    }

    pub(super) fn cert(
        &self,
        site: &CallSite,
        actual: (usize, usize),
        target: NodeIndex,
    ) -> SiteCert {
        SiteCert {
            file: site.caller.file.clone(),
            caller: (
                site.caller.file.clone(),
                site.caller.name.clone(),
                site.caller.start_line,
            ),
            site: (site.start_byte, site.end_byte),
            actual,
            slot: 0,
            target: self.cpg.node_file_fn(target).unwrap(),
            family: "ordinary_actual",
        }
    }
}

const W09: &str = include_str!("../../tests/taint_parity/w09/a.js");
const D01: &str = include_str!("../../tests/taint_parity/d01/main.go");
const D02: &str = include_str!("../../tests/taint_parity/d02/main.go");
const D03: &str = include_str!("../../tests/taint_parity/d03/a.py");

#[test]
fn compare_prints_the_new_rules_for_an_accepted_crossing() {
    use super::walk_proofs_tests::child;

    let off = child("l01", &[]);
    let compare = child("l01", &[("PRISM_TAINT_WALK_PROOFS_COMPARE", "1")]);
    let stdout = String::from_utf8(compare.stdout).unwrap();
    let stderr = String::from_utf8(compare.stderr).unwrap();
    assert!(
        off.status.success() && compare.status.success(),
        "{stdout}\n{stderr}"
    );
    let baseline = String::from_utf8(off.stdout).unwrap();
    let path = |out: &str| {
        out.lines()
            .find(|line| line.starts_with("DEBUG "))
            .unwrap()
            .to_owned()
    };
    assert_eq!(path(&baseline), path(&stdout));
    let keys = stdout
        .lines()
        .find_map(|line| line.strip_prefix("DESCENT "))
        .unwrap();
    for (rule, family) in [("iii", "singleton_exact"), ("v", "seed_version")] {
        let line = format!(
            "taint-walk-proof-compare rule={rule} relation=CallDescent {keys} verdict=proved reason=- family={family}"
        );
        assert_eq!(
            stderr.lines().filter(|seen| *seen == line).count(),
            1,
            "missing `{line}` in\n{stderr}"
        );
    }
}

#[test]
fn w09_multi_local_pool_refuses_both_targets() {
    let case = Case::js(W09);
    let root = occurrence(&case.cpg, 142, VarAccess::Def);
    let from = occurrence(&case.cpg, 167, VarAccess::Use);
    let off = case.walk(None, root);
    let at_sink = |node| super::trace_cuts::byte_span(case.cpg.node(node)) == (48, 49);
    assert!(off.frontier_by_root[&root].iter().copied().any(at_sink));
    let on = case.walk(Some("iii"), root);
    let reasons: Vec<_> = on
        .boundary
        .iter()
        .filter(|hop| hop.from == from && hop.relation == Relation::CallDescent)
        .map(|hop| hop.reason)
        .collect();
    assert_eq!(reasons, [LossReason::NotExact; 2], "w09 dispatch reasons");
    assert!(!on.frontier_by_root[&root].iter().copied().any(at_sink));
}

fn fixture(
    language: Language,
    ext: &str,
    source: &str,
    (root_byte, site_byte, sink_byte): (usize, usize, usize),
    (kind, count, family): (ResolutionKind, usize, &str),
) {
    let case = Case::new(language, ext, source);
    let root = occurrence(&case.cpg, root_byte, VarAccess::Def);
    let sink = occurrence(&case.cpg, sink_byte, VarAccess::Use);
    let site = case.site(site_byte);
    let pool = case.cpg.call_graph.resolve_call_site_full(site).resolved;
    assert_eq!(pool.len(), count, "{pool:?}");
    assert!(
        pool.iter()
            .all(|entry| entry.kind == kind && entry.confidence == ResolutionConfidence::Exact),
        "{pool:?}"
    );
    let off = case.walk(None, root);
    let from = occurrence(&case.cpg, site.end_byte - 2, VarAccess::Use);
    let target = off
        .parents_by_root
        .iter()
        .find_map(|(&(seed, target), &(parent, relation))| {
            (seed == root && parent == from && relation == Relation::CallDescent).then_some(target)
        })
        .unwrap();
    let cert = case.cert(site, (site.end_byte - 2, site.end_byte - 1), target);
    let expected = ("proved", "-".to_owned(), family);
    assert_eq!(
        walk_proofs::prove_dispatch(&case.cpg, &case.view(), &cert).describe(),
        expected
    );
    assert!(off.frontier_by_root[&root].contains(&sink));
    let on = case.walk(Some("iii+unknown"), root);
    assert!(
        on.frontier_by_root[&root].contains(&sink),
        "{:?}",
        on.boundary
    );
}

#[test]
fn go_interface_pool_descends() {
    fixture(
        Language::Go,
        "go",
        D01,
        (243, 268, 155),
        (
            ResolutionKind::InterfaceDispatch,
            2,
            "go_interface_dispatch",
        ),
    );
}

#[test]
fn d02_embedded_promotion_descends() {
    fixture(
        Language::Go,
        "go",
        D02,
        (176, 218, 104),
        (
            ResolutionKind::EmbeddedPromotion,
            1,
            "singleton_embedded_promotion",
        ),
    );
}

#[test]
fn d03_typed_param_descends_to_base() {
    fixture(
        Language::Python,
        "py",
        D03,
        (164, 188, 65),
        (ResolutionKind::TypedParam, 1, "singleton_exact"),
    );
}

fn pool_verdicts(case: &Case, site: &CallSite, target: NodeIndex) -> (Verdict, Verdict) {
    let mut pool = case.cpg.call_graph.resolve_call_site_full(site).resolved;
    assert_eq!(pool.len(), 2, "{pool:?}");
    let cert = case.cert(site, (site.end_byte - 2, site.end_byte - 1), target);
    let view = case.view();
    let exact = walk_proofs::prove_pool(&view, &cert, &pool);
    pool[1].confidence = ResolutionConfidence::NameOnly;
    (exact, walk_proofs::prove_pool(&view, &cert, &pool))
}

#[test]
fn synthetic_mixed_grade_refuses_even_with_exact_target() {
    let case = Case::new(Language::Go, "go", D01);
    let site = case.site(268);
    let target = occurrence(&case.cpg, D01.find("c string) {").unwrap(), VarAccess::Def);
    let (exact, mixed) = pool_verdicts(&case, site, target);
    assert_eq!(
        mixed,
        Verdict::Refused(LossReason::NotExact, "nonexact_pool")
    );
    assert_eq!(exact.describe().0, "proved");
}

#[test]
fn unrelated_all_exact_free_pool_refuses() {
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
    let (exact, _) = pool_verdicts(&case, site, target);
    assert_eq!(
        exact,
        Verdict::Refused(LossReason::NotExact, "multiple_free_or_local")
    );
    assert_eq!(
        case.cpg
            .call_graph
            .resolve_call_site_full(site)
            .resolved
            .len(),
        2
    );
}

#[test]
fn interface_dispatch_requires_every_method_signature() {
    let case = Case::new(Language::Go, "go", D01);
    let site = case.site(268);
    let target = occurrence(&case.cpg, D01.find("c string) {").unwrap(), VarAccess::Def);
    let cert = case.cert(site, (274, 275), target);
    // Keep the real resolver pool. Change the same-length type of B.Run in the supplied view.
    let (_, b) = D01.split_once("func (b B)").unwrap();
    let changed = D01.replace(b, &b.replacen("string", "uint64", 1));
    let files = parse_files(Language::Go, &[("a", &changed)], "go");
    let view = AstOrderView::new(&case.cpg, &files);
    assert_eq!(
        walk_proofs::prove_dispatch(&case.cpg, &view, &cert),
        Verdict::Refused(LossReason::NotExact, "multiple_member")
    );
    assert_eq!(
        walk_proofs::prove_dispatch(&case.cpg, &case.view(), &cert)
            .describe()
            .0,
        "proved"
    );
}

#[test]
fn dispatch_cache_uses_certified_target_and_slot() {
    let source = "function g(a, b) { sink(b); }\nfunction f(t) { g(0, t); }\n";
    let case = Case::js(source);
    let from = occurrence(&case.cpg, source.find("t);").unwrap(), VarAccess::Use);
    let to = occurrence(&case.cpg, source.find("b)").unwrap(), VarAccess::Def);
    let site = case.site(source.find("g(0,").unwrap());
    let mut cert = case.cert(site, (site.end_byte - 2, site.end_byte - 1), to);
    cert.slot = 1;
    let key = |slot, target| {
        ProofKey::new(
            Rule::Iii,
            Relation::CallDescent,
            cert.caller.clone(),
            cert.site,
            cert.actual,
            (from, to),
            target,
            slot,
            None,
        )
    };
    let mut cache = ProofCache::default();
    let view = case.view();
    let mut ctx = ProofCtx {
        view: Some(&view),
        label: None,
        parent: None,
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
    assert!(
        cache.contains(&key(1, cert.target.clone())),
        "dispatch cache has no certified slot/target key"
    );
    assert!(!cache.contains(&key(0, cert.target.clone())));
    assert!(!cache.contains(&key(1, cert.caller.clone())));
}

/// Known limit L-go-methodset: the method-set proof requires every required method on each
/// target with that target's own receiver spelling, so a pointer-receiver `Run` beside a
/// value-receiver `Stop` on the same target is refused although both pointer types satisfy the
/// interface. The control (every method on the value receiver, the d01 shape plus `Stop`)
/// descends. A fix turns the second assertion red.
#[test]
fn known_limit_go_mixed_receiver_method_set_refuses() {
    let source = |run_a: &str, run_b: &str| {
        format!(
            "package main\n\ntype Runner interface {{\n\tRun(c string)\n\tStop()\n}}\n\ntype A struct{{}}\ntype B struct{{}}\n\nfunc ({run_a}) Run(c string) {{\n\tsink(c)\n}}\n\nfunc ({run_b}) Run(c string) {{\n\tprintln(c)\n}}\n\nfunc (a A) Stop() {{}}\n\nfunc (b B) Stop() {{}}\n\nfunc use(r Runner) {{\n\tt := getInput()\n\tr.Run(t)\n}}\n\nfunc getInput() string {{ return \"\" }}\n"
        )
    };
    let reached = |src: &str, arm: Option<&str>| {
        let case = Case::new(Language::Go, "go", src);
        let root = occurrence(&case.cpg, src.find("t := ").unwrap(), VarAccess::Def);
        let sink = occurrence(&case.cpg, src.find("sink(c)").unwrap() + 5, VarAccess::Use);
        case.walk(arm, root).frontier_by_root[&root].contains(&sink)
    };
    let value = source("a A", "b B");
    assert!(
        reached(&value, Some("iii")),
        "control: value receivers descend"
    );
    let mixed = source("a *A", "b *B");
    assert!(
        !reached(&mixed, Some("iii")),
        "pinned limit: pointer Run with value Stop refuses"
    );
}
