//! Coverage tests of the return-flow certificate (`prove_return_flow`) and of the frame a return
//! leaves (`frame_for_return`), lane 8 I-walk PR 5c: each refusal text of the certificate, and the
//! frame rule's "no frame" answer, are asserted with a proved control beside them.

use std::collections::BTreeMap;

use super::trace_descent_tests::occurrence;
use super::trace_frames::frame_for_return;
use super::trace_frames_tests::Case;
use super::walk_proofs::{prove_return_flow, Verdict};
use super::{CodePropertyGraph, CpgNode, VarAccess};
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

const SRC: &str = "function id(v) { return v; }
function other(w) { return w; }
function entry() {
  const t = acquire();
  const r = id(t);
  exec(r);
}
";

struct Nodes {
    id_return: petgraph::graph::NodeIndex,
    other_return: petgraph::graph::NodeIndex,
    receiver: petgraph::graph::NodeIndex,
    read_of_receiver: petgraph::graph::NodeIndex,
}

fn nodes(case: &Case) -> Nodes {
    Nodes {
        id_return: case.use_(SRC, "return v", 7),
        other_return: case.use_(SRC, "return w", 7),
        receiver: case.def(SRC, "r = id", 0),
        read_of_receiver: case.use_(SRC, "exec(r)", 5),
    }
}

fn reason(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Unknown(reason) => reason,
        other => panic!("expected an unknown verdict, got {other:?}"),
    }
}

#[test]
fn the_control_return_is_proved() {
    let case = Case::js(&[("a", SRC)]);
    let n = nodes(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    assert!(matches!(
        prove_return_flow(&case.cpg, &view, n.id_return, n.receiver),
        Verdict::Proved(_)
    ));
}

#[test]
fn a_receiver_that_is_a_use_is_unknown_no_receiver() {
    let case = Case::js(&[("a", SRC)]);
    let n = nodes(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    assert_eq!(
        reason(prove_return_flow(
            &case.cpg,
            &view,
            n.id_return,
            n.read_of_receiver
        )),
        "no_receiver"
    );
}

#[test]
fn a_node_with_no_function_is_unknown_no_owner() {
    let case = Case::js(&[("a", SRC)]);
    let n = nodes(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let ownerless = case
        .cpg
        .graph
        .node_indices()
        .find(|&i| case.cpg.node_file_fn(i).is_none())
        .expect("a node without a function");
    assert_eq!(
        reason(prove_return_flow(&case.cpg, &view, ownerless, n.receiver)),
        "no_owner"
    );
}

#[test]
fn a_view_without_the_files_is_unknown_no_view() {
    let case = Case::js(&[("a", SRC)]);
    let n = nodes(&case);
    let nothing = BTreeMap::new();
    let empty = AstOrderView::new(&case.cpg, &nothing);
    assert_eq!(
        reason(prove_return_flow(
            &case.cpg,
            &empty,
            n.id_return,
            n.receiver
        )),
        "no_view"
    );
}

#[test]
fn a_view_without_the_callee_file_is_unknown_no_view() {
    // #891: an import-proven route, since a cross-file bare-name hit is NameOnly.
    const CALLEE: &str = "export function id(v) { return v; }\n";
    const CALLER: &str =
        "import { id } from './a';\nfunction entry() {\n  const t = acquire();\n  const r = id(t);\n}\n";
    let both = Case::js(&[("a", CALLEE), ("b", CALLER)]);
    let caller_only = Case::js(&[("b", CALLER)]);
    let from = occurrence(
        &both.cpg,
        CALLEE.find("return v").unwrap() + 7,
        VarAccess::Use,
    );
    let to = both.def(CALLER, "r = id", 0);
    let full = AstOrderView::new(&both.cpg, &both.files);
    assert!(matches!(
        prove_return_flow(&both.cpg, &full, from, to),
        Verdict::Proved(_)
    ));
    let partial = AstOrderView::new(&both.cpg, &caller_only.files);
    assert_eq!(
        reason(prove_return_flow(&both.cpg, &partial, from, to)),
        "no_view"
    );
}

#[test]
fn a_return_of_another_function_is_unknown_no_site() {
    // `entry`'s one assigned call resolves to `id`, not to `other`: no site certifies the hop.
    let case = Case::js(&[("a", SRC)]);
    let n = nodes(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    assert_eq!(
        reason(prove_return_flow(
            &case.cpg,
            &view,
            n.other_return,
            n.receiver
        )),
        "no_site"
    );
}

/// A case whose source may hold a parse error (`Case::js` refuses one).
fn lenient_case(source: &str) -> Case {
    let file = ParsedFile::parse("a.js", source, Language::JavaScript).unwrap();
    let files = BTreeMap::from([("a.js".to_owned(), file)]);
    let cpg = CodePropertyGraph::build(&files);
    Case { files, cpg }
}

#[test]
fn a_call_with_a_parse_error_certifies_nothing() {
    // The same hop, whole-RHS call and all: only the parse error differs from the control.
    let clean = lenient_case(SRC);
    let broken_source = SRC.replace("id(t);", "id(t +);");
    let broken = lenient_case(&broken_source);
    assert_eq!(clean.files["a.js"].parse_error_count, 0);
    assert!(broken.files["a.js"].parse_error_count > 0);
    let hop = |case: &Case, source: &str| {
        let from = case.use_(source, "return v", 7);
        let to = case.def(source, "r = id", 0);
        let view = AstOrderView::new(&case.cpg, &case.files);
        prove_return_flow(&case.cpg, &view, from, to)
    };
    assert!(matches!(hop(&clean, SRC), Verdict::Proved(_)));
    assert_eq!(reason(hop(&broken, &broken_source)), "no_site");
}

#[test]
fn a_hop_that_is_no_proved_return_has_no_frame() {
    let case = Case::js(&[("a", SRC)]);
    let n = nodes(&case);
    let view = AstOrderView::new(&case.cpg, &case.files);
    let frame = frame_for_return(&case.cpg, Some(&view), (n.id_return, n.receiver))
        .expect("the proved return has a frame");
    assert_eq!(frame.callee.name, "id");
    assert!(frame_for_return(&case.cpg, Some(&view), (n.other_return, n.receiver)).is_none());
    assert!(frame_for_return(&case.cpg, None, (n.id_return, n.receiver)).is_none());
    assert!(matches!(
        case.cpg.node(n.receiver),
        CpgNode::Variable { .. }
    ));
}
