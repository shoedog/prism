//! Every row of the `taint_*_exit` fixtures with and without the third walk ([`ExitWalk::All`]).

use super::ExitPaths;
use crate::algorithms::run_slicing_compat;
use prism::ast::ParsedFile;
use prism::cpg::ExitWalk;
use prism::diff::{DiffInfo, DiffInput, ModifyType};
use prism::languages::Language;
use prism::slice::{SliceConfig, SlicingAlgorithm};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

thread_local! {
    static OFF: Cell<bool> = const { Cell::new(false) };
}

/// Drops what the third walk found while a test has it switched off.
pub(in crate::algorithms::taint) fn without_a_walk(exits: &mut ExitPaths) {
    if OFF.get() {
        exits.paths[ExitWalk::All as usize].clear();
    }
}

/// Line, category, severity and text of each finding.
type Findings = BTreeSet<(usize, String, String, String)>;

fn marked(source: &str, marks: &[&str]) -> BTreeSet<usize> {
    let lines = source.lines().enumerate();
    let on = lines.filter(|(_, line)| line.split_whitespace().any(|word| marks.contains(&word)));
    on.map(|(row, _)| row + 1).collect()
}

fn findings(path: &str, language: Language, source: &str, third_walk: bool) -> Findings {
    let mut diff_lines = marked(source, &["@seed"]);
    if diff_lines.is_empty() {
        diff_lines = (1..=source.lines().count()).collect();
    }
    let parsed = ParsedFile::parse(path, source, language).unwrap();
    let files = BTreeMap::from([(path.to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: path.to_string(),
            modify_type: ModifyType::Modified,
            diff_lines,
        }],
    };
    let config = SliceConfig::default().with_algorithm(SlicingAlgorithm::Taint);
    OFF.set(!third_walk);
    let result = run_slicing_compat(&files, &diff, &config, None);
    OFF.set(false);
    let found = result.unwrap().findings.into_iter();
    found
        .map(|f| {
            (
                f.line,
                f.category.unwrap_or_default(),
                f.severity,
                f.description,
            )
        })
        .collect()
}

macro_rules! rows {
    ($($dir:literal / $file:literal),* $(,)?) => {
        [$(($dir, $file, include_str!(concat!("../../../../../tests/fixtures/", $dir, "/", $file)))),*]
    };
}

/// The third walk adds findings and changes none: without it, the rows of #1137 and #1151 have
/// the answers of main (a `KEEP` row its own, a `RED` one not what it asks for), and with it every
/// finding stays, by line, category, severity and text.
#[test]
fn the_third_walk_only_adds() {
    let texts = rows![
        "taint_try_exit" / "py.txt",
        "taint_try_exit" / "py_new_code.txt",
        "taint_try_exit" / "py_groups.txt",
        "taint_try_exit" / "js.txt",
        "taint_try_exit" / "java.txt",
        "taint_try_exit" / "cpp.txt",
        "taint_try_exit" / "go.txt",
        "taint_switch_exit" / "py.txt",
        "taint_switch_exit" / "py_new_code.txt",
        "taint_switch_exit" / "py_patterns.txt",
        "taint_switch_exit" / "py_walks.txt",
        "taint_switch_exit" / "js.txt",
        "taint_switch_exit" / "js_new_code.txt",
        "taint_switch_exit" / "js_jumps.txt",
        "taint_switch_exit" / "java.txt",
        "taint_switch_exit" / "java_jumps.txt",
        "taint_switch_exit" / "cpp.txt",
        "taint_switch_exit" / "go.txt",
        "taint_if_exit" / "py.txt",
        "taint_if_exit" / "py_new_code.txt",
        "taint_if_exit" / "py_checks.txt",
        "taint_if_exit" / "js.txt",
        "taint_if_exit" / "js_new_code.txt",
        "taint_if_exit" / "java.txt",
        "taint_if_exit" / "java_chains.txt",
        "taint_if_exit" / "c.txt",
        "taint_if_exit" / "cpp.txt",
        "taint_if_exit" / "go.txt",
    ];
    let (mut wrong, mut added) = (Vec::new(), 0);
    for (dir, file, text) in texts {
        let (path, language) = match file.split(['.', '_']).next().unwrap() {
            "py" => ("app.py", Language::Python),
            "js" => ("a.js", Language::JavaScript),
            "java" => ("A.java", Language::Java),
            "c" => ("a.c", Language::C),
            "cpp" => ("a.cpp", Language::Cpp),
            _ => ("a.go", Language::Go),
        };
        for row in text.split("=== ").skip(1) {
            let (head, source) = row.split_once('\n').unwrap();
            let without = findings(path, language, source, false);
            let with = findings(path, language, source, true);
            let lost: Vec<_> = without.difference(&with).collect();
            added += usize::from(with.len() > without.len());
            let sinks = without
                .iter()
                .filter(|(_, category, ..)| category == "taint_sink");
            let sinks: BTreeSet<_> = sinks.map(|(line, ..)| *line).collect();
            let as_asked = sinks == marked(source, &["@found", "@found-dead"]);
            let of_main = dir == "taint_try_exit" || as_asked == head.starts_with("KEEP");
            if !lost.is_empty() || !of_main {
                wrong.push(format!(
                    "{dir}/{file} {head}: lost {lost:?}, without {sinks:?}\n"
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{} rows\n{}", wrong.len(), wrong.concat());
    assert!(added >= 190, "only {added} rows have a new finding");
}
