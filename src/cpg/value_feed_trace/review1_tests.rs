//! Review round 1 of PR #1100, finding 4 (track stmt-span S0a): a token's verdict and its metadata
//! (callee flag, path) come from the same target-specific occurrence, and a token that occurs in
//! both the value and the target counts once per target.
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

fn count(s: &Summary, file: &str, block: &str, key: &str) -> u64 {
    s.files[file].count(block, key)
}

/// A store whose index is a call: the callee's pair to the store's Def is a callee-only feed.
#[test]
fn target_side_callee_counts_as_a_callee_feed() {
    for (file, src, language) in [
        (
            "s.py",
            "def g(d, x, key):\n    d[key()] = x\n",
            Language::Python,
        ),
        (
            "s.go",
            "package p\n\nfunc f(m map[int]int, x int, key func() int) {\n\tm[key()] = x\n}\n",
            Language::Go,
        ),
    ] {
        let s = summary(file, src, language);
        assert_eq!(
            count(&s, file, "callee_feeds", "same_line"),
            1,
            "{file}: {:?}",
            s.files[file]
        );
    }
}

/// Control: an ordinary callee on the right-hand side.
#[test]
fn value_side_callee_counts_as_a_callee_feed() {
    let s = summary("c.py", "def g(f, x):\n    t = f(x)\n", Language::Python);
    assert_eq!(
        count(&s, "c.py", "callee_feeds", "same_line"),
        1,
        "{:?}",
        s.files["c.py"]
    );
}

/// `a[⏎ k]++` and `--`: `k` is in the operand's group and in the target's own reads; one
/// occurrence for the target.
#[test]
fn update_index_across_lines_counts_once() {
    for op in ["++", "--"] {
        let src = format!("package p\n\nfunc f(a []int, k int) {{\n\ta[\n\t\tk]{op}\n}}\n");
        let s = summary("u.go", &src, Language::Go);
        assert_eq!(
            count(&s, "u.go", "cross_line_occurrences", "feeds:key"),
            1,
            "{op}: {:?}",
            s.files["u.go"]
        );
    }
    // Control: operand and target tokens on one line give no cross-line occurrence.
    let s = summary(
        "v.go",
        "package p\n\nfunc f(a []int, k int) {\n\ta[k]++\n}\n",
        Language::Go,
    );
    assert_eq!(
        count(&s, "v.go", "cross_line_occurrences", "feeds:key"),
        0,
        "{:?}",
        s.files["v.go"]
    );
}
