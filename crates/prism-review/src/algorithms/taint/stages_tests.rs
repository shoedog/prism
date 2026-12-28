use super::*;
use prism::access_path::AccessPath;
use prism::data_flow::{PathEdge, VarAccessKind};
use prism::finding_confidence::EvidencePath;

fn at(line: usize) -> VarLocation {
    VarLocation {
        file: "a.py".to_string(),
        function: "f".to_string(),
        function_start_line: 1,
        line,
        path: AccessPath::simple("x"),
        start_byte: line,
        end_byte: line + 1,
        kind: VarAccessKind::Def,
    }
}

fn path(from: usize, to: &[usize]) -> FlowPath {
    let edge = |&to: &usize| PathEdge {
        from: Arc::new(at(from)),
        to: Arc::new(at(to)),
    };
    FlowPath {
        edges: to.iter().map(edge).collect(),
        cleansed_for: BTreeSet::new(),
    }
}

fn shape(paths: &[FlowPath]) -> Vec<(usize, Vec<usize>)> {
    let lines = |path: &FlowPath| path.edges.iter().map(|edge| edge.to.line).collect();
    paths
        .iter()
        .map(|path| (path.edges[0].from.line, lines(path)))
        .collect()
}

/// The first part holds every path without its added targets, in order, and no empty path; the
/// second the whole paths that had one, whether the walk or a target seed marked it.
#[test]
fn split_takes_the_added_targets_out_and_appends_the_whole_paths() {
    let mut paths = vec![
        path(1, &[2, 3]),
        path(4, &[5]),
        path(6, &[7, 8]),
        path(9, &[2]),
    ];
    let mut across = EvidencePath::default();
    across.added = true;
    let evidence = FlowEvidence::from_iter([
        ((at(1), at(3)), across.clone()),
        ((at(1), at(2)), EvidencePath::default()),
        ((at(4), at(5)), across),
    ]);
    let added = AddedHops::from([(Arc::new(at(6)), Arc::new(at(7)))]);
    let start = split(&mut paths, 2, &evidence, &added);
    let first = [(1, vec![2]), (6, vec![8]), (9, vec![2])];
    assert_eq!(shape(&paths[..start]), first);
    let whole = [(1, vec![2, 3]), (4, vec![5]), (6, vec![7, 8])];
    assert_eq!(shape(&paths[start..]), whole);
}

/// Nothing added: the paths are untouched and there is no second part.
#[test]
fn split_leaves_paths_without_added_targets_alone() {
    let mut paths = vec![path(1, &[2, 3]), path(4, &[5])];
    let start = split(&mut paths, 1, &FlowEvidence::default(), &AddedHops::new());
    assert_eq!((start, paths.len()), (2, 2));
    assert_eq!(shape(&paths), [(1, vec![2, 3]), (4, vec![5])]);
}

/// One line is a source of the walk and of a target seed, and each has a hop in its first stage
/// that the other has by a wrapped assignment only: neither takes the other's out, and the seed's
/// has no evidence of the walk's.
#[test]
fn split_judges_a_path_by_its_own_traversal() {
    let mut paths = vec![path(1, &[2, 3]), path(1, &[2, 3])];
    let mut across = EvidencePath::default();
    across.added = true;
    let evidence = FlowEvidence::from_iter([
        ((at(1), at(2)), EvidencePath::default()),
        ((at(1), at(3)), across),
    ]);
    let added = AddedHops::from([(Arc::new(at(1)), Arc::new(at(2)))]);
    let start = split(&mut paths, 1, &evidence, &added);
    assert_eq!(shape(&paths[..start]), [(1, vec![2]), (1, vec![3])]);
    assert_eq!(shape(&paths[start..]), [(1, vec![2, 3]), (1, vec![2, 3])]);
    // The hop to 3 is the seed's in the first stage and the walk's in the second.
    let of = |path: usize, edge: usize, second| {
        let evidence = evidence_of(&evidence, &paths[path].edges[edge], second, false, false);
        (evidence.path().crossed_unlabeled, evidence.added())
    };
    assert_eq!(of(0, 0, false), (false, false));
    assert_eq!(of(1, 0, false), (true, false));
    assert_eq!(of(start, 1, true), (false, true));
}

/// A stage knows the sources its own paths and source-line rules gave, with the bytes they start
/// with; a sink without one has no known source.
#[test]
fn a_stage_knows_its_own_sources_only() {
    let line = |line| ("a.py".to_string(), line);
    let mut stage = Stage::default();
    stage.sources.insert(line(9), BTreeSet::from([line(1)]));
    stage.source_spans.insert(line(1), BTreeSet::from([(4, 8)]));
    stage.source_spans.insert(line(2), BTreeSet::from([(5, 6)]));
    stage.inline_source_sinks.extend([line(7), line(9)]);
    stage.unattributed_sinks.insert(line(5));
    let read = |at, spans| (line(at), BTreeSet::from([spans]));
    let by_path_and_inline = Sources::from([read(1, (4, 8)), read(9, (0, 0))]);
    assert_eq!(stage.known_sources(&line(9)), by_path_and_inline);
    assert_eq!(
        stage.known_sources(&line(7)),
        Sources::from([read(7, (0, 0))])
    );
    assert!(stage.known_sources(&line(5)).is_empty());
    assert!(Stage::default().known_sources(&line(9)).is_empty());
}
