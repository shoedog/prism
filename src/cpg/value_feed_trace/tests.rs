//! Joiner rows (brief 8.3, J1 to J17): the FEEDS relation mapped onto the graph's Variable nodes.
use super::{summarize, Summary};
use crate::ast::ParsedFile;
use crate::cpg::{CodePropertyGraph, CpgNode, VarAccess};
use crate::languages::write_sites::FeedRole;
use crate::languages::Language;
use petgraph::graph::NodeIndex;
use std::collections::{BTreeMap, BTreeSet};

const M_PY: &str = include_str!("../../../tests/fixtures/value_feed/matrix/py/m.py");
const M_GO: &str = include_str!("../../../tests/fixtures/value_feed/matrix/go/m.go");

struct Built {
    cpg: CodePropertyGraph,
    files: BTreeMap<String, ParsedFile>,
    summary: Summary,
}

fn build(sources: &[(&str, &str, Language)]) -> Built {
    let files: BTreeMap<String, ParsedFile> = sources
        .iter()
        .map(|(path, src, lang)| {
            (
                path.to_string(),
                ParsedFile::parse(path, src, *lang).unwrap(),
            )
        })
        .collect();
    let cpg = CodePropertyGraph::build(&files);
    let summary = summarize(&cpg, &files);
    Built {
        cpg,
        files,
        summary,
    }
}

fn py() -> Built {
    build(&[("m.py", M_PY, Language::Python)])
}

fn go() -> Built {
    build(&[("m.go", M_GO, Language::Go)])
}

/// Variable nodes of `file` on `line` with this access and base, optionally filtered by a zero
/// width span (`Some(true)`), a non-empty span (`Some(false)`) or a non-empty field list.
fn nodes(b: &Built, file: &str, line: usize, access: VarAccess, base: &str) -> Vec<NodeIndex> {
    let Some(at) = b.cpg.location_index.get(&(file.to_string(), line)) else {
        return Vec::new();
    };
    let mut out: Vec<NodeIndex> = at
        .iter()
        .copied()
        .filter(|&i| {
            matches!(&b.cpg.graph[i], CpgNode::Variable { path, access: a, .. }
                if *a == access && path.base == base)
        })
        .collect();
    out.sort();
    out
}

fn one(b: &Built, file: &str, line: usize, access: VarAccess, base: &str) -> NodeIndex {
    let found = nodes(b, file, line, access, base);
    assert!(
        !found.is_empty(),
        "no {access:?}({base}) node on {file}:{line}"
    );
    found[0]
}

fn class(b: &Built, file: &str, u: NodeIndex, d: NodeIndex) -> String {
    b.summary
        .pairs(file)
        .into_iter()
        .find(|p| p.use_node == u && p.def_node == d)
        .map(|p| p.class)
        .unwrap_or_else(|| "missing".into())
}

fn pair(b: &Built, file: &str, ul: usize, ub: &str, dl: usize, db: &str) -> String {
    class(
        b,
        file,
        one(b, file, ul, VarAccess::Use, ub),
        one(b, file, dl, VarAccess::Def, db),
    )
}

fn across(b: &Built, file: &str, ul: usize, ub: &str, dl: usize, db: &str) -> Option<FeedRole> {
    let us = nodes(b, file, ul, VarAccess::Use, ub);
    let ds = nodes(b, file, dl, VarAccess::Def, db);
    b.summary
        .across(file)
        .into_iter()
        .find(|(u, d, _)| us.contains(u) && ds.contains(d))
        .map(|(_, _, r)| r)
}

#[test]
fn j1_c1_zero_width_anchor_and_chain_use_both_feed() {
    let b = py();
    let uses = nodes(&b, "m.py", 51, VarAccess::Use, "src");
    assert!(
        uses.len() >= 2,
        "a zero-width anchor and the chain Use: {uses:?}"
    );
    let d = one(&b, "m.py", 51, VarAccess::Def, "t");
    for u in uses {
        assert!(class(&b, "m.py", u, d).starts_with("feeds:"), "{u:?}");
    }
}

#[test]
fn j2_wrapped_argument_feeds_across_lines() {
    let b = py();
    assert_eq!(
        across(&b, "m.py", 10, "src", 9, "t"),
        Some(FeedRole::Argument)
    );
    assert_eq!(pair(&b, "m.py", 9, "wrap", 9, "t"), "feeds:receiver");
}

#[test]
fn j3_two_statements_on_one_line() {
    let b = py();
    assert_eq!(
        pair(&b, "m.py", 253, "src", 253, "t"),
        "notfeeds:outside_sibling"
    );
    assert!(pair(&b, "m.py", 253, "src", 253, "a").starts_with("feeds:"));
    assert!(pair(&b, "m.py", 253, "wrap", 253, "t").starts_with("notfeeds:"));
    assert!(pair(&b, "m.py", 253, "clean", 253, "a").starts_with("notfeeds:"));
    assert!(pair(&b, "m.py", 253, "clean", 253, "t").starts_with("feeds:"));
}

#[test]
fn j4_header_condition_beside_a_body_write() {
    let b = py();
    assert_eq!(
        pair(&b, "m.py", 260, "src", 260, "t"),
        "notfeeds:outside_header"
    );
    let g = go();
    assert_eq!(
        pair(&g, "m.go", 206, "src", 206, "t"),
        "notfeeds:outside_header"
    );
}

#[test]
fn j5_stored_closure_is_denied() {
    let b = py();
    assert_eq!(
        pair(&b, "m.py", 213, "src", 213, "t"),
        "notfeeds:closure_value"
    );
    let g = go();
    assert_eq!(
        pair(&g, "m.go", 143, "src", 143, "t"),
        "notfeeds:closure_value"
    );
}

#[test]
fn j6_element_wise_pairs() {
    let b = py();
    assert_eq!(
        pair(&b, "m.py", 134, "src", 134, "u"),
        "notfeeds:paired_elsewhere"
    );
    assert!(pair(&b, "m.py", 134, "src", 134, "t").starts_with("feeds:"));
    let g = go();
    assert_eq!(
        pair(&g, "m.go", 64, "src", 64, "u"),
        "notfeeds:paired_elsewhere"
    );
    assert!(pair(&g, "m.go", 64, "src", 64, "t").starts_with("feeds:"));
    assert_eq!(
        pair(&g, "m.go", 212, "src", 212, "t"),
        "notfeeds:paired_elsewhere"
    );
    assert!(pair(&g, "m.go", 212, "src", 212, "a").starts_with("feeds:"));
}

#[test]
fn j7_formal_without_value() {
    let b = py();
    assert_eq!(
        pair(&b, "m.py", 353, "src", 353, "other"),
        "notfeeds:no_value"
    );
    assert_eq!(
        pair(&b, "m.py", 353, "src", 353, "src"),
        "notfeeds:no_value"
    );
}

#[test]
fn j8_subscript_store_key_and_receiver() {
    let b = py();
    assert_eq!(pair(&b, "m.py", 343, "src", 343, "d"), "feeds:key");
    assert_eq!(
        pair(&b, "m.py", 343, "d", 343, "d"),
        "notfeeds:own_receiver"
    );
    assert_eq!(
        across(&b, "m.py", 300, "src", 298, "d"),
        Some(FeedRole::Copy)
    );
    assert_eq!(
        pair(&b, "m.py", 298, "d", 298, "d"),
        "notfeeds:own_receiver"
    );
}

#[test]
fn j9_chained_assignment_inner_target() {
    let b = py();
    assert_eq!(pair(&b, "m.py", 91, "u", 91, "t"), "notfeeds:site_slot");
    assert_eq!(pair(&b, "m.py", 91, "u", 91, "u"), "notfeeds:site_slot");
    assert_eq!(
        across(&b, "m.py", 92, "src", 91, "t"),
        Some(FeedRole::Argument)
    );
    assert_eq!(
        across(&b, "m.py", 92, "src", 91, "u"),
        Some(FeedRole::Argument)
    );
}

#[test]
fn j10_augmented_target_feeds_itself() {
    let b = py();
    assert_eq!(pair(&b, "m.py", 100, "t", 100, "t"), "feeds:operand");
    let g = go();
    assert_eq!(pair(&g, "m.go", 181, "t", 181, "t"), "feeds:operand");
}

#[test]
fn j11_for_target_without_def_is_unmapped_or_across() {
    let b = py();
    let has_def = !nodes(&b, "m.py", 148, VarAccess::Def, "t").is_empty();
    if has_def {
        assert_eq!(
            across(&b, "m.py", 149, "src", 148, "t"),
            Some(FeedRole::Element)
        );
    } else {
        let s = &b.summary.files["m.py"];
        assert!(s.count("unmapped", "targets:for_statement") >= 1, "{s:?}");
    }
}

#[test]
fn j12_with_alias_across_lines() {
    let b = py();
    assert_eq!(
        across(&b, "m.py", 141, "src", 142, "t"),
        Some(FeedRole::Argument)
    );
    assert_eq!(
        across(&b, "m.py", 140, "opener", 142, "t"),
        Some(FeedRole::Receiver)
    );
}

#[test]
fn j13_a5_join_over_occurrences() {
    let b = build(&[(
        "t.py",
        "def g(x, y):\n    t = x if x else 0\n    a = x; t = y if x else 0\n",
        Language::Python,
    )]);
    assert!(pair(&b, "t.py", 2, "x", 2, "t").starts_with("feeds:"));
    assert!(pair(&b, "t.py", 3, "x", 3, "t").starts_with("notfeeds:"));
    assert!(pair(&b, "t.py", 3, "x", 3, "a").starts_with("feeds:"));
}

#[test]
fn j14_go_composite_literal() {
    let g = go();
    assert_eq!(pair(&g, "m.go", 164, "T", 164, "t"), "notfeeds:not_a_read");
    assert_eq!(
        across(&g, "m.go", 165, "src", 164, "t"),
        Some(FeedRole::Element)
    );
    // `T` is not declared in the file: `Name` may be a struct label or a map key (certificate
    // rebuild), so it is Unknown and maps to no feed.
    assert_eq!(across(&g, "m.go", 165, "Name", 164, "t"), None);
}

#[test]
fn j15_go_header_and_field_store() {
    let g = go();
    assert_eq!(
        across(&g, "m.go", 81, "src", 80, "t"),
        Some(FeedRole::Argument)
    );
    assert_eq!(
        across(&g, "m.go", 81, "src", 80, "err"),
        Some(FeedRole::Argument)
    );
    assert_eq!(
        across(&g, "m.go", 220, "src", 219, "o"),
        Some(FeedRole::Copy)
    );
}

/// The walkers' hop universe, counted from `location_index` with their own filter.
fn hop_pairs(b: &Built, file: &str) -> u64 {
    let mut n = 0;
    for ((f, _), at) in &b.cpg.location_index {
        if f != file {
            continue;
        }
        for &u in at {
            let CpgNode::Variable {
                access: VarAccess::Use,
                function,
                function_start_line,
                ..
            } = &b.cpg.graph[u]
            else {
                continue;
            };
            n += at
                .iter()
                .filter(|&&d| {
                    matches!(&b.cpg.graph[d], CpgNode::Variable { access: VarAccess::Def,
                        function: df, function_start_line: ds, .. }
                        if df == function && ds == function_start_line)
                })
                .count() as u64;
        }
    }
    n
}

#[test]
fn j16_invariants_counts_and_two_enumerations_agree() {
    for (b, file) in [(py(), "m.py"), (go(), "m.go")] {
        let s = &b.summary.files[file];
        let total = s.count("pairs", "feeds_same_line")
            + s.count("pairs", "notfeeds_line_pairs")
            + s.count("pairs", "kept_line_pairs");
        assert_eq!(
            total,
            hop_pairs(&b, file),
            "{file}: the three counts cover every hop"
        );
        assert_eq!(total as usize, b.summary.pairs(file).len());
        let classified: BTreeSet<(NodeIndex, NodeIndex)> = b
            .summary
            .pairs(file)
            .into_iter()
            .filter(|p| p.class.starts_with("feeds:"))
            .map(|p| (p.use_node, p.def_node))
            .collect();
        let enumerated: BTreeSet<(NodeIndex, NodeIndex)> =
            b.summary.same_line_feeds(file).into_iter().collect();
        assert_eq!(
            classified, enumerated,
            "{file}: 7.3 on one line == 7.2 feeds"
        );
        assert!(s.count("pairs", "feeds_across_lines") > 0);
        assert!(!b.files.is_empty());
    }
}

#[test]
fn j17_control_no_table_languages_only_count_pairs() {
    let b = build(&[
        ("a.rs", "fn f(x: i32) { let y = x; }\n", Language::Rust),
        (
            "a.lua",
            "function f(x)\n  local y = x\nend\n",
            Language::Lua,
        ),
        ("a.sh", "f() {\n  y=$1\n}\n", Language::Bash),
    ]);
    assert!(b.summary.files.is_empty(), "{:?}", b.summary.files);
    for f in b.files.values() {
        assert!(f.value_feeds().is_none());
    }
}

#[test]
fn j17_no_table_languages_are_counted_apart() {
    let b = build(&[("a.rs", "fn f(x: i32) { let y = x; }\n", Language::Rust)]);
    assert_eq!(
        b.summary
            .no_table
            .get("rust")
            .map(|c| c.get("files").copied()),
        Some(Some(1))
    );
}

#[test]
fn round2_mixed_occurrences_and_witness() {
    let b = py();
    // pa26: one Use(x) node stands for a callback read, a nested target and a feeding read.
    let u = one(&b, "m.py", 511, VarAccess::Use, "x");
    let d = one(&b, "m.py", 511, VarAccess::Def, "t");
    let rec = b
        .summary
        .pairs("m.py")
        .into_iter()
        .find(|p| p.use_node == u && p.def_node == d)
        .expect("pair");
    assert!(rec.class.starts_with("feeds:"), "{rec:?}");
    let s = &b.summary.files["m.py"];
    assert!(s.count("mixed", "feeds_with_unknown") >= 1, "{s:?}");
    // The witness is the feeding occurrence: the last `x` of the line, never the callback read.
    let line = M_PY.lines().nth(510).unwrap();
    let offset: usize = M_PY.lines().take(510).map(|l| l.len() + 1).sum();
    let last_x = offset + line.rfind('x').unwrap();
    assert_eq!(rec.witness, Some(last_x..last_x + 1));
}

#[test]
fn round2_ambiguous_def_provenance_is_counted() {
    let b = py();
    // pa27: `t = src` then `t += delta; src = clean()`: an alias twin of `src` can share the Def.
    let s = &b.summary.files["m.py"];
    assert!(s.count("provenance", "ambiguous_defs") >= 1, "{s:?}");
}

/// J18: the `kept` keys of the two matrix files, pinned (each explained in the S0a report).
#[test]
fn j18_kept_keys_of_the_matrix_files() {
    let keys = |b: &Built, file: &str| -> Vec<String> {
        let s = &b.summary.files[file];
        s.blocks
            .get("kept")
            .map(|k| k.keys().cloned().collect())
            .unwrap_or_default()
    };
    // Python: alias twins at a target's bytes (pa05, pa27), callbacks (pa08, pa09, pa10, pa26), a
    // formal beside a call that may bind it (certificate rebuild) and a Use whose path base is a
    // dictionary display, not a name (pa13, pa14).
    assert_eq!(
        keys(&py(), "m.py"),
        [
            "unexplained:text_mismatch",
            "unknown:call_argument",
            "unknown:callback_position",
            "unmapped_use"
        ]
    );
    // Go: a formal beside a call that may bind it, callbacks (ga10, ga15), names the file does
    // not declare in a type-ambiguous position (`source()`, `wrap(..)`: certificate rebuild), the
    // predeclared `len`, a `range` first slot over a variable (ga01v), the type-switch alias
    // (ga17).
    assert_eq!(
        keys(&go(), "m.go"),
        [
            "unknown:call_argument",
            "unknown:callback_position",
            "unknown:ident",
            "unknown:predeclared",
            "unknown:projection",
            "unknown:type_switch_alias"
        ]
    );
}

const SIGNATURE: &str = "def f(\n    text: str,\n):\n    f = text + \"!\"\n    return f\n\n\nclass O:\n    def __init__(self, prompt):\n        if prompt is True:\n            prompt_text = self.name.replace(\"_\", \" \").capitalize()\n        elif prompt is False:\n            prompt_text = None\n        else:\n            prompt_text = prompt\n        self.prompt = prompt_text\n";

/// A formal's Def sits on the function's first line with the bytes of the formal on a later line
/// (a multi-line signature): it is explained by the `parameters` site (no value), so a same-line
/// Use beside it is a NotFeeds `no_value` pair, not an unexplained Def (S0a measurement follow-up).
#[test]
fn followup_multiline_signature_formal_is_explained() {
    let b = build(&[("s.py", SIGNATURE, Language::Python)]);
    assert_eq!(pair(&b, "s.py", 1, "f", 1, "text"), "notfeeds:no_value");
    let s = &b.summary.files["s.py"];
    assert_eq!(s.count("kept", "unexplained:parameters"), 0, "{s:?}");
}

/// An alias twin `Def(prompt)` at the bytes of `prompt_text` is a text mismatch: the span must
/// spell the base exactly, not only start with it.
#[test]
fn followup_alias_twin_at_a_longer_name_is_a_text_mismatch() {
    let b = build(&[("s.py", SIGNATURE, Language::Python)]);
    assert_eq!(
        pair(&b, "s.py", 15, "prompt", 15, "prompt"),
        "kept:unexplained:text_mismatch"
    );
}
