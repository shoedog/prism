//! Certificate rows for the trace (controller ruling 2026-12-22, review round 2 finding 5): a
//! remote producer's verdict is counted in `cross_line_occurrences` once per target when its token
//! is on another line than the target, and never when it shares the target's line.
use super::{summarize, Summary};
use crate::ast::ParsedFile;
use crate::cpg::CodePropertyGraph;
use crate::languages::Language;
use std::collections::BTreeMap;

fn summary(path: &str, src: &str, language: Language) -> Summary {
    let files: BTreeMap<String, ParsedFile> = [(
        path.to_string(),
        ParsedFile::parse(path, src, language).unwrap(),
    )]
    .into_iter()
    .collect();
    let cpg = CodePropertyGraph::build(&files);
    summarize(&cpg, &files)
}

fn cross(s: &Summary, file: &str, key: &str) -> u64 {
    s.files[file].count("cross_line_occurrences", key)
}

#[test]
fn inherited_const_initializer_counts_across_lines() {
    let s = summary(
        "c.go",
        "package p\n\nconst (\n\ta = src\n\tb\n)\n",
        Language::Go,
    );
    assert_eq!(
        cross(&s, "c.go", "unknown:projection"),
        1,
        "{:?}",
        s.files["c.go"]
    );
}

#[test]
fn match_subject_counts_across_lines() {
    let s = summary(
        "m.py",
        "def g(src):\n    match src:\n        case [_] as t:\n            pass\n",
        Language::Python,
    );
    assert_eq!(
        cross(&s, "m.py", "unknown:projection"),
        1,
        "{:?}",
        s.files["m.py"]
    );
}

#[test]
fn arguments_of_a_literal_called_in_place_count_across_lines() {
    let s = summary(
        "l.py",
        "def g(src):\n    t = (lambda x, y=1: x)(\n        src)\n",
        Language::Python,
    );
    assert_eq!(
        cross(&s, "l.py", "unknown:call_argument"),
        2,
        "the plain and the defaulted formal: {:?}",
        s.files["l.py"]
    );
    let s = summary(
        "l.go",
        "package p\n\nfunc f(a int) {\n\tx := func(c int) int { return c }(\n\t\ta)\n\t_ = x\n}\n",
        Language::Go,
    );
    assert_eq!(
        cross(&s, "l.go", "unknown:call_argument"),
        1,
        "{:?}",
        s.files["l.go"]
    );
}

/// Control: the same producers on the target's line count nothing across lines.
#[test]
fn remote_producers_on_the_target_line_stay_out() {
    let s = summary(
        "s.py",
        "def g(src):\n    t = (lambda x: x)(src)\n",
        Language::Python,
    );
    assert_eq!(
        cross(&s, "s.py", "unknown:call_argument"),
        0,
        "{:?}",
        s.files["s.py"]
    );
    let s = summary("s.go", "package p\n\nconst (a = src; b)\n", Language::Go);
    assert_eq!(
        cross(&s, "s.go", "unknown:projection"),
        0,
        "{:?}",
        s.files["s.go"]
    );
}

/// Review round 2 finding 6: a name continued by a character outside ASCII (a combining accent)
/// is a longer name, not the base followed by a field or index.
#[test]
fn origin_spelling_stops_at_the_identifier_boundary() {
    assert!(!super::nodes::spells("a\u{301}", "a"));
    assert!(!super::nodes::spells("ab", "a"));
    assert!(super::nodes::spells("a", "a"));
    assert!(super::nodes::spells("a.f", "a"));
    assert!(super::nodes::spells("a[k]", "a"));
}
