//! The kept evidence says what the written-out evidence of before said, and is small (#1335).

use super::*;
use crate::access_path::AccessPath;
use crate::ast::ParsedFile;
use crate::cpg::{CpgContext, ExitWalk, FlowDoubt, ReturnFlowMode, TaintCrossingPolicy};
use crate::data_flow::{FlowPath, VarAccessKind};
use crate::languages::Language;
use crate::reasoning::order::AstOrderView;
use std::path::{Path, PathBuf};

type Written = BTreeMap<(VarLocation, VarLocation), EvidencePath>;

impl CodePropertyGraph {
    /// The forward walk as it was before: a whole witness for every reached node.
    pub(crate) fn dfg_forward_reachable_with_evidence_policy(
        &self,
        from: &VarLocation,
        policy: Option<&TaintCrossingPolicy<'_>>,
    ) -> (
        BTreeSet<VarLocation>,
        BTreeMap<NodeIndex, FlowConfidence>,
        BTreeMap<NodeIndex, EvidencePath>,
    ) {
        let walk = self.flow_walk(from, policy, None);
        let mut evidence = BTreeMap::new();
        for &target in &walk.reached {
            let mut path = EvidencePath::default();
            let (mut at, mut seen) = (target, BTreeSet::new());
            while let Some(&(parent, confidence)) = walk.parents.get(&at) {
                assert!(seen.insert(at), "a way does not come back");
                match confidence {
                    Some(confidence) => path.hops.push(EvidenceHop::DataFlow {
                        from: self.to_var_location(parent).unwrap(),
                        to: self.to_var_location(at).unwrap(),
                        confidence,
                    }),
                    None => path.crossed_unlabeled = true,
                }
                at = parent;
            }
            assert_eq!(self.to_var_location(at).as_ref(), Some(from));
            path.hops.reverse();
            path.added = walk.added.contains(&target);
            path.constructor = walk.constructed.contains(&target);
            evidence.insert(target, path);
        }
        (self.walk_targets(&walk), walk.labels, evidence)
    }

    pub(crate) fn dfg_forward_reachable_with_evidence(
        &self,
        from: &VarLocation,
    ) -> (
        BTreeSet<VarLocation>,
        BTreeMap<NodeIndex, FlowConfidence>,
        BTreeMap<NodeIndex, EvidencePath>,
    ) {
        self.dfg_forward_reachable_with_evidence_policy(from, None)
    }
}

fn parse(files: &[(String, String)]) -> BTreeMap<String, ParsedFile> {
    let parse = |(path, source): &(String, String)| {
        let language = Language::from_path(path)?;
        let parsed = ParsedFile::parse(path, source, language).ok()?;
        Some((path.clone(), parsed))
    };
    files.iter().filter_map(parse).collect()
}

fn read_into(root: &Path, dir: &Path, files: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_into(root, &path, files);
        } else if let Ok(source) = std::fs::read_to_string(&path) {
            let name = path.strip_prefix(root).unwrap().to_string_lossy();
            files.push((name.to_string(), source));
        }
    }
}

/// The programs whose walks have wrapped assignments, constructors, `try` exits, later reads of a
/// line, Go interface returns and calls, each directory on its own.
fn programs() -> Vec<(PathBuf, BTreeMap<String, ParsedFile>)> {
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut dirs: Vec<PathBuf> = [
        "value_feed",
        "value_feed_stages",
        "value_feed_js",
        "taint_try_exit",
        "later_reads",
        "go_interface_returns",
        "js_loops",
    ]
    .map(|name| tests.join("fixtures").join(name))
    .to_vec();
    for entry in std::fs::read_dir(tests.join("taint_parity")).unwrap() {
        dirs.push(entry.unwrap().path());
    }
    dirs.sort();
    let mut programs = Vec::new();
    for dir in dirs.into_iter().filter(|dir| dir.is_dir()) {
        let mut files = Vec::new();
        read_into(&dir, &dir, &mut files);
        let parsed = parse(&files);
        if !parsed.is_empty() {
            programs.push((dir, parsed));
        }
    }
    let files = [("returns.go".to_string(), GO_RETURNS.to_string())];
    programs.push((PathBuf::from("returns.go"), parse(&files)));
    programs
}

/// Two implementers return a list of values through an interface.
const GO_RETURNS: &str = r#"package p
type I interface { M() (int, string) }
type A struct{}
type B struct{}
func (A) M() (int, string) {
    a := "first"
    return 1, a
}
func (B) M() (int, string) {
    b := "second"
    return 2, b + " suffix"
}
func run(i I) string {
    _, result := i.M()
    return result
}
"#;

fn every_line(files: &BTreeMap<String, ParsedFile>) -> Vec<(String, usize)> {
    let lines = |(path, parsed): (&String, &ParsedFile)| {
        let path = path.clone();
        (1..=parsed.source.lines().count()).map(move |line| (path.clone(), line))
    };
    files.iter().flat_map(lines).collect()
}

/// What the flat walk of before gave for the edges of `paths`.
fn written_out(cpg: &CodePropertyGraph, paths: &[&FlowPath]) -> Written {
    let mut written = Written::new();
    for path in paths {
        let from = &*path.edges[0].from;
        let (_, _, evidence) = cpg.dfg_forward_reachable_with_evidence(from);
        for edge in &path.edges {
            let node = cpg.var_node_for_location(&edge.to);
            let witness = node.and_then(|node| evidence.get(&node).cloned());
            let witness = witness.unwrap_or_else(|| EvidencePath::unlabeled_for("taint"));
            written.insert((from.clone(), (*edge.to).clone()), witness);
        }
    }
    written
}

/// What the return walk of before gave: [`EvidencePath::from_trace`] of each reached node.
fn written_out_returns(
    cpg: &CodePropertyGraph,
    sources: &[(String, usize)],
    view: &AstOrderView<'_>,
) -> Written {
    let trace = cpg.taint_trace_lines(sources, ReturnFlowMode::On, None, Some(view));
    let (mut written, mut returns) = (Written::new(), Vec::new());
    for (&root, frontier) in &trace.frontier_by_root {
        let from = cpg.to_var_location(root).unwrap();
        let mut targets = Vec::new();
        for &node in frontier {
            if node == root || cpg.is_later_argument_read(node) {
                continue;
            }
            let Some(to) = cpg.to_var_location(node) else {
                continue;
            };
            let stage = (
                trace.added.constructor(root, node),
                trace.added.contains(root, node),
            );
            match trace.added.go_return(root, node) {
                Some(_) => returns.push((root, to, node)),
                None => targets.push((to, stage, node)),
            }
        }
        targets.sort();
        targets.dedup_by(|left, right| left.0 == right.0);
        for (to, _, node) in targets {
            let witness = EvidencePath::from_trace(&trace, root, node);
            written.insert((from.clone(), to), witness);
        }
    }
    returns.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
    for (root, to, node) in returns {
        let key = (cpg.to_var_location(root).unwrap(), to);
        let witness = || EvidencePath::from_trace(&trace, root, node);
        written.entry(key).or_insert_with(witness);
    }
    written
}

/// Every pair says what its written-out witness says, in each question that has an own answer.
fn assert_same(at: &str, kept: FlowEvidence, written: &Written) {
    assert_eq!(kept.len(), written.len(), "{at}");
    for ((from, to), path) in written {
        let witness = kept.get(from, to).unwrap_or_else(|| panic!("{at}: {to:?}"));
        assert_eq!(format!("{witness:?}"), format!("{path:?}"), "{at}");
        assert_eq!(witness.added(), path.added, "{at}");
        assert_eq!(witness.constructor(), path.constructor, "{at}");
        assert_eq!(witness.has_go_return(), !path.go_return_notes.is_empty());
        let labeled = !path.crossed_unlabeled && !path.hops.is_empty();
        assert_eq!(witness.is_labeled(), labeled, "{at}: {path:?}");
        let exact = path.hops.iter().all(EvidenceHop::is_exact);
        assert_eq!(witness.is_exact(), exact, "{at}: {path:?}");
    }
    // The keys with their bytes, which the identity of a location leaves out.
    assert_eq!(format!("{:?}", kept.into_paths()), format!("{written:?}"));
}

#[test]
fn kept_evidence_equals_the_written_out_evidence() {
    // Pairs by what is special about them; each kind must occur.
    let mut seen = [0usize; 6];
    for (dir, files) in programs() {
        let ctx = CpgContext::build(&files, None);
        let sources = every_line(&files);
        let at = dir.display().to_string();
        let mut more = ExitWalk::EACH.map(|_| Vec::new());
        let (paths, flat) = ctx.taint_forward_cfg_labeled_adding(&sources, None, &mut more);
        let all: Vec<_> = paths.iter().chain(more.iter().flatten()).collect();
        let flat_before = written_out(&ctx.cpg, &all);
        assert_same(&at, flat, &flat_before);
        let view = AstOrderView::new(&ctx.cpg, &files);
        let (_, returns) = ctx
            .cpg
            .taint_forward_cfg_with_return_flow_labeled_with_view(&sources, None, Some(&view));
        let returns_before = written_out_returns(&ctx.cpg, &sources, &view);
        assert_same(&at, returns, &returns_before);
        for path in flat_before.values().chain(returns_before.values()) {
            let kinds = [
                path.hops.len() > 2,
                path.crossed_unlabeled,
                path.added,
                path.constructor,
                !path.go_return_notes.is_empty(),
                !path.hops.iter().all(EvidenceHop::is_exact),
            ];
            for (seen, kind) in seen.iter_mut().zip(kinds) {
                *seen += usize::from(kind);
            }
        }
    }
    assert!(seen.iter().all(|&count| count > 0), "{seen:?}");
}

/// A chain of `count` calls: every line is a source, and reaches each later one through all lines
/// between them.
fn chain(count: usize) -> BTreeMap<String, ParsedFile> {
    let mut source = String::from("def f(q):\n    v0 = q.g(q)\n");
    for n in 1..count {
        source.push_str(&format!("    v{n} = q.g(v{})\n", n - 1));
    }
    parse(&[("chain.py".to_string(), source)])
}

#[test]
fn a_walk_keeps_one_step_for_each_place_it_reaches() {
    let files = chain(60);
    let ctx = CpgContext::build(&files, None);
    let sources = every_line(&files);
    let written = |evidence: FlowEvidence| -> usize {
        let paths = evidence.into_paths();
        paths.values().map(|path| path.hops.len()).sum()
    };
    let (_, flat) = ctx.taint_forward_cfg_labeled(&sources, None);
    let (_, returns) = ctx.taint_forward_cfg_with_return_flow_labeled(&sources, None);
    for evidence in [flat, returns] {
        let (steps, pairs) = (evidence.kept_steps(), evidence.len());
        assert!(pairs > 60 * 60 / 2, "{pairs} pairs");
        assert!(steps <= pairs, "{steps} steps for {pairs} pairs");
        let hops = written(evidence);
        assert!(hops > 10 * steps, "{hops} hops written out, {steps} kept");
    }
}

#[test]
fn the_paths_of_a_run_share_their_locations() {
    let files = chain(60);
    let ctx = CpgContext::build(&files, None);
    let (paths, _) = ctx.taint_forward_cfg_labeled(&every_line(&files), None);
    let ends = paths.iter().flat_map(|path| &path.edges);
    let ends: Vec<_> = ends.flat_map(|edge| [&edge.from, &edge.to]).collect();
    let places: BTreeSet<_> = ends.iter().map(|at| Arc::as_ptr(at)).collect();
    let bytes = |at: &VarLocation| (at.start_byte, at.end_byte);
    let distinct: BTreeSet<_> = ends.iter().map(|at| (&***at, bytes(at))).collect();
    assert_eq!(places.len(), distinct.len());
    assert!(ends.len() > 10 * places.len());
}

/// Two pairs with one identity: the first gives the bytes, the last the witness.
#[test]
fn a_pair_that_is_kept_twice_has_the_first_bytes_and_the_last_witness() {
    let at = |line: usize, byte: usize| VarLocation {
        file: "a.py".to_string(),
        function: "f".to_string(),
        function_start_line: 1,
        line,
        path: AccessPath::simple("x"),
        start_byte: byte,
        end_byte: byte + 1,
        kind: VarAccessKind::Use,
    };
    let hop = |from: &VarLocation, confidence| {
        EvidencePath::from_hops(vec![EvidenceHop::DataFlow {
            from: from.clone(),
            to: at(3, 30),
            confidence,
        }])
    };
    let (first, second) = (at(2, 10), at(2, 20));
    let weak = FlowConfidence::NameOnly(FlowDoubt::SameLine);
    let evidence: FlowEvidence = [
        ((first.clone(), at(3, 30)), hop(&first, weak)),
        (
            (second.clone(), at(3, 31)),
            hop(&second, FlowConfidence::Exact),
        ),
    ]
    .into_iter()
    .collect();
    assert_eq!(evidence.len(), 1);
    let (from, to) = evidence.occurrence(&second, &at(3, 99)).unwrap();
    assert_eq!((from.start_byte, to.start_byte), (10, 30));
    let witness = evidence.get(&first, &at(3, 30)).unwrap();
    assert!(witness.is_labeled() && witness.is_exact());
    assert!(evidence.get(&at(3, 30), &first).is_none());
    assert!(evidence.get(&at(4, 30), &first).is_none());
}

#[test]
fn a_missing_witness_is_unlabeled() {
    let written = |witness: FlowWitness| format!("{witness:?}");
    let mut path = EvidencePath::unlabeled_for("taint");
    assert_eq!(written(FlowWitness::unlabeled()), format!("{path:?}"));
    path.added = true;
    path.constructor = true;
    let constructor = FlowWitness::unlabeled_constructor();
    assert!(constructor.constructor() && constructor.added() && !constructor.is_labeled());
    assert_eq!(written(constructor), format!("{path:?}"));
}

/// Ways that no program of the tests has: two noted returns on one way, and a node without a way
/// back to the root.
#[test]
fn an_unusual_way_of_a_trace_is_kept_as_it_is_written_out() {
    let files = chain(3);
    let ctx = CpgContext::build(&files, None);
    let nodes: Vec<_> = (2..=4)
        .flat_map(|line| ctx.cpg.nodes_at("chain.py", line))
        .filter(|&node| ctx.cpg.to_var_location(node).is_some())
        .collect();
    let &[root, first, second, lost, ..] = &nodes[..] else {
        panic!("{nodes:?}");
    };
    let mut trace = Trace::default();
    for (parent, node, note) in [(root, first, "first"), (first, second, "second")] {
        let way = (parent, Relation::ReturnFlow);
        trace.parents_by_root.insert((root, node), way);
        trace
            .go_return_hops
            .insert((parent, node), note.to_string());
    }
    let from = ctx.cpg.to_var_location(root).unwrap();
    let mut keeper = EvidenceKeeper::default();
    let mut steps = TraceSteps::default();
    let mut written = Written::new();
    for node in [second, lost] {
        let to = ctx.cpg.to_var_location(node).unwrap();
        keeper.keep_trace(&ctx.cpg, &trace, (root, node), (&from, &to), &mut steps);
        let path = EvidencePath::from_trace(&trace, root, node);
        written.insert((from.clone(), to), path);
    }
    let notes = |path: &EvidencePath| path.go_return_notes.len();
    assert_eq!(written.values().map(notes).sum::<usize>(), 2);
    assert!(written.values().all(|path| path.crossed_unlabeled));
    assert_same("by hand", keeper.finish(), &written);
}
