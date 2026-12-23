//! The add-only cross-line hop of a wrapped assignment (stmt-span S2-min, Refs #1093), end to end:
//! the taint walk and the flat taint of the default review over `tests/fixtures/value_feed/`.
//! `rows.tsv` holds, per fixture function `r_<row>`, the verdict before the hop (`base_*`) and the
//! expected one. A row where the two differ is RED without the hop; every other row is a control.
use crate::common::*;
use prism::cpg::CpgEdge;
use prism::navigation::types::Reachability;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::repo_loader::load_repo;
use std::path::Path;
use std::sync::{Arc, OnceLock};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/value_feed");

struct Row {
    file: String,
    row: String,
    base: [char; 2], // walk, flat
    want: [char; 2],
    source: usize,
    sink: usize,
}

/// The seed (first `source()` line) and the sink (last `sink(` line) of `r_<row>`.
fn lines_of(text: &str, row: &str) -> (usize, usize) {
    let opens = |line: &str| {
        ["def ", "async def ", "func "]
            .iter()
            .find_map(|kw| line.strip_prefix(kw))
            .map(|rest| rest.split('(').next().unwrap_or("").to_string())
    };
    let mut inside = false;
    let (mut source, mut sink) = (0, 0);
    for (at, line) in text.lines().enumerate() {
        if let Some(name) = opens(line) {
            inside = name == format!("r_{row}");
        }
        if inside && source == 0 && line.contains("source()") {
            source = at + 1;
        }
        if inside && line.contains("sink(") {
            sink = at + 1;
        }
    }
    assert!(source > 0 && sink > 0, "row {row}: no source or sink");
    (source, sink)
}

fn rows() -> Vec<Row> {
    let read = |name: &str| std::fs::read_to_string(Path::new(DIR).join(name)).unwrap();
    let texts: BTreeMap<_, _> = ["m.py", "extra.py", "m.go", "extra.go"]
        .into_iter()
        .map(|name| (name.to_string(), read(name)))
        .collect();
    let rows: Vec<_> = read("rows.tsv")
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<_> = line.split('\t').collect();
            let verdict = |at: usize| cells[at].chars().next().unwrap();
            let (source, sink) = lines_of(&texts[cells[0]], cells[1]);
            Row {
                file: cells[0].to_string(),
                row: cells[1].to_string(),
                base: [verdict(3), verdict(5)],
                want: [verdict(4), verdict(6)],
                source,
                sink,
            }
        })
        .collect();
    assert_eq!(rows.len(), 115, "row count");
    rows
}

/// The walk's verdict and the flat review's, for every row, over one index and one review context.
fn verdicts(rows: &[Row]) -> Vec<[char; 2]> {
    let repo = Arc::new(load_repo(Path::new(DIR)).unwrap());
    let session = NavigationSession {
        index: Arc::new(NavigationIndex::build(&repo)),
        repo: repo.clone(),
    };
    let ctx = CpgContext::build(&repo.files, None);
    rows.iter()
        .map(|row| {
            let seed = |line| SeedSpec::Loc {
                file: row.file.clone(),
                line,
            };
            let walk = taint_reaches(&session, &[seed(row.source)], Some(&[seed(row.sink)]))
                .unwrap()
                .reasoning
                .unwrap()
                .reachability;
            let diff = DiffInput {
                files: vec![DiffInfo {
                    file_path: row.file.clone(),
                    modify_type: ModifyType::Modified,
                    diff_lines: [row.source].into(),
                }],
            };
            let result = algorithms::run_slicing(
                &ctx,
                &diff,
                &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
            )
            .unwrap();
            let flat = result.blocks.iter().any(|block| {
                block
                    .file_line_map
                    .get(&row.file)
                    .is_some_and(|lines| lines.contains_key(&row.sink))
            });
            let letter = |reached| if reached { 'R' } else { 'N' };
            [letter(walk == Some(Reachability::Reached)), letter(flat)]
        })
        .collect()
}

fn mismatches(keep: impl Fn(&Row, usize) -> bool) -> Vec<String> {
    static GOT: OnceLock<Vec<[char; 2]>> = OnceLock::new();
    let rows = rows();
    let got = GOT.get_or_init(|| verdicts(&rows));
    let mut out = Vec::new();
    for (row, got) in rows.iter().zip(got) {
        for (at, mode) in ["walk", "flat"].into_iter().enumerate() {
            if keep(row, at) && got[at] != row.want[at] {
                out.push(format!(
                    "{} {} {mode}: want {} got {}",
                    row.file, row.row, row.want[at], got[at]
                ));
            }
        }
    }
    out
}

#[test]
fn test_value_feed_covered_rows_cross_the_line() {
    let wrong = mismatches(|row, at| row.base[at] != row.want[at]);
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

/// Control: one-line rows, refused shapes and in-repo calls keep the verdict they had.
#[test]
fn test_value_feed_control_every_other_row_keeps_its_verdict() {
    let wrong = mismatches(|row, at| row.base[at] == row.want[at]);
    assert!(wrong.is_empty(), "{}: {wrong:#?}", wrong.len());
}

fn sink_lines(path: &str, language: Language, source: &str, diff_line: usize) -> BTreeSet<usize> {
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    let files = BTreeMap::from([(path.to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: [diff_line].into(),
        }],
    };
    algorithms::run_slicing_compat(
        &files,
        &diff,
        &SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint),
        None,
    )
    .unwrap()
    .findings
    .iter()
    .filter(|finding| finding.category.as_deref() == Some("taint_sink"))
    .map(|finding| finding.line)
    .collect()
}

const REVIEW: &str = r#"import os
from flask import request


def wrapped():
    name = request.args.get("name")
    command = "ls {} {}".format(
        "-l",
        name,
    )
    os.system(command)


def clean():
    name = request.args.get("name")
    command = "ls {}".format(
        "-l",
    ); log(name)
    os.system(command)
"#;

#[test]
fn test_value_feed_python_wrapped_command_is_a_sink_finding() {
    assert!(sink_lines("a.py", Language::Python, REVIEW, 6).contains(&11));
}

/// Control: the second statement on the wrapped call's last line reads the source.
#[test]
fn test_value_feed_python_control_neighbour_statement_is_no_sink_finding() {
    assert!(!sink_lines("a.py", Language::Python, REVIEW, 15).contains(&19));
}

/// Control: the other languages keep the line rule (S2-min is Python and Go).
#[test]
fn test_value_feed_control_other_languages_keep_the_line_rule() {
    let javascript = "const cp = require('child_process');\nfunction f(req) {\n  const name = req.query.name;\n  const command = wrap(\n    name,\n  );\n  cp.exec(command);\n}\n";
    assert!(!sink_lines("a.js", Language::JavaScript, javascript, 3).contains(&7));
    let c = "void f(void) {\n  char *name = getenv(\"N\");\n  char *command = wrap(\n    name\n  );\n  system(command);\n}\n";
    assert!(!sink_lines("a.c", Language::C, c, 2).contains(&6));
}

const SANITIZED: &str = "\
import html


def one_line(user):
    safe = html.escape(user)
    render(safe)


def wrapped(user):
    safe = html.escape(
        user,
    )
    render(safe)


def second_route(user):
    safe = html.escape(
        user,
    )
    safe += pad(
        user,
    )
    render(safe)
";

/// A wrapped sanitizer call reads as its one-line twin does, and a second wrapped route around it
/// is still a route.
#[test]
fn test_value_feed_python_wrapped_sanitizer_is_a_sanitizer() {
    let dir = tempfile::TempDir::new().unwrap();
    std::fs::write(dir.path().join("a.py"), SANITIZED).unwrap();
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let session = NavigationSession {
        index: Arc::new(NavigationIndex::build(&repo)),
        repo,
    };
    let verdict = |source, sink| {
        let seed = |line| SeedSpec::Loc {
            file: "a.py".to_string(),
            line,
        };
        let found = taint_reaches(&session, &[seed(source)], Some(&[seed(sink)])).unwrap();
        found.reasoning.unwrap().reachability
    };
    assert_eq!(verdict(4, 6), Some(Reachability::Sanitized), "control");
    assert_eq!(verdict(9, 13), Some(Reachability::Sanitized));
    assert_eq!(verdict(16, 23), Some(Reachability::Reached));
}

const STAGES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/tests/fixtures/value_feed_stages"
);

fn stage_text(file: &str) -> String {
    std::fs::read_to_string(Path::new(STAGES).join(file)).unwrap()
}

/// The lines of `text` that carry the comment `mark`; with `within`, those of that function only.
fn marked(text: &str, within: Option<&str>, mark: &str) -> Vec<usize> {
    let mut current = String::new();
    let mut out = Vec::new();
    for (at, line) in text.lines().enumerate() {
        if let Some(rest) = ["def ", "func "].iter().find_map(|k| line.strip_prefix(k)) {
            current = rest.split('(').next().unwrap().to_string();
        }
        let comment = line.rsplit_once("# ").or_else(|| line.rsplit_once("// "));
        if within.is_none_or(|name| name == current) && comment.is_some_and(|c| c.1 == mark) {
            out.push(at + 1);
        }
    }
    assert!(!out.is_empty(), "no `{mark}` in {within:?}");
    out
}

fn stage_session() -> &'static NavigationSession {
    static SESSION: OnceLock<NavigationSession> = OnceLock::new();
    SESSION.get_or_init(|| {
        let repo = Arc::new(load_repo(Path::new(STAGES)).unwrap());
        NavigationSession {
            index: Arc::new(NavigationIndex::build(&repo)),
            repo,
        }
    })
}

/// The verdict of `nav taint-reaches` from the line marked `seed` to the line marked `sink`.
fn stage_verdict(file: &str, within: Option<&str>, sink: &str) -> Reachability {
    let text = stage_text(file);
    let at = |mark| SeedSpec::Loc {
        file: file.to_string(),
        line: marked(&text, within, mark)[0],
    };
    let found = taint_reaches(stage_session(), &[at("seed")], Some(&[at(sink)])).unwrap();
    found.reasoning.unwrap().reachability.unwrap()
}

/// A seed on a continuation line has the statement scope of the assignment it feeds: the wrapped
/// form reaches what its one-line twin reaches, and no earlier or exclusive read. The read after a
/// Python store in the other arm is reached in both forms: today's scan for the statement of an
/// `else` line, not this hop.
#[test]
fn test_value_feed_a_continuation_line_seed_has_the_scope_of_its_statement() {
    use Reachability::{NotReached, Reached};
    let mut wrong = Vec::new();
    for (file, wrapped, one_line, earlier) in [
        (
            "seed_scope.py",
            "wrapped_earlier",
            "one_line_earlier",
            NotReached,
        ),
        (
            "seed_scope.py",
            "wrapped_read_before",
            "one_line_read_before",
            NotReached,
        ),
        (
            "seed_scope.py",
            "wrapped_read_after",
            "one_line_read_after",
            Reached,
        ),
        ("seed_scope.py", "wrapped_loop", "one_line_loop", Reached),
        (
            "seed_scope.go",
            "wrappedEarlier",
            "oneLineEarlier",
            NotReached,
        ),
        (
            "seed_scope.go",
            "wrappedReadBefore",
            "oneLineReadBefore",
            NotReached,
        ),
        (
            "seed_scope.go",
            "wrappedReadAfter",
            "oneLineReadAfter",
            NotReached,
        ),
        ("seed_scope.go", "wrappedLoop", "oneLineLoop", Reached),
    ] {
        for name in [wrapped, one_line] {
            for (mark, want) in [("sink", earlier), ("later", Reached)] {
                let got = stage_verdict(file, Some(name), mark);
                if got != want {
                    wrong.push(format!("{file} {name} {mark}: want {want:?} got {got:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A continuation line whose statement the control-flow graph does not hold has no scope, and takes
/// no cross-line hop: also in a repository whose graph has no control-flow edge at all.
#[test]
fn test_value_feed_a_seed_without_a_statement_scope_takes_no_hop() {
    let literal = "package a\n\nfunc outer(src string) {\n\tfunc(src string) {\n\t\tt := (\n\t\t\tsrc)\n\t\tprintln(t)\n\t}(src)\n}\n";
    let two_statements = "package a\n\nfunc other() {\n\ta := 1\n\tprintln(a)\n}\n";
    for (second, edges) in [(None, false), (Some(two_statements), true)] {
        let dir = tempfile::TempDir::new().unwrap();
        std::fs::write(dir.path().join("a.go"), literal).unwrap();
        if let Some(text) = second {
            std::fs::write(dir.path().join("b.go"), text).unwrap();
        }
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let index = Arc::new(NavigationIndex::build(&repo));
        assert_eq!(index.cpg().has_cfg_edges(), edges);
        let feeds = |edge: &CpgEdge| matches!(edge, CpgEdge::ValueFeed(_));
        assert!(index.cpg().graph.edge_weights().any(feeds));
        let session = NavigationSession { index, repo };
        let at = |line| {
            let file = "a.go".to_string();
            [SeedSpec::Loc { file, line }]
        };
        let found = taint_reaches(&session, &at(6), Some(&at(7))).unwrap();
        let verdict = found.reasoning.unwrap().reachability;
        assert_eq!(verdict, Some(Reachability::NotReached), "{edges}");
    }
}

/// Two reads in one sanitizer argument are two hops through one sanitizer.
#[test]
fn test_value_feed_two_reads_in_one_sanitizer_argument_stay_sanitized() {
    let verdict = |name| stage_verdict("sanitizer.py", Some(name), "sink");
    assert_eq!(
        verdict("first_on_the_target_line"),
        Reachability::Sanitized,
        "one read on the target's line"
    );
    assert_eq!(
        verdict("both_wrapped"),
        Reachability::Sanitized,
        "both reads on lines of their own"
    );
}

/// A comment before the argument is no argument: the value is still the sanitizer's first one.
#[test]
fn test_value_feed_a_comment_before_the_argument_keeps_the_sanitizer() {
    let verdict = |name| stage_verdict("sanitizer.py", Some(name), "sink");
    assert_eq!(verdict("no_comment"), Reachability::Sanitized, "control");
    assert_eq!(verdict("comment_first"), Reachability::Sanitized);
}

/// A helper the ordinary walk entered with the raw value and a wrapped assignment enters again:
/// the verdict is the one-line twin's, and the witness goes through the wrapped value, in by the
/// call it leaves by, not through the raw value of the other call.
#[test]
fn test_value_feed_a_helper_entered_twice_reads_as_its_one_line_twin() {
    use Reachability::{Reached, Sanitized};
    let mut wrong = Vec::new();
    let text = stage_text("helper_twice.py");
    for (name, want) in [
        ("sanitized_one_line", Sanitized),
        ("sanitized_wrapped", Sanitized),
        ("plain_one_line", Reached),
        ("plain_wrapped", Reached),
        ("deeper_one_line", Reached),
        ("deeper_wrapped", Reached),
    ] {
        let at = |mark| marked(&text, Some(name), mark)[0];
        let seed = |line| SeedSpec::Loc {
            file: "helper_twice.py".to_string(),
            line,
        };
        let sinks = [seed(at("sink"))];
        let found = taint_reaches(stage_session(), &[seed(at("seed"))], Some(&sinks)).unwrap();
        let got = found.reasoning.unwrap().reachability.unwrap();
        if got != want {
            wrong.push(format!("{name}: want {want:?} got {got:?}"));
        }
        let lines: Vec<_> = found
            .graph
            .iter()
            .flat_map(|graph| &graph.nodes)
            .map(|node| node.location.start_line)
            .collect();
        let raw = lines.contains(&at("raw"));
        if raw || (want == Reached && !lines.contains(&at("value"))) {
            wrong.push(format!("{name}: witness lines {lines:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Control: a route around the sanitizer is still a route.
#[test]
fn test_value_feed_control_a_route_around_the_sanitizer_is_reached() {
    let got = stage_verdict("sanitizer.py", Some("second_route"), "sink");
    assert_eq!(got, Reachability::Reached);
}

/// What the ordinary hops reach stays reached when a wrapped assignment feeds the same callees,
/// and what only the wrapped assignment feeds is reached too.
#[test]
fn test_value_feed_ordinary_sinks_survive_a_wrapped_route_into_the_same_callee() {
    let mut wrong = Vec::new();
    for (file, marks) in [
        ("join.py", &["ordinary"][..]),
        ("second_call.py", &["ordinary", "added"]),
        ("veto.py", &["ordinary"]),
        ("cheaper.py", &["ordinary", "added"]),
    ] {
        for mark in marks {
            let got = stage_verdict(file, None, mark);
            if got != Reachability::Reached {
                wrong.push(format!("{file} {mark}: {got:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The same through `--algorithm taint --taint-return-flow`: the finding stays.
#[test]
fn test_value_feed_return_flow_findings_survive_a_wrapped_route() {
    for file in ["join.py", "second_call.py"] {
        let text = stage_text(file);
        let parsed = ParsedFile::parse(file, &text, Language::Python).unwrap();
        let files = BTreeMap::from([(file.to_string(), parsed)]);
        let ctx = CpgContext::build(&files, None);
        let config = algorithms::taint::TaintConfig {
            sources: vec![(file.to_string(), marked(&text, None, "seed")[0])],
            taint_from_diff: false,
            return_flow: true,
            ..Default::default()
        };
        let result = algorithms::taint::slice(&ctx, &DiffInput { files: vec![] }, &config).unwrap();
        let lines: BTreeSet<_> = result
            .findings
            .iter()
            .filter(|finding| finding.category.as_deref() == Some("taint_sink"))
            .map(|finding| finding.line)
            .collect();
        let want = marked(&text, None, "ordinary")[0] + 1;
        assert!(
            lines.contains(&want),
            "{file}: no sink at {want}: {lines:?}"
        );
    }
}

/// An item two seeds reach is explained by the seed the ordinary hops connect it to, at the
/// distance they give, whatever a wrapped assignment adds.
#[test]
fn test_value_feed_an_item_keeps_its_source_and_score() {
    use prism::navigation::types::{Reason, SymbolRef};
    use prism::reasoning::types::ReasoningReason;
    let text = stage_text("sources.py");
    // (function, the edges from `a` to `t`)
    for (name, edges) in [("shorter_route", 6.0), ("equal_route", 2.0)] {
        let seed = |line| SeedSpec::Loc {
            file: "sources.py".to_string(),
            line,
        };
        let seeds: Vec<_> = marked(&text, Some(name), "seed")
            .into_iter()
            .map(seed)
            .collect();
        let found = taint_reaches(stage_session(), &seeds, None).unwrap();
        let explained: Vec<_> = found
            .items
            .iter()
            .filter(|item| {
                matches!(&item.symbol, Some(SymbolRef::Variable { path, access, .. })
                    if path == "t" && access == "def")
            })
            .map(|item| match &item.why[..] {
                [Reason::Reasoning(ReasoningReason::TaintedBy {
                    source: SymbolRef::Variable { path, .. },
                    ..
                })] => (path.clone(), item.score),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            explained,
            [("a".to_string(), 1.0 / (1.0 + edges))],
            "{name}"
        );
    }
}

/// One fixture file as a context, without and with the edges of the wrapped assignments.
fn with_and_without(dir: &str, file: &str, check: impl Fn(&CpgContext, &CpgContext)) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let text = std::fs::read_to_string(root.join(dir).join(file)).unwrap();
    let language = match file.ends_with(".go") {
        true => Language::Go,
        false => Language::Python,
    };
    let parsed = ParsedFile::parse(file, &text, language).unwrap();
    let files = BTreeMap::from([(file.to_string(), parsed)]);
    let (mut base, head) = (
        CpgContext::build(&files, None),
        CpgContext::build(&files, None),
    );
    let wrapped = |edge: &CpgEdge| matches!(edge, CpgEdge::ValueFeed(_));
    let graph = &mut base.cpg.graph;
    graph.retain_edges(|graph, edge| !wrapped(&graph[edge]));
    assert!(base.cpg.graph.edge_count() < head.cpg.graph.edge_count());
    check(&base, &head);
}

/// The findings of the taint algorithm from the lines `sources`, each with its evidence.
fn findings(ctx: &CpgContext, file: &str, sources: &[usize], return_flow: bool) -> Vec<String> {
    let config = algorithms::taint::TaintConfig {
        sources: sources.iter().map(|&at| (file.to_string(), at)).collect(),
        taint_from_diff: false,
        extra_sinks: vec!["sink".to_string()],
        return_flow,
        ..Default::default()
    };
    let result = algorithms::taint::slice(ctx, &DiffInput { files: vec![] }, &config).unwrap();
    assert_eq!(result.findings.len(), result.evidence.len());
    let both = result.findings.iter().zip(&result.evidence);
    both.map(|finding| format!("{finding:?}")).collect()
}

/// Every finding without the edges is there with them, word for word and with its evidence: the
/// source it names, its severity, its diagram.
#[test]
fn test_value_feed_every_finding_is_kept() {
    for (dir, file) in [
        ("value_feed", "m.py"),
        ("value_feed", "m.go"),
        ("value_feed_stages", "seed_scope.py"),
        ("value_feed_stages", "seed_scope.go"),
        ("value_feed_stages", "sanitizer.py"),
        ("value_feed_stages", "join.py"),
        ("value_feed_stages", "second_call.py"),
        ("value_feed_stages", "sources.py"),
        ("value_feed_stages", "helper_twice.py"),
        ("value_feed_stages", "target_seed.py"),
    ] {
        with_and_without(dir, file, |base, head| {
            let text = &base.files[file].source;
            // The seeds of the matrix; in the small files all lines, and those of each function.
            let at = |(at, line): (usize, &str)| line.contains("source()").then_some(at + 1);
            let mut functions: Vec<Vec<usize>> =
                vec![text.lines().enumerate().filter_map(at).collect()];
            if dir == "value_feed_stages" {
                functions[0] = (1..=text.lines().count()).collect();
                for (at, line) in text.lines().enumerate() {
                    if line.starts_with("def ") || line.starts_with("func ") {
                        functions.push(Vec::new());
                    }
                    if functions.len() > 1 {
                        functions.last_mut().unwrap().push(at + 1);
                    }
                }
            }
            for sources in functions {
                for return_flow in [false, true] {
                    let before = findings(base, file, &sources, return_flow);
                    let after = findings(head, file, &sources, return_flow);
                    let lost: Vec<_> = before.iter().filter(|f| !after.contains(f)).collect();
                    let at = (file, sources.first(), sources.len(), return_flow);
                    // The matrix gains some; a line of the small files is mostly its own source.
                    assert!(dir != "value_feed" || before.len() < after.len(), "{at:?}");
                    assert!(lost.is_empty(), "{at:?}: {lost:#?}");
                }
            }
        });
    }
}

/// A sink that an ordinary hop explains keeps naming that source, not a nearer one that only a
/// wrapped assignment connects to it; a sink only the wrapped assignment reaches names the nearest.
#[test]
fn test_value_feed_a_finding_keeps_the_source_it_names() {
    with_and_without("value_feed_stages", "sources.py", |_, head| {
        let text = &head.files["sources.py"].source;
        for return_flow in [false, true] {
            for (name, named) in [("nearest_source", 0), ("two_sources_added", 1)] {
                let seeds = marked(text, Some(name), "seed");
                let sink = marked(text, Some(name), "sink")[0];
                let found = findings(head, "sources.py", &seeds, return_flow);
                let text = format!(
                    "tainted value from line {} reaches sink at line {sink}",
                    seeds[named]
                );
                let sinks: Vec<_> = found
                    .iter()
                    .filter(|f| f.contains("reaches sink"))
                    .collect();
                assert_eq!(sinks.len(), 1, "{name}: {sinks:#?}");
                assert!(sinks[0].contains(&text), "{name}: {sinks:#?}");
                // Both sources reach it.
                let origins = found
                    .iter()
                    .filter(|f| f.contains("origin of tainted data"));
                assert_eq!(origins.count(), 2, "{name}");
            }
        }
    });
}

/// The same beside a framework target seed, whose own flat walk reaches the sink by the wrapped
/// call only: the walk's evidence decides, not the seed's.
#[test]
fn test_value_feed_a_finding_keeps_its_source_beside_a_target_seed() {
    let file = "target_seed.py";
    with_and_without("value_feed_stages", file, |base, head| {
        let seeds = marked(&base.files[file].source, None, "seed");
        let sinks = |ctx| {
            let mut found = findings(ctx, file, &seeds, true);
            found.retain(|f| f.contains("reaches sink"));
            found
        };
        let named = format!("tainted value from line {} reaches sink", seeds[1]);
        assert!(sinks(base)[0].contains(&named), "control");
        assert_eq!(sinks(base), sinks(head));
    });
}

/// The findings of a review whose diff changes `lines` of `file` only, each with its evidence.
fn review_findings(ctx: &CpgContext, file: &str, lines: &[usize]) -> Vec<(SliceFinding, String)> {
    review_findings_of(ctx, file, lines, false)
}

fn review_findings_of(
    ctx: &CpgContext,
    file: &str,
    lines: &[usize],
    return_flow: bool,
) -> Vec<(SliceFinding, String)> {
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: file.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines: lines.iter().copied().collect(),
        }],
    };
    let config = algorithms::taint::TaintConfig {
        return_flow,
        ..Default::default()
    };
    let result = algorithms::taint::slice(ctx, &diff, &config).unwrap();
    assert_eq!(result.findings.len(), result.evidence.len());
    let evidence = result.evidence.iter().map(|e| format!("{e:?}"));
    result.findings.iter().cloned().zip(evidence).collect()
}

/// The sink findings at the line marked `sink` of `function`: category, severity, description.
fn sinks_of(ctx: &CpgContext, file: &str, function: &str, diff: usize) -> Vec<[String; 3]> {
    let sink = marked(&ctx.files[file].source, Some(function), "sink")[0];
    review_findings(ctx, file, &[diff])
        .into_iter()
        .map(|(finding, _)| finding)
        .filter(|finding| finding.line == sink && is_taint_sink(finding))
        .map(|f| [f.category.unwrap(), f.severity, f.description])
        .collect()
}

const PREEXISTING: [&str; 2] = ["preexisting.py", "preexisting.go"];

/// A sink that only a wrapped assignment reaches, in a review of a line elsewhere (#1119): the
/// source of its own route is known and the diff has no part in it.
#[test]
fn test_value_feed_an_added_sink_the_diff_has_no_part_in_is_preexisting() {
    for file in PREEXISTING {
        with_and_without("value_feed_stages", file, |base, head| {
            let text = &head.files[file].source;
            let elsewhere = marked(text, None, "elsewhere")[0];
            assert!(sinks_of(base, file, "added", elsewhere).is_empty());
            let got = sinks_of(head, file, "added", elsewhere);
            let (seed, sink) = (
                marked(text, Some("added"), "seed")[0],
                marked(text, Some("added"), "sink")[0],
            );
            let want = format!(
                "tainted value from line {seed} reaches sink at line {sink} (pre-existing: no diff line on the route)"
            );
            assert_eq!(
                got,
                [["taint_sink_preexisting", "suggestion", &want[..]]],
                "{file}"
            );
        });
    }
}

/// Control: the same sink when the diff changes the source, or an argument of the wrapped call.
#[test]
fn test_value_feed_control_an_added_sink_of_the_diff_is_a_warning() {
    for file in PREEXISTING {
        with_and_without("value_feed_stages", file, |base, head| {
            let text = &head.files[file].source;
            for mark in ["seed", "argument"] {
                let changed = marked(text, Some("added"), mark)[0];
                assert!(sinks_of(base, file, "added", changed).is_empty(), "{file}");
                let got = sinks_of(head, file, "added", changed);
                let [[category, severity, _]] = &got[..] else {
                    panic!("{file} {mark}: {got:?}");
                };
                let got = (&category[..], &severity[..]);
                assert_eq!(got, ("taint_sink", "warning"), "{file} {mark}");
            }
        });
    }
}

/// Control: a sink that ordinary hops reach too is one finding, the one it was: a source that only
/// a wrapped assignment connects to it (`origin`) moves neither text nor category. The last row is
/// a known limit: that source is the changed line, and the finding stays pre-existing.
#[test]
fn test_value_feed_control_a_sink_of_both_stages_keeps_its_category() {
    let [py, go] = PREEXISTING;
    let (kept, before) = ("taint_sink", "taint_sink_preexisting");
    for (file, function, changed, category, origin) in [
        // Django and Flask reads are no line seeds: they have no `taint_source` finding.
        (py, "both", "elsewhere", before, None),
        (go, "both", "elsewhere", before, Some("second")),
        (py, "both", "second", kept, Some("second")),
        (go, "both", "second", kept, Some("second")),
        (py, "run", "changed", before, Some("changed")),
    ] {
        with_and_without("value_feed_stages", file, |base, head| {
            let line = |mark| marked(&head.files[file].source, None, mark)[0];
            let changed = line(changed);
            let got = sinks_of(head, file, function, changed);
            assert_eq!(got.len(), 1, "{file} {function}: {got:?}");
            assert_eq!(got[0][0], category, "{file} {function}");
            assert_eq!(got, sinks_of(base, file, function, changed));
            if let Some(origin) = origin.map(line) {
                let is_origin = |(finding, _): &(SliceFinding, String)| {
                    finding.line == origin && finding.category.as_deref() == Some("taint_source")
                };
                let has = |ctx| review_findings(ctx, file, &[changed]).iter().any(is_origin);
                assert_eq!((has(base), has(head)), (false, true), "{file} {function}");
            }
        });
    }
}

/// Whatever line the diff changes, every finding of the review without the edges is there with
/// them, word for word: category, severity, source, evidence.
#[test]
fn test_value_feed_every_finding_of_a_review_is_kept() {
    let seeds = ["target_seed.py", "both_kinds.py", "sources.py"];
    for file in PREEXISTING.into_iter().chain(seeds) {
        with_and_without("value_feed_stages", file, |base, head| {
            for line in 1..=head.files[file].source.lines().count() {
                for return_flow in [false, true] {
                    let all = |ctx| -> Vec<String> {
                        let found = review_findings_of(ctx, file, &[line], return_flow);
                        found.iter().map(|finding| format!("{finding:?}")).collect()
                    };
                    let (before, after) = (all(base), all(head));
                    let lost: Vec<_> = before.iter().filter(|f| !after.contains(f)).collect();
                    assert!(lost.is_empty(), "{file}:{line}: {lost:#?}");
                }
            }
        });
    }
}

/// Every root a review retains without the edges is there with them, with every location it reaches
/// and the evidence of each.
#[test]
fn test_value_feed_every_retained_root_is_kept() {
    let seeds = ["target_seed.py", "both_kinds.py", "sources.py"];
    for file in PREEXISTING.into_iter().chain(seeds) {
        with_and_without("value_feed_stages", file, |base, head| {
            let every: Vec<_> = (1..=head.files[file].source.lines().count()).collect();
            let config = |return_flow| algorithms::taint::TaintConfig {
                sources: every.iter().map(|&at| (file.to_string(), at)).collect(),
                taint_from_diff: false,
                return_flow,
                ..Default::default()
            };
            for return_flow in [false, true] {
                let reached = |ctx| -> BTreeSet<String> {
                    let (diff, config) = (DiffInput { files: vec![] }, config(return_flow));
                    let trace = algorithms::taint::slice_with_trace(ctx, &diff, &config);
                    let roots = trace.unwrap().1.roots.into_iter();
                    let each = roots.flat_map(|root| {
                        let from = format!("{:?} {:?} {:?}", root.origin, root.seed, root.location);
                        let hop = move |hop| format!("{from} -> {hop:?}");
                        root.reached.into_iter().map(hop).collect::<Vec<_>>()
                    });
                    each.collect()
                };
                let (before, after) = (reached(base), reached(head));
                assert!(before.len() < after.len(), "{file} {return_flow}");
                let lost: Vec<_> = before.difference(&after).collect();
                assert!(lost.is_empty(), "{file} {return_flow}: {lost:#?}");
            }
        });
    }
}

/// A changed line that is a framework read is a line seed and a target seed. The walk of the first
/// reaches the sink by the wrapped call only, the second by the variable's name: the finding is the
/// one the name gives, with no evidence of the walk's. Control: without a target seed (`plain`)
/// the walk's own finding.
#[test]
fn test_value_feed_a_changed_framework_read_keeps_the_finding_of_its_target_seed() {
    let file = "both_kinds.py";
    with_and_without("value_feed_stages", file, |base, head| {
        let line = |function, mark| marked(&head.files[file].source, Some(function), mark)[0];
        // The target seed of a decorated handler is at its first line, the one before.
        // `django_parameter`: the flat walk of the seed has the sink by an ordinary hop, the walk
        // with return flow by the wrapped one (three calls are over its crossing cap).
        for (function, kept, before) in [
            ("django", true, 0),
            ("django_one", true, 0),
            ("django_parameter", true, 0),
            ("flask", true, 0),
            ("flask_one", true, 0),
            ("fastapi", true, 1),
            ("plain", false, 0),
        ] {
            let (seed, sink) = (line(function, "read"), line(function, "sink"));
            for return_flow in [false, true] {
                let at_sink = |ctx| -> Vec<_> {
                    let found = review_findings_of(ctx, file, &[seed], return_flow).into_iter();
                    found
                        .filter(|(f, _)| f.line == sink && is_taint_sink(f))
                        .collect()
                };
                let after = at_sink(head);
                let [(finding, evidence)] = &after[..] else {
                    panic!("{function}: {after:?}");
                };
                let source = format!("from line {} reaches", seed - before);
                assert!(finding.description.contains(&source), "{finding:?}");
                assert_eq!(evidence.contains("added: true"), !kept, "{function}");
                if kept {
                    assert_eq!(format!("{:?}", at_sink(base)), format!("{after:?}"));
                } else {
                    assert!(at_sink(base).is_empty(), "{function}");
                }
            }
        }
    });
}

/// `~` is the indent of the callable's body.
const PARAMETER_PY: &str = r#"import os
from fastapi import FastAPI
from pydantic import BaseModel

app = FastAPI()
VERSION = 1  # elsewhere


class Item(BaseModel):
    name: str


HEAD
~x = 1
~line = "ls {}".format(ARGUMENT)PAD
~os.system(line)  # sink
~return x
"#;
const PARAMETER_GO: &str = r#"package a

import (
	"fmt"
	"os/exec"
)

var version = 1 // elsewhere

HEAD
~x := 1
~line := fmt.Sprint(ARGUMENT)PAD
~exec.Command("sh", "-c", line) // sink
~_ = x
"#;

/// A parameter that only a wrapped assignment carries into the sink: the scope of a parameter
/// starts at its callable's body (#1122), and the second stage goes on from there. The source is
/// the first line of the callable. The one-line form gives the same finding, word for word.
#[test]
fn test_value_feed_a_parameter_carried_by_a_wrapped_assignment_is_a_sink_finding() {
    let kept = ["taint_sink", "warning"];
    let before = ["taint_sink_preexisting", "suggestion"];
    let (py, go) = (("a.py", PARAMETER_PY), ("a.go", PARAMETER_GO));
    // (file, the callable's first lines, its indent, what closes it, the changed line, finding)
    let nested = "def make():\n    y = 1\n\n    def run(cmd):  # first";
    let route = "@app.post(\"/run\")  # first\ndef run(cmd: Item):";
    let literal = "func setup() {\n\tregister(\"x\", func(cmd string) { // first";
    for ((file, template), head, indent, tail, changed, want) in [
        (py, "def run(cmd):  # first", "    ", "", "first", kept),
        (py, nested, "        ", "", "first", kept),
        (py, route, "    ", "", "first", kept),
        // The framework's own parameter: no changed line is needed for the source.
        (py, route, "    ", "", "sink", kept),
        (py, route, "    ", "", "elsewhere", before),
        (
            go,
            "func run(cmd string) { // first",
            "\t",
            "}\n",
            "first",
            kept,
        ),
        (go, literal, "\t\t", "\t})\n}\n", "first", kept),
    ] {
        let sinks = |argument: &str, pad: &str| {
            let text = template.replace("HEAD", head).replace("ARGUMENT", argument);
            let text = text.replace("PAD", pad).replace('~', indent) + tail;
            let language = if file == "a.go" {
                Language::Go
            } else {
                Language::Python
            };
            let parsed = ParsedFile::parse(file, &text, language).unwrap();
            assert_eq!(parsed.parse_error_count, 0, "{text}");
            let line = |mark| marked(&text, None, mark)[0];
            let ctx_files = BTreeMap::from([(file.to_string(), parsed)]);
            let ctx = CpgContext::build(&ctx_files, None);
            let found = review_findings(&ctx, file, &[line(changed)]).into_iter();
            let sinks = found.map(|(finding, _)| finding).filter(is_taint_sink);
            let told: Vec<_> = sinks
                .map(|f| (f.line, f.category.unwrap(), f.severity, f.description))
                .collect();
            (told, line("first"), line("sink"))
        };
        let (got, first, sink) = sinks("\n~~cmd,\n~", "");
        let [(at, category, severity, description)] = &got[..] else {
            panic!("{head} {changed}: {got:?}");
        };
        assert_eq!((*at, [&category[..], severity]), (sink, want), "{head}");
        let from = format!("from line {first} ");
        assert!(description.contains(&from), "{description}");
        assert_eq!(got, sinks("cmd", "\n\n").0, "{head} {changed}: one line");
        // Control: a wrapped assignment that does not take the parameter.
        assert_eq!(sinks("\n~~\"ls\",\n~", "").0, [], "{head} {changed}");
    }
}
