//! The add-only cross-line hop of a wrapped assignment (stmt-span S2-min, Refs #1093), end to end:
//! the taint walk and the flat taint of the default review over `tests/fixtures/value_feed/`.
//! `rows.tsv` holds, per fixture function `r_<row>`, the verdict before the hop (`base_*`) and the
//! expected one. A row where the two differ is RED without the hop; every other row is a control.
use crate::common::*;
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
