//! Go A1 (#1089) gates, in process: the same tree built with A1 switched off and on. The off arm
//! (`without_go_literal_writes`) switches off every change of the slice, the literal-write facts and
//! the Go selector-operand descent of the capture collector, so it labels Go as the merge base does
//! (`the_off_arm_is_the_base_capture_collector_too`).
//! - Gates 2 and 3 on the Go truth matrix: edges, defs and uses are identical; a label moves only
//!   `exact -> cfg_incomplete`, `killed -> cfg_incomplete` or `killed@a -> killed@b`; the recall
//!   counters and the receiver ledger's admissions are unchanged and a ledger label equals the
//!   graph's label.
//! - Gate 8 (cache transitions): a downgraded receiver recall edge is refused and restored through
//!   the ledger with its `cfg_incomplete` label, cold, full-hit and partial-hit builds agree, and a
//!   cache written before the version bump is a miss.
//!
//! The programs are parsed, never executed.
use super::field_recall_s2f1_tests::{dataflow_edges, parse_sources};
use super::Producer;
use crate::ast::ParsedFile;
use crate::cpg::{without_go_literal_writes, CodePropertyGraph, FlowConfidence, FlowDoubt};
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};

fn matrix_files() -> BTreeMap<String, ParsedFile> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dfg_truth/go");
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "go") {
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            let source = std::fs::read_to_string(&path).unwrap();
            files.insert(
                name.clone(),
                ParsedFile::parse(&name, &source, Language::Go).unwrap(),
            );
        }
    }
    files
}

fn allowed(before: FlowConfidence, after: FlowConfidence) -> bool {
    use FlowConfidence::{Exact, NameOnly};
    let ci = NameOnly(FlowDoubt::CfgIncomplete);
    before == after
        || matches!(
            (before, after),
            (Exact, _) | (NameOnly(FlowDoubt::Killed { .. }), _) if after == ci
        )
        || matches!(
            (before, after),
            (
                NameOnly(FlowDoubt::Killed { .. }),
                NameOnly(FlowDoubt::Killed { .. })
            )
        )
}

#[test]
fn a1_is_label_only_on_the_truth_matrix_and_moves_labels_in_the_allowed_directions() {
    let (mut moved, mut to_incomplete) = (0usize, 0usize);
    for (file, parsed) in &matrix_files() {
        let off = without_go_literal_writes(|| Producer::file_refs(file, parsed)).into_parts();
        let on = Producer::file_refs(file, parsed).into_parts();
        // Gate 2: raw edge identity, with byte spans.
        assert_eq!(off.edges, on.edges, "{file}: edges");
        assert_eq!(off.defs, on.defs, "{file}: defs");
        assert_eq!(off.uses, on.uses, "{file}: uses");
        assert_eq!(
            off.labels.keys().collect::<Vec<_>>(),
            on.labels.keys().collect::<Vec<_>>(),
            "{file}: labelled pairs"
        );
        // Gate 3: allowed label transitions only; `killed -> exact` is not expected anywhere.
        for (key, before) in &off.labels {
            let after = on.labels[key];
            assert!(
                allowed(*before, after),
                "{file}: {}@{} -> {}@{}: {before:?} -> {after:?}",
                key.0.path,
                key.0.line,
                key.1.path,
                key.1.line
            );
            if *before != after {
                moved += 1;
                to_incomplete +=
                    usize::from(after == FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete));
            }
        }
        assert_eq!(
            off.exact_labels, on.exact_labels,
            "{file}: exact labels (none for Go)"
        );
        // The recall lane admits the same edges; only a ledger label can move, with the graph's.
        let stats = |parts: &crate::data_flow::compact::Parts| {
            parts
                .rd_function_stats
                .values()
                .map(|s| {
                    (
                        s.recall.candidates(),
                        s.recall.max_candidates(),
                        s.recall.functions_capped(),
                        s.recall.receivers_refused(),
                        s.recall.receivers().keys().cloned().collect::<Vec<_>>(),
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(stats(&off), stats(&on), "{file}: recall counters");
        for s in on.rd_function_stats.values() {
            for (key, edge) in s.recall.receivers() {
                let graph = on
                    .labels
                    .iter()
                    .find(|((from, to), _)| {
                        (from.start_byte, from.end_byte, to.start_byte, to.end_byte)
                            == (key.from_start, key.from_end, key.to_start, key.to_end)
                    })
                    .map(|(_, label)| *label);
                assert_eq!(graph, Some(edge.label), "{file}: receiver ledger label");
            }
        }
    }
    // The matrix holds moves (m_lit.go, m_lit2.go, m_closure.go, m_defer.go); a zero is a broken probe.
    assert!(moved > 0 && to_incomplete > 0, "moved {moved}");
}

#[test]
fn a1_changes_no_file_without_a_function_literal() {
    let source =
        "package pkg\n\nfunc f(c bool) int {\n\tx := 1\n\tif c {\n\t\tx = 2\n\t}\n\treturn x\n}\n";
    let parsed = ParsedFile::parse("pkg/f.go", source, Language::Go).unwrap();
    let file = "pkg/f.go".to_string();
    let off = without_go_literal_writes(|| Producer::file_refs(&file, &parsed)).into_parts();
    let on = Producer::file_refs(&file, &parsed).into_parts();
    assert_eq!(off.labels, on.labels);
    assert_eq!(off.edges, on.edges);
}

const RECEIVER_MAIN: &str =
    "package pkg\n\nfunc use(p *B, x string) {\n\tp.f = x\n\tgo func() {\n\t\tp.f = \"\"\n\t}()\n\tp.run()\n}\n";
const FUNC_FIELD: &str = "package pkg\n\ntype A struct{ run func() }\n";
const INT_FIELD: &str = "package pkg\n\ntype A struct{ run int }\n";

fn receiver_label(graph: &CodePropertyGraph) -> Option<FlowConfidence> {
    graph
        .dfg
        .edges()
        .iter()
        .find(|e| e.from.path.to_string() == "p.f" && e.from.line == 4 && e.to.line == 8)
        .and_then(|e| graph.dfg.label(e.from, e.to))
}

/// Gate 8 (d): the downgraded receiver edge (`lit2RecallReceiver`'s shape) is refused when a
/// sibling file declares a func-typed field named like the method and restored when it no longer
/// does; the restored label is the ledger's `cfg_incomplete`, and every build equals a cold build of
/// its tree. Gate 8 (c) and (b) on the same trees: full and partial hits equal cold builds, and a
/// cache whose version predates the bump is a miss.
#[test]
fn downgraded_receiver_edge_survives_refusal_restoration_and_every_cache_route() {
    use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
    let sources = |decl: &str, main: &str| {
        BTreeMap::from([
            ("pkg/decl.go".to_string(), decl.to_string()),
            ("pkg/main.go".to_string(), main.to_string()),
        ])
    };
    let observe = |g: &CodePropertyGraph| {
        (
            receiver_label(g),
            g.dfg_label_stats.dfg_recall_receiver_field_refused,
            dataflow_edges(g),
            g.dfg.rd_function_stats().clone(),
        )
    };
    let incomplete = Some(FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete));
    for (before_decl, after_decl, before_refused) in [
        (FUNC_FIELD, INT_FIELD, true),
        (INT_FIELD, FUNC_FIELD, false),
    ] {
        let before = sources(before_decl, RECEIVER_MAIN);
        let after = sources(after_decl, RECEIVER_MAIN);
        let (before_files, after_files) = (parse_sources(&before), parse_sources(&after));
        let (cold_before, cold_after) = (
            CodePropertyGraph::build(&before_files),
            CodePropertyGraph::build(&after_files),
        );
        let (b, a) = (observe(&cold_before), observe(&cold_after));
        // A1 R downgrades the admitted receiver edge; the refusal removes it.
        assert_eq!(b.0, if before_refused { None } else { incomplete });
        assert_eq!(a.0, if before_refused { incomplete } else { None });
        assert_eq!(b.1, usize::from(before_refused));
        assert_eq!(a.1, usize::from(!before_refused));
        let hashes = compute_file_hashes(&before);
        let dir = tempfile::tempdir().unwrap();
        save_cache(&cold_before, &hashes, false, dir.path()).unwrap();
        let load = || match load_cache(&hashes, false, dir.path()) {
            CacheResult::Hit(loaded) => loaded,
            _ => panic!("cache miss"),
        };
        let loaded = load();
        let full = CodePropertyGraph::build_incremental(
            loaded.call_graph,
            loaded.dfg,
            &BTreeSet::new(),
            &before_files,
            None,
        );
        assert_eq!(observe(&full), b, "full hit");
        // Partial hit, declaring file only: the cached receiver file's edge flips through the ledger.
        let loaded = load();
        let partial = CodePropertyGraph::build_incremental(
            loaded.call_graph,
            loaded.dfg,
            &BTreeSet::from(["pkg/decl.go".to_string()]),
            &after_files,
            None,
        );
        assert_eq!(observe(&partial), a, "partial hit, declaring file only");
        // Partial hit, receiver file only (its labels are rebuilt).
        let loaded = load();
        let edited = sources(before_decl, &format!("{RECEIVER_MAIN}\n"));
        let edited_files = parse_sources(&edited);
        let receiver_only = CodePropertyGraph::build_incremental(
            loaded.call_graph,
            loaded.dfg,
            &BTreeSet::from(["pkg/main.go".to_string()]),
            &edited_files,
            None,
        );
        assert_eq!(
            observe(&receiver_only),
            observe(&CodePropertyGraph::build(&edited_files)),
            "receiver file only"
        );
        // (b) A cache written by the previous version is a miss.
        crate::cpg_cache::dfg_codec_tests::assert_stale_version_miss(&hashes, dir.path());
    }
}

/// Gate 8 (c) on the truth matrix: one edited file with moved labels, cold against full and partial
/// hits of the cache written before the edit.
#[test]
fn truth_matrix_labels_agree_on_cold_full_and_partial_builds() {
    use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
    let files = matrix_files();
    let sources: BTreeMap<String, String> = files
        .iter()
        .map(|(p, f)| (p.clone(), f.source.clone()))
        .collect();
    let observe = |g: &CodePropertyGraph| {
        (
            dataflow_edges(g),
            g.dfg
                .labels()
                .map(|(e, c)| (e.from.to_owned(), e.to.to_owned(), c))
                .collect::<Vec<_>>(),
            g.dfg.rd_function_stats().clone(),
            g.dfg_label_stats.clone(),
        )
    };
    let cold = CodePropertyGraph::build(&files);
    let hashes = compute_file_hashes(&sources);
    let dir = tempfile::tempdir().unwrap();
    save_cache(&cold, &hashes, false, dir.path()).unwrap();
    let CacheResult::Hit(loaded) = load_cache(&hashes, false, dir.path()) else {
        panic!("cache miss");
    };
    let full = CodePropertyGraph::build_incremental(
        loaded.call_graph,
        loaded.dfg,
        &BTreeSet::new(),
        &files,
        None,
    );
    assert_eq!(observe(&full), observe(&cold), "full hit");
    // Shift every line of m_lit2.go (moved labels) and add a function with a literal write.
    let mut edited_sources = sources.clone();
    let lit2 = edited_sources.get_mut("m_lit2.go").unwrap();
    *lit2 = lit2.replacen("package matrix\n", "package matrix\n\n// shifted\n", 1)
        + "\nfunc lit2Added() {\n\tx := 1\n\tgo func() {\n\t\tx = 2\n\t}()\n\tuse(x)\n}\n";
    let edited: BTreeMap<String, ParsedFile> = edited_sources
        .iter()
        .map(|(p, s)| (p.clone(), ParsedFile::parse(p, s, Language::Go).unwrap()))
        .collect();
    let after = compute_file_hashes(&edited_sources);
    let CacheResult::PartialHit {
        cached_call_graph,
        cached_dfg,
        changed_files,
    } = load_cache(&after, false, dir.path())
    else {
        panic!("expected a partial hit");
    };
    assert_eq!(changed_files, BTreeSet::from(["m_lit2.go".to_string()]));
    let partial = CodePropertyGraph::build_incremental(
        cached_call_graph,
        cached_dfg,
        &changed_files,
        &edited,
        None,
    );
    assert_eq!(
        observe(&partial),
        observe(&CodePropertyGraph::build(&edited)),
        "partial hit"
    );
}

/// Review round 1 of #1099, F3: with the Go selector-operand descent of the capture collector off
/// (base capture behaviour), L2 alone refuses an edge whose read lies inside the writing literal:
/// `x := 0; f := func() int { x++; return <read> }; return f()` (a bound and called literal: one
/// that runs in place keeps the base labels). The producer runs on this thread.
#[test]
fn l2_alone_refuses_a_read_inside_the_writing_literal() {
    let types = "type S struct{ F int }\ntype N struct{ In S }\ntype L []S\n\nfunc (L) M() int { return 0 }\nfunc g(int) S { return S{} }\n";
    for read in [
        "a[x].F",
        "g(x).F",
        "(a[x]).F",
        "l[x:].M()",
        "b[x].In.F",
        "a[(x)].F",
    ] {
        let source = format!(
            "package pkg\n\n{types}\nfunc f(a [2]S, b [2]N, l L) int {{\n\tx := 0\n\tf := func() int {{\n\t\tx++\n\t\treturn {read}\n\t}}\n\treturn f()\n}}\n"
        );
        let line = |marker: &str| source.lines().position(|l| l.contains(marker)).unwrap() + 1;
        let (from, to) = (line("x := 0"), line(&format!("return {read}")));
        let parsed = ParsedFile::parse("pkg/a.go", &source, Language::Go).unwrap();
        let file = "pkg/a.go".to_owned();
        let parts =
            crate::cpg::without_go_operands(|| Producer::file_refs(&file, &parsed)).into_parts();
        let alone = parts
            .labels
            .iter()
            .find(|((f, t), _)| f.path.to_string() == "x" && f.line == from && t.line == to)
            .map(|(_, label)| *label);
        assert_eq!(
            alone,
            Some(FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)),
            "{read}"
        );
    }
}

/// Review round 2 of #1099, finding 2: the off arm is the base, the selector-operand descent
/// included. `x := 0; return func() int { x++; return a[x].F }()` reads `x` inside the literal that
/// runs in place: the base's collector stops at the selector and leaves the edge `exact` (wrong: the
/// literal's `x++` runs first), the head's records the capture.
#[test]
fn the_off_arm_is_the_base_capture_collector_too() {
    let source = "package pkg\n\ntype S struct{ F int }\n\nfunc f(a [2]S) int {\n\tx := 0\n\treturn func() int {\n\t\tx++\n\t\treturn a[x].F\n\t}()\n}\n";
    let parsed = ParsedFile::parse("pkg/a.go", source, Language::Go).unwrap();
    let file = "pkg/a.go".to_owned();
    let label = |parts: crate::data_flow::compact::Parts| {
        parts
            .labels
            .iter()
            .find(|((f, t), _)| f.path.to_string() == "x" && f.line == 6 && t.line == 9)
            .map(|(_, label)| *label)
    };
    let off = label(without_go_literal_writes(|| Producer::file_refs(&file, &parsed)).into_parts());
    let on = label(Producer::file_refs(&file, &parsed).into_parts());
    assert_eq!(off, Some(FlowConfidence::Exact));
    assert_eq!(on, Some(FlowConfidence::NameOnly(FlowDoubt::CfgIncomplete)));
}
