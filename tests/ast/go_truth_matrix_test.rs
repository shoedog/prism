//! The Go truth matrix, pinned (#1089, slice 0).
//!
//! `tests/fixtures/dfg_truth/go/*.go` are annotated Go functions: a `// T:` comment lists, per
//! variable, which def line reaches which use line at run time (`+`), never does (`-`), must not be
//! graded `exact` (`!`), reaches only through a redefinition prism does not connect (`~`) or is out
//! of model (`?`); `// @tag` comments name the lines (grammar: `go_truth_matrix_test/grammar.rs`).
//! The test builds the repository's data-flow edges the way `prism nav dfg-stats --edges` does
//! (`nav_session` + `dfg_edge_dump`, no cache), grades every row (`go_truth_matrix_test/verdict.rs`,
//! the port of the reference comparator `compare.py`) and compares the full list of verdicts with
//! the committed `tests/fixtures/dfg_truth/go/verdicts.expected.txt`.
//!
//! The golden records TODAY's verdict for every row, wrong ones included (`MISSING`,
//! `FALSE-KILLED`, `WRONG-EXACT`, `doubt` on a `+` row, `false-edge`, ...), and every prism edge
//! between two tagged lines of one function that no row names (`UNLISTED`). A slice that fixes
//! rows must flip their lines in the same PR: run the test with `PRISM_BLESS_DFG_TRUTH=1`, review
//! the golden's diff (it must show exactly the rows the slice claims, and no row going the other
//! way) and commit it. A change that moves a verdict without that is a regression or an
//! unreviewed improvement, and this test fails on it.

mod grammar;
mod verdict;

use grammar::parse_fixture;
use prism::api::{nav_session, NavOptions};
use prism::navigation::queries::dfg_edge_dump;
use std::path::{Path, PathBuf};
use verdict::{index_edges, report, EdgeObs, Fixture};

fn fixture_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/dfg_truth/go")
}

fn golden_path() -> PathBuf {
    fixture_dir().join("verdicts.expected.txt")
}

fn load_fixtures(dir: &Path) -> Vec<Fixture> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".go"))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|file| {
            let source = std::fs::read_to_string(dir.join(&file)).unwrap();
            let (rows, scopes) = parse_fixture(&file, &source).unwrap_or_else(|e| panic!("{e}"));
            Fixture { file, rows, scopes }
        })
        .collect()
}

/// Every data-flow edge of the repository at `dir`, as `nav dfg-stats --edges` lists them
/// (same-file edges only, as the comparator reads them).
fn observed_edges(dir: &Path) -> Vec<EdgeObs> {
    // The repository is a private copy of the Go sources, so the golden file and any stray file
    // beside the fixtures cannot reach the loader.
    let tmp = tempfile::tempdir().unwrap();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if name.ends_with(".go") || name == "go.mod" {
            std::fs::copy(&path, tmp.path().join(&name)).unwrap();
        }
    }
    let mut options = NavOptions::default();
    options.no_cache = true;
    let session = nav_session(tmp.path(), &options).expect("nav_session");
    let path_str = |p: &prism::access_path::AccessPath| {
        std::iter::once(p.base.as_str())
            .chain(p.fields.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(".")
    };
    dfg_edge_dump(session.index.cpg())
        .into_iter()
        .filter(|e| e.from.file == e.to.file)
        .map(|e| {
            let mut label = if e.confidence == "exact" {
                "exact".to_owned()
            } else {
                e.doubt.unwrap_or("null").to_owned()
            };
            if let Some(k) = e.kill_line {
                label.push_str(&format!("@{k}"));
            }
            EdgeObs {
                file: e.from.file,
                from_path: path_str(&e.from.path),
                from_line: e.from.line,
                to_line: e.to.line,
                to_path: path_str(&e.to.path),
                label,
            }
        })
        .collect()
}

fn first_difference(expected: &str, actual: &str) -> String {
    let want: Vec<&str> = expected.lines().collect();
    let got: Vec<&str> = actual.lines().collect();
    let mut out = String::new();
    for line in &want {
        if !got.contains(line) {
            out.push_str(&format!("- {line}\n"));
        }
    }
    for line in &got {
        if !want.contains(line) {
            out.push_str(&format!("+ {line}\n"));
        }
    }
    out
}

#[test]
fn go_truth_matrix_verdicts_match_the_golden() {
    let dir = fixture_dir();
    let fixtures = load_fixtures(&dir);
    let edges = observed_edges(&dir);
    assert!(
        !edges.is_empty(),
        "the probe produced no data-flow edges at all: it is broken, not a verdict"
    );
    let mut actual = report(&fixtures, &index_edges(edges)).join("\n");
    actual.push('\n');
    if std::env::var("PRISM_BLESS_DFG_TRUTH").is_ok_and(|v| v == "1") {
        std::fs::write(golden_path(), &actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(golden_path())
        .expect("verdicts.expected.txt is missing; run with PRISM_BLESS_DFG_TRUTH=1");
    assert!(
        expected == actual,
        "Go truth-matrix verdicts changed (`-` golden, `+` now). A slice that fixes rows must flip \
         their lines in the same PR: rerun with PRISM_BLESS_DFG_TRUTH=1 and review the diff.\n{}",
        first_difference(&expected, &actual)
    );
}

#[test]
fn the_fixtures_parse_and_every_function_keeps_its_rows() {
    let fixtures = load_fixtures(&fixture_dir());
    let rows: usize = fixtures.iter().map(|f| f.rows.len()).sum();
    let with_rows: usize = fixtures
        .iter()
        .flat_map(|f| &f.scopes)
        .filter(|s| s.rows > 0)
        .count();
    assert!(rows > 0 && with_rows > 0);
    // The golden has one line per row (the other lines are UNLISTED edges and the histogram).
    let golden = std::fs::read_to_string(golden_path()).unwrap();
    let row_lines = golden
        .lines()
        .filter(|l| !l.starts_with("UNLISTED") && !l.starts_with("---"))
        .count();
    assert_eq!(
        row_lines, rows,
        "golden and fixtures disagree on the row count"
    );
}
