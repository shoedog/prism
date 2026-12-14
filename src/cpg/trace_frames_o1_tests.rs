//! RED tests of PR 5c commit 1 (O1): a descent gets its frame from the call the admission gate
//! selected (`binding_site`), even when `ledger_site` finds no positional-argument slot. One
//! test per cause of the no-site population (A1..A3, A4 as `&x`, B1, B2, C of `no-site/PRICE.md`), the shape
//! checks that keep a descent unframed, and a control that the ledger text of the hop is unchanged.
//! The expected frame has the gate's caller, callee and call span; the slot is not asserted.

use std::collections::BTreeMap;

use petgraph::graph::NodeIndex;

use super::object_literal_arg_tests::parse_files;
use super::trace_frames::{frame_for_descent, Frame};
use super::{
    CodePropertyGraph, CpgNode, FlowConfidence, FlowDoubt, Relation, ReturnFlowMode,
    SameLineOrderView, VarAccess,
};
use crate::ast::ParsedFile;
use crate::call_graph::CallSiteOrigin;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

type Edge = (NodeIndex, NodeIndex, Option<FlowConfidence>);

struct Built {
    files: BTreeMap<String, ParsedFile>,
    cpg: CodePropertyGraph,
}

impl Built {
    fn new(language: Language, ext: &str, files: &[(&str, &str)]) -> Self {
        let files = parse_files(language, files, ext);
        let cpg = CodePropertyGraph::build(&files);
        Self { files, cpg }
    }

    /// Every descent the walk draws from a Variable of `caller` to a Def of `callee`.
    fn descents(&self, caller: &str, callee: &str) -> Vec<Edge> {
        let named = |n: NodeIndex, want: &str| matches!(self.cpg.node(n), CpgNode::Variable { function, .. } if function == want);
        let mut out = Vec::new();
        for from in self.cpg.graph.node_indices().filter(|&n| named(n, caller)) {
            for (to, relation, label, _) in self.cpg.taint_neighbors(from, ReturnFlowMode::On) {
                let def = matches!(
                    self.cpg.node(to),
                    CpgNode::Variable {
                        access: VarAccess::Def,
                        ..
                    }
                );
                if relation != Relation::ReturnFlow && def && named(to, callee) {
                    out.push((from, to, label));
                }
            }
        }
        assert!(
            !out.is_empty(),
            "precondition: {caller} -> {callee} descent edge exists"
        );
        out
    }

    /// The descents whose actual is the bare occurrence of the variable (no field path): the hop
    /// the walk takes from the variable itself, the shape of the no-site population.
    fn bare_descents(&self, caller: &str, callee: &str) -> Vec<Edge> {
        let bare: Vec<_> = self
            .descents(caller, callee)
            .into_iter()
            .filter(|e| {
                matches!(self.cpg.node(e.0), CpgNode::Variable { path, .. } if path.fields.is_empty())
            })
            .collect();
        assert!(
            !bare.is_empty(),
            "precondition: a bare-occurrence descent exists"
        );
        bare
    }

    fn frame(&self, edge: Edge, view: bool) -> Option<Frame> {
        let order = AstOrderView::new(&self.cpg, &self.files);
        let view = view.then_some(&order as &dyn SameLineOrderView);
        frame_for_descent(&self.cpg, view, edge)
    }
}

/// The accepted descent has a frame: the gate's caller, callee and the call's exact bytes.
fn assert_framed(built: &Built, src: &str, call: &str, (caller, callee): (&str, &str)) {
    let start = src
        .find(call)
        .unwrap_or_else(|| panic!("`{call}` not in source"));
    let edges = built.descents(caller, callee);
    let mut framed = 0;
    for edge in edges {
        // The gate accepts the hop only for an Exact label; others are covered by other tests.
        if edge.2 != Some(FlowConfidence::Exact) {
            continue;
        }
        let got = built
            .frame(edge, true)
            .unwrap_or_else(|| panic!("{call}: accepted descent {edge:?} got no frame"));
        assert_eq!(
            (got.caller.name.as_str(), got.callee.name.as_str()),
            (caller, callee)
        );
        assert_eq!(
            (got.site.start_byte, got.site.end_byte),
            (start, start + call.len()),
            "{call}: frame span"
        );
        framed += 1;
    }
    assert!(
        framed > 0,
        "{call}: precondition: an Exact descent edge exists"
    );
}

const A1: &str = "function f(v) { exec(v); }
function entry() {
  const req = acquire();
  f(req.body);
}
";
const A2: &str = "function f(v) { exec(v); }
function entry() {
  const x = acquire();
  const k = 'a';
  f(x[k]);
}
";
const A3: &str = "function f(v) { exec(v); }
function entry() {
  const req = acquire();
  f(req.args.get('a'));
}
";
const A4_C: &str = "void f(int *p) { use(*p); }
void entry(void) {
  int x = acquire();
  f(&x);
}
";
const B1: &str = "package main

type T struct{}

func (t *T) m(v string) { exec(v) }

func entry(t *T) {
	x := acquire()
	t.m(x)
}
";
const B2: &str = "class C:
    def m(self, v):
        run(v)

    def entry(self):
        x = acquire()
        self.m(x)
";
const CC: &str = "function f({ a, b }) { exec(a); exec(b); }
function entry() {
  const o = acquire();
  f({ a: o.first, b: o.second });
}
";

#[test]
fn a1_member_chain_argument_is_framed() {
    let b = Built::new(Language::JavaScript, "js", &[("a", A1)]);
    assert_framed(&b, A1, "f(req.body)", ("entry", "f"));
}

#[test]
fn a2_subscripted_argument_is_framed() {
    let b = Built::new(Language::JavaScript, "js", &[("a", A2)]);
    assert_framed(&b, A2, "f(x[k])", ("entry", "f"));
}

#[test]
fn a3_receiver_of_inner_call_argument_is_framed() {
    let b = Built::new(Language::JavaScript, "js", &[("a", A3)]);
    assert_framed(&b, A3, "f(req.args.get('a'))", ("entry", "f"));
}

#[test]
fn a4_address_of_argument_is_framed() {
    let b = Built::new(Language::C, "c", &[("a", A4_C)]);
    assert_framed(&b, A4_C, "f(&x)", ("entry", "f"));
}

#[test]
fn b1_go_method_callee_is_framed() {
    let b = Built::new(Language::Go, "go", &[("a", B1)]);
    assert_framed(&b, B1, "t.m(x)", ("entry", "m"));
}

#[test]
fn b2_python_class_method_callee_is_framed() {
    let b = Built::new(Language::Python, "py", &[("a", B2)]);
    assert_framed(&b, B2, "self.m(x)", ("entry", "m"));
}

#[test]
fn c_destructured_formal_is_framed() {
    let b = Built::new(Language::JavaScript, "js", &[("a", CC)]);
    assert_framed(&b, CC, "f({ a: o.first, b: o.second })", ("entry", "f"));
}

// ---- shapes that keep a descent unframed ------------------------------------------------------

/// A descent whose argument slot the ledger does find (a bare identifier argument).
const SLOTTED: &str = "function f(v) { exec(v); }
function entry() {
  const t = acquire();
  f(t);
}
";

fn first_exact(b: &Built, caller: &str, callee: &str) -> Edge {
    b.bare_descents(caller, callee)
        .into_iter()
        .find(|e| e.2 == Some(FlowConfidence::Exact))
        .expect("precondition: an Exact descent edge")
}

#[test]
fn a_site_that_is_not_source_origin_gets_no_frame() {
    let mut b = Built::new(Language::JavaScript, "js", &[("a", A1)]);
    let edge = first_exact(&b, "entry", "f");
    assert!(
        b.frame(edge, true).is_some(),
        "control: the Source site is framed"
    );
    for sites in b.cpg.call_graph.callers.values_mut() {
        for site in sites.iter_mut() {
            site.origin = CallSiteOrigin::MacroArg;
        }
    }
    assert!(b.frame(edge, true).is_none());
}

#[test]
fn a_nameonly_descent_gets_no_frame_even_without_a_slot() {
    let b = Built::new(Language::JavaScript, "js", &[("a", A1)]);
    let (from, to, _) = first_exact(&b, "entry", "f");
    assert!(
        b.frame((from, to, Some(FlowConfidence::Exact)), true)
            .is_some(),
        "control"
    );
    let nameonly = Some(FlowConfidence::NameOnly(FlowDoubt::CallNameOnly));
    assert!(b.frame((from, to, nameonly), true).is_none());
    assert!(b.frame((from, to, None), true).is_none());
}

#[test]
fn a_multi_target_site_with_no_slot_gets_no_frame() {
    let b = Built::new(
        Language::JavaScript,
        "js",
        &[
            (
                "a",
                "function entry() {\n  const req = acquire();\n  dup(req.body);\n}\n",
            ),
            ("b", "function dup(p) { exec(p); }\n"),
            ("c", "function dup(q) { exec(q); }\n"),
        ],
    );
    let edges = b.descents("entry", "dup");
    assert!(edges.len() >= 2, "precondition: both dup formals are bound");
    for (from, to, _) in edges {
        // Labelled Exact on purpose: the pool, not the label, makes it unframed.
        let got = b.frame((from, to, Some(FlowConfidence::Exact)), true);
        assert!(got.is_none(), "{to:?}");
    }
}

#[test]
fn a_missing_parsed_view_gets_no_frame_even_for_a_slotless_site() {
    let b = Built::new(Language::JavaScript, "js", &[("a", A1)]);
    let edge = first_exact(&b, "entry", "f");
    assert!(b.frame(edge, true).is_some(), "control");
    assert!(b.frame(edge, false).is_none());
}

#[test]
fn the_ledger_text_of_a_slotless_hop_is_unchanged() {
    // The ledger still finds no site or slot for these hops: O1 adds a frame, never ledger text.
    for (language, ext, src, caller, callee) in [
        (Language::JavaScript, "js", A1, "entry", "f"),
        (Language::JavaScript, "js", A3, "entry", "f"),
        (Language::Go, "go", B1, "entry", "m"),
        (Language::Python, "py", B2, "entry", "m"),
    ] {
        let b = Built::new(language, ext, &[("a", src)]);
        let order = AstOrderView::new(&b.cpg, &b.files);
        let view = Some(&order as &dyn SameLineOrderView);
        for (from, to, _) in b.bare_descents(caller, callee) {
            assert!(
                b.cpg
                    .ledger_site(from, to, Relation::CallDescent, view)
                    .is_none(),
                "{callee}: the ledger line gained site text ({from:?} -> {to:?}, {:?} {:?})",
                b.cpg.node(from),
                b.cpg.node(to)
            );
        }
    }
}
