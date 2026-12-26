//! The cross-line hop of a wrapped assignment runs after the walk without it: from every seed of
//! the fixtures, what the walk, the flat walk and `taint_reaches` hold without `ValueFeed` edges
//! they hold with them, record for record. `value_feed_stages/` holds the shapes in which a hop
//! inside the ordinary walk moved a record: a second entry into a callee that makes the framed
//! projection fall back (`join.py`, `second_call.py`), one that ends a unanimous return veto of a
//! replay (`veto.py`), one that replaces a replay link by a cheaper one (`cheaper.py`).
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use petgraph::graph::NodeIndex;

use super::super::trace_proofs::with_walk_proofs;
use super::super::{CpgEdge, CpgNode, ReturnFlowMode, SameLineOrderView, Trace};
use crate::finding_confidence::EvidencePath;
use crate::navigation::types::Evidence;
use crate::navigation::{NavigationIndex, NavigationSession};
use crate::reasoning::order::AstOrderView;
use crate::reasoning::seeds::SeedSpec;
use crate::reasoning::taint_reaches::taint_reaches;
use crate::reasoning::types::Reachability;
use crate::repo_loader::load_repo;

/// One fixture directory, indexed without and with the edges (the same nodes and indices).
pub(super) struct Pair {
    pub(super) base: NavigationSession,
    pub(super) head: NavigationSession,
}

impl Pair {
    fn of(dir: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        Self::at(&root.join(dir))
    }

    pub(super) fn at(dir: &Path) -> Self {
        let repo = Arc::new(load_repo(dir).unwrap());
        let session = |keep: bool| {
            let mut index = NavigationIndex::build(&repo);
            index
                .cpg
                .graph
                .retain_edges(|graph, edge| keep || !matches!(graph[edge], CpgEdge::ValueFeed(_)));
            NavigationSession {
                index: Arc::new(index),
                repo: repo.clone(),
            }
        };
        let (base, head) = (session(false), session(true));
        assert!(base.index.cpg.graph.edge_count() < head.index.cpg.graph.edge_count());
        Self { base, head }
    }

    fn variables(&self) -> Vec<NodeIndex> {
        let graph = &self.head.index.cpg.graph;
        let nodes = graph.node_indices();
        nodes
            .filter(|&node| matches!(graph[node], CpgNode::Variable { .. }))
            .collect()
    }

    fn line_of(&self, node: NodeIndex) -> (String, usize) {
        let node = &self.head.index.cpg.graph[node];
        (node.file().to_string(), node.line())
    }
}

/// How the walk runs: with frames (the default), the same without a parsed view, node-keyed with
/// return flow, node-keyed without it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Mode {
    Framed,
    NoView,
    NodeKeyed,
    ReturnFlowOff,
}

pub(super) const MODES: [Mode; 4] = [
    Mode::Framed,
    Mode::NoView,
    Mode::NodeKeyed,
    Mode::ReturnFlowOff,
];

pub(super) fn walk(session: &NavigationSession, root: NodeIndex, mode: Mode) -> Trace {
    let cpg = &session.index.cpg;
    let view = AstOrderView::new(cpg, &session.repo.files);
    let view = (!matches!(mode, Mode::NoView)).then_some(&view as &dyn SameLineOrderView);
    let flow = match mode {
        Mode::ReturnFlowOff => ReturnFlowMode::Off,
        _ => ReturnFlowMode::On,
    };
    let framed = super::super::trace_frames_tests::framed_proofs;
    let proofs = (!matches!(mode, Mode::NodeKeyed)).then(framed);
    with_walk_proofs(proofs, || {
        cpg.taint_trace_nodes_with_mode(&[root], view, flow)
    })
}

/// Every record the walk published, one line each, without what the second stage added.
fn records(trace: &Trace) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let added = |root, node| trace.added.contains(root, node);
    for (&root, frontier) in &trace.frontier_by_root {
        for &node in frontier.iter().filter(|&&node| !added(root, node)) {
            let evidence = EvidencePath::from_trace(trace, root, node);
            out.insert(format!("reached {root:?} {node:?} {evidence:?}"));
        }
    }
    for entry @ (&(root, node), &(parent, _)) in &trace.parents_by_root {
        let hop = trace.data_flow_hops.get(&(parent, node));
        out.insert(format!("parent {entry:?} {hop:?} {root:?}"));
    }
    out.extend(trace.boundary.iter().map(|r| format!("boundary {r:?}")));
    out.extend(trace.cuts.iter().map(|r| format!("cut {r:?}")));
    let warnings = trace.ordering_warnings.iter().enumerate();
    out.extend(warnings.map(|r| format!("ordering {r:?}")));
    let warnings = trace.warnings.iter().enumerate();
    out.extend(warnings.map(|r| format!("warning {r:?}")));
    out.insert(format!("degraded {}", trace.degraded));
    out
}

/// Every added node hangs off the root by hops of the walk that keep the cap and, for a root that
/// is no read of a wrapped value (such a root has the scope of its statement), the gate of the
/// seed line; and every added refusal is of a node the root does not reach. Returns the chains of
/// a framed walk that leave a callee by a call they did not enter.
fn assert_added_chains(session: &NavigationSession, trace: &Trace, framed: bool) -> Vec<String> {
    use super::super::trace_frames_tests::{check_chain, check_returns_enter_their_site};
    let cpg = &session.index.cpg;
    let order = AstOrderView::new(cpg, &session.repo.files);
    let order = Some(&order as &dyn SameLineOrderView);
    let mut wrong = Vec::new();
    for (root, node) in trace.added.nodes() {
        assert!(trace.frontier_by_root[&root].contains(&node));
        if !cpg.feeds_across_lines(root) {
            check_chain(cpg, trace, order, root, node).unwrap();
        }
        if framed {
            let entered = check_returns_enter_their_site(cpg, trace, order, root, node);
            wrong.extend(entered.err());
        }
    }
    for edge in &trace.added.boundary {
        let frontier = &trace.frontier_by_root[&edge.root];
        assert!(frontier.contains(&edge.from) && !frontier.contains(&edge.to));
        assert!(!trace.boundary.contains(edge));
    }
    wrong
}

/// How many records moved, and how the first two begin.
fn brief<'a>(moved: impl Iterator<Item = &'a String>) -> Vec<String> {
    let moved: Vec<_> = moved.collect();
    let start = |record: &&String| record.chars().take(120).collect::<String>();
    let mut out: Vec<_> = moved.iter().take(2).map(start).collect();
    if !moved.is_empty() {
        out.push(format!("{} moved", moved.len()));
    }
    out
}

/// From every variable of `dir`, in every mode: the records of the walk with the edges, but for
/// the added ones, are exactly those of the walk without them. Returns how many roots gain, per
/// mode.
pub(super) fn assert_walk_records_kept(dir: &str) -> [usize; 4] {
    let pair = Pair::of(dir);
    let (mut gained, mut wrong) = ([0; 4], Vec::new());
    for root in pair.variables() {
        for (slot, mode) in MODES.into_iter().enumerate() {
            let (base, head) = (walk(&pair.base, root, mode), walk(&pair.head, root, mode));
            gained[slot] += usize::from(head.frontier().len() > base.frontier().len());
            let (before, after) = (records(&base), records(&head));
            let moved = brief(before.symmetric_difference(&after));
            if !moved.is_empty() {
                wrong.push(format!("{:?} {mode:?}: {moved:?}", pair.line_of(root)));
            }
            // The deepest check runs on the walk with return flow, whose hops it knows.
            if matches!(mode, Mode::Framed | Mode::NodeKeyed) {
                let framed = matches!(mode, Mode::Framed);
                let chains = assert_added_chains(&pair.head, &head, framed);
                wrong.extend(
                    chains
                        .iter()
                        .map(|w| format!("{:?} {w}", pair.line_of(root))),
                );
            }
        }
    }
    assert!(wrong.is_empty(), "{}: {:#?}", wrong.len(), &wrong);
    gained
}

#[test]
fn every_record_of_the_walk_is_kept_on_the_matrix_fixtures() {
    let gained = assert_walk_records_kept("value_feed");
    assert!(gained.iter().all(|&count| count > 0), "{gained:?}");
}

#[test]
fn every_record_of_the_walk_is_kept_on_the_stage_fixtures() {
    let gained = assert_walk_records_kept("value_feed_stages");
    assert!(gained.iter().all(|&count| count > 0), "{gained:?}");
}

/// The flat walk of the default review: the same locations, labels and evidence, and more.
#[test]
fn every_record_of_the_flat_walk_is_kept() {
    for dir in ["value_feed", "value_feed_stages"] {
        assert_flat_records_kept(dir);
    }
}

pub(super) fn assert_flat_records_kept(dir: &str) {
    let pair = Pair::of(dir);
    let mut gained = 0;
    for node in pair.variables() {
        let flat = |session: &NavigationSession| -> BTreeSet<String> {
            let cpg = &session.index.cpg;
            let from = cpg.to_var_location(node).unwrap();
            let (_, labels, evidence) = cpg.dfg_forward_reachable_with_evidence(&from);
            let labels = labels.iter().map(|r| format!("label {r:?}"));
            let evidence = evidence.iter().map(|r| format!("evidence {r:?}"));
            labels.chain(evidence).collect()
        };
        let (before, after) = (flat(&pair.base), flat(&pair.head));
        let lost = brief(before.difference(&after));
        assert!(lost.is_empty(), "{:?}: {lost:#?}", pair.line_of(node));
        gained += usize::from(after.len() > before.len());
    }
    assert!(gained > 0, "{dir}");
}

/// The seed sets of the stage fixtures: the lines marked `seed`, by function and by file.
fn seed_sets() -> Vec<(String, Vec<usize>, usize)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/value_feed_stages");
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&path).unwrap();
        let (mut all, mut here) = (Vec::new(), Vec::new());
        for (at, line) in text.lines().enumerate() {
            if line.starts_with("def ") || line.starts_with("func ") {
                out.push((
                    name.clone(),
                    std::mem::take(&mut here),
                    text.lines().count(),
                ));
            }
            if line.ends_with("seed") {
                here.push(at + 1);
                all.push(at + 1);
            }
        }
        out.push((name.clone(), here, text.lines().count()));
        out.push((name, all, text.lines().count()));
    }
    out.retain(|(_, seeds, _)| !seeds.is_empty());
    out.sort();
    out
}

/// `taint_reaches` without sinks: every item keeps its explanation (`TaintedBy`) and its score.
#[test]
fn every_item_keeps_its_source_and_score() {
    let pair = Pair::of("value_feed_stages");
    let (mut wrong, mut gained) = (Vec::new(), 0);
    for (file, lines, _) in seed_sets() {
        let seeds = seeds_of(&file, &lines);
        let items = |session: &NavigationSession| -> BTreeSet<String> {
            let found = taint_reaches(session, &seeds, None).unwrap();
            let items = found.items.iter();
            items
                .map(|item| serde_json::to_string(item).unwrap())
                .collect()
        };
        let (before, after) = (items(&pair.base), items(&pair.head));
        wrong.extend(brief(before.difference(&after)));
        gained += after.difference(&before).count();
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert!(gained > 0);
}

fn seeds_of(file: &str, lines: &[usize]) -> Vec<SeedSpec> {
    let seed = |&line: &usize| SeedSpec::Loc {
        file: file.to_string(),
        line,
    };
    lines.iter().map(seed).collect()
}

/// `taint_reaches` with every line of the file as a sink: a source that reached a sink keeps its
/// whole answer; a refused sink keeps its reason or is reached.
#[test]
fn every_witness_and_refusal_is_kept() {
    let pair = Pair::of("value_feed_stages");
    let mut wrong = Vec::new();
    for (file, lines, count) in seed_sets() {
        let seeds = seeds_of(&file, &lines);
        for line in 1..=count {
            let sink = seeds_of(&file, &[line]);
            let ask = |session: &NavigationSession| taint_reaches(session, &seeds, Some(&sink));
            let (Ok(base), Ok(head)) = (ask(&pair.base), ask(&pair.head)) else {
                continue;
            };
            for (before, after) in verdicts(&base).into_iter().zip(verdicts(&head)) {
                let (was, is) = (before.0, after.0);
                let kept = match was {
                    Reachability::Reached => before == after,
                    // The witness of a sanitized sink is the one it had.
                    Reachability::Sanitized => is == Reachability::Reached || before == after,
                    Reachability::BoundaryExited => is == Reachability::Reached || before == after,
                    Reachability::NotReached => true,
                };
                if !kept {
                    let (was, is) = (before.1.rsplit_once('}'), after.1.rsplit_once('}'));
                    let end = |half: Option<(&str, &str)>| half.unwrap().1.to_string();
                    wrong.push(format!(
                        "{file}:{lines:?} -> {line}: {:?}{} {:?}{}",
                        before.0,
                        end(was),
                        after.0,
                        end(is)
                    ));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Per sink and source: the verdict and the rest of the answer but for graph indices.
fn verdicts(found: &Evidence) -> Vec<(Reachability, String)> {
    let summary = found.reasoning.as_ref().unwrap();
    let mut out = Vec::new();
    for sink in &summary.per_sink {
        for source in &sink.sources {
            let rest = format!(
                "{:?} {:?} {:?} {:?} {}",
                sink.sink, source.source, source.reason, source.sanitized_by, source.descent_depth
            );
            out.push((source.reachability, rest));
        }
    }
    out
}
