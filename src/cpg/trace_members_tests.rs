//! The member tag in the walk's plumbing (slice K1): where it is active, its published cut, the
//! cap, and the fallback replay. The rule's own rows are `tests/reasoning/keyed_*`.

use std::collections::BTreeSet;

use petgraph::graph::NodeIndex;

use super::object_literal_arg_tests::parse_files;
use super::trace_frames::{FrameKey, Stacks};
use super::trace_frames_fallback_tests::framed_pass_falls_back;
use super::trace_frames_tests::Case;
use super::trace_members::{MemberTags, TagId, TAG_CAP};
use super::walk_proofs::member::Keys;
use super::{CodePropertyGraph, CpgNode, LossReason, SameLineOrderView, Trace, VarAccess};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;

fn python(source: &str) -> Case {
    let files = parse_files(Language::Python, &[("a", source)], "py");
    let cpg = CodePropertyGraph::build(&files);
    Case { files, cpg }
}

/// The variable node of `path` (its base, then one `[]` per subscript) on the line of `marker`.
fn node(case: &Case, source: &str, marker: &str, path: &str, access: VarAccess) -> NodeIndex {
    let line = source[..source.find(marker).unwrap()].matches('\n').count() + 1;
    case.cpg
        .nodes_at("a.py", line)
        .into_iter()
        .find(|&n| {
            matches!(case.cpg.node(n), CpgNode::Variable { path: p, access: a, .. }
                if *a == access && format!("{}{}", p.base, p.fields.concat()) == path)
        })
        .unwrap_or_else(|| panic!("no {access:?} {path} at {marker}"))
}

const SIBLING: &str = "def t(s):\n    d = {}\n    d[\"a\"] = s\n    f(d)\n\ndef f(p):\n    \
                       sink(p[\"b\"])\n    keep(p[\"a\"])\n";

fn cuts(trace: &Trace) -> Vec<NodeIndex> {
    trace
        .cuts
        .iter()
        .filter(|cut| cut.reason == LossReason::MemberDiverges)
        .map(|cut| cut.to)
        .collect()
}

#[test]
fn the_framed_walk_cuts_the_other_key_and_publishes_the_reason() {
    let case = python(SIBLING);
    let root = node(&case, SIBLING, "d[\"a\"]", "d[]", VarAccess::Def);
    let other = node(&case, SIBLING, "sink", "p", VarAccess::Use);
    let same = node(&case, SIBLING, "keep", "p", VarAccess::Use);
    let head = case.walk(true, true, &[root]);
    assert_eq!(cuts(&head), [other]);
    assert!(!head.frontier_by_root[&root].contains(&other));
    assert!(head.frontier_by_root[&root].contains(&same));
    assert_eq!(LossReason::MemberDiverges.to_string(), "member_diverges");
}

#[test]
fn no_tag_in_the_node_keyed_walk_or_without_the_parsed_files() {
    let case = python(SIBLING);
    let root = node(&case, SIBLING, "d[\"a\"]", "d[]", VarAccess::Def);
    let other = node(&case, SIBLING, "sink", "p", VarAccess::Use);
    for (framed, view) in [(false, true), (true, false)] {
        let trace = case.walk(framed, view, &[root]);
        assert!(cuts(&trace).is_empty(), "framed={framed} view={view}");
        assert!(trace.frontier_by_root[&root].contains(&other));
    }
}

/// Another arrival with the whole value wins over the cut, which is then not published.
#[test]
fn a_whole_arrival_supersedes_the_cut() {
    let source = "def t(s):\n    d = {}\n    d[\"a\"] = s\n    f(d)\n    f(s)\n\ndef f(p):\n    \
                  sink(p[\"b\"])\n";
    let case = python(source);
    let root = node(&case, source, "def t", "s", VarAccess::Def);
    let other = node(&case, source, "sink", "p", VarAccess::Use);
    let trace = case.walk(true, true, &[root]);
    assert!(trace.frontier_by_root[&root].contains(&other));
    assert!(cuts(&trace).is_empty());
}

fn keys(names: &[&str]) -> Keys {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_cap_widens_to_the_whole_value() {
    let mut tags = MemberTags::default();
    let node = NodeIndex::new(3);
    let ids: BTreeSet<TagId> = (0..TAG_CAP)
        .map(|i| tags.admit(node, keys(&[&format!("k{i}")])))
        .collect();
    assert_eq!(ids.len(), TAG_CAP);
    assert!(!ids.contains(&TagId::WHOLE));
    assert_eq!(tags.admit(node, keys(&["one more"])), TagId::WHOLE);
    // A tag the node already holds stays, and another node has its own budget.
    assert!(ids.contains(&tags.admit(node, keys(&["k0"]))));
    assert_ne!(
        tags.admit(NodeIndex::new(4), keys(&["one more"])),
        TagId::WHOLE
    );
}

#[test]
fn only_a_cut_every_state_of_the_source_agrees_on_is_unanimous() {
    let mut tags = MemberTags::default();
    let (from, to, other) = (NodeIndex::new(1), NodeIndex::new(2), NodeIndex::new(5));
    let a = tags.admit(from, keys(&["a"]));
    let b = tags.admit(from, keys(&["b"]));
    let key = |tag| -> FrameKey { (from, Stacks::ROOT, false, tag) };
    tags.note_cut((from, to), a);
    tags.note_cut((from, other), a);
    tags.note_cut((from, other), b);
    let hops = |states: &[FrameKey]| tags.unanimous(states.iter());
    assert_eq!(hops(&[key(a)]), BTreeSet::from([(from, to), (from, other)]));
    assert_eq!(hops(&[key(a), key(b)]), BTreeSet::from([(from, other)]));
    assert!(hops(&[key(a), key(TagId::WHOLE)]).is_empty());
}

/// A root whose framed pass falls back (the tagged arrival claims `p`, the whole one leads
/// further) keeps every line the node-keyed walk reached, except a unanimous cut.
#[test]
fn a_fallback_root_keeps_only_unanimous_member_cuts() {
    let source = "def t(s):\n    d = {}\n    d[\"a\"] = s\n    f(d)\n    g(d)\n    e = s\n    \
                  h = e\n    f(h)\n\ndef f(p):\n    sink(p[\"b\"])\n\ndef g(q):\n    \
                  other(q[\"b\"])\n";
    let case = python(source);
    let root = node(&case, source, "def t", "s", VarAccess::Def);
    let view = AstOrderView::new(&case.cpg, &case.files);
    assert!(
        framed_pass_falls_back(
            &case.cpg,
            Some(&view as &dyn SameLineOrderView),
            root,
            &BTreeSet::new()
        ),
        "precondition: the root falls back"
    );
    let trace = case.walk(true, true, &[root]);
    let mixed = node(&case, source, "sink", "p", VarAccess::Use);
    let unanimous = node(&case, source, "other", "q", VarAccess::Use);
    assert!(trace.frontier_by_root[&root].contains(&mixed));
    assert!(!trace.frontier_by_root[&root].contains(&unanimous));
    assert_eq!(cuts(&trace), [unanimous]);
}
