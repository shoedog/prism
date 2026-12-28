//! #1310: a Go signature that only declares a name gets no Use. A withheld pair is counted, never
//! published, so the cap admits the owners it admitted before.
use super::go_signature_names::with_rule_disabled;
use super::{FileRefs, Producer};
use crate::ast::ParsedFile;
use crate::languages::Language;
use serde::Deserialize;
use std::collections::BTreeSet;

/// (owner name, owner start line) of every zero-width Use of `name` on `line`.
fn anchors_of(refs: &FileRefs, name: &str, line: usize) -> Vec<(String, usize)> {
    refs.uses
        .iter()
        .flat_map(|((_, function, start, path), uses)| {
            uses.iter()
                .filter(|u| {
                    path.to_string() == name && u.line == line && u.start_byte == u.end_byte
                })
                .map(|_| (function.clone(), *start))
        })
        .collect()
}

fn anchors(refs: &FileRefs, line: usize) -> usize {
    refs.uses
        .values()
        .flatten()
        .filter(|u| u.line == line && u.start_byte == u.end_byte)
        .count()
}

/// Zero-width Uses of `name` on `line`: without the rule, and with it.
fn without_and_with(file: &str, source: &str, name: &str, line: usize) -> (usize, usize) {
    let language = Language::from_path(file).unwrap();
    let parsed = ParsedFile::parse(file, source, language).unwrap();
    let path = file.to_string();
    let base = with_rule_disabled(|| Producer::file_refs(&path, &parsed));
    let head = Producer::file_refs(&path, &parsed);
    (
        anchors_of(&base, name, line).len(),
        anchors_of(&head, name, line).len(),
    )
}

fn go(source: &str, name: &str, line: usize) -> (usize, usize) {
    without_and_with("a.go", source, name, line)
}

/// Definition line, name, access, use line, name, access, confidence, doubt.
type Edge = (usize, String, String, usize, String, String, String, String);

#[derive(Deserialize)]
struct Program {
    name: String,
    file: String,
    source: String,
    removed: Vec<Edge>,
}

/// The Use that each removed edge ended in is made without the rule and not with it.
#[test]
fn the_use_of_each_removed_edge_is_gone() {
    let programs: Vec<Program> =
        serde_json::from_str(include_str!("../../../tests/fixtures/param_read.json")).unwrap();
    let mut checked = 0;
    for program in programs.iter().filter(|p| !p.removed.is_empty()) {
        let parsed = ParsedFile::parse(&program.file, &program.source, Language::Go).unwrap();
        let base = with_rule_disabled(|| Producer::file_refs(&program.file, &parsed));
        let head = Producer::file_refs(&program.file, &parsed);
        let ends: BTreeSet<_> = program.removed.iter().map(|r| (r.3, &r.4)).collect();
        for (line, name) in ends {
            let owners = anchors_of(&base, name, line);
            assert_eq!(owners.len(), 1, "{}: {name} on {line}", program.name);
            // The write in the literal still needs the Use.
            let kept = program.name == "written in the body, in a literal and in the body";
            let after: Vec<_> = anchors_of(&head, name, line);
            let expected = if kept { owners.clone() } else { Vec::new() };
            assert_eq!(after, expected, "{}: {name} on {line}", program.name);
        }
        checked += 1;
    }
    assert_eq!(checked, 22);
}

/// Condition 1: a function or method of a Go file whose tree has no error.
#[test]
fn only_a_sound_go_function_or_method_withholds() {
    let function = "package p\nfunc f(x int) {\n\tx = get()\n}\n";
    assert_eq!(go(function, "x", 2), (1, 0));
    let method = "package p\nfunc (r T) f(x int) {\n\tx = get()\n}\n";
    assert_eq!(go(method, "x", 2), (1, 0));
    let broken = "package p\nfunc f(x int) {\n\tx = get()\n\ty = (\n}\n";
    assert_eq!(go(broken, "x", 2), (1, 1));
    let broken_elsewhere = "package p\nfunc f(x int) {\n\tx = get()\n}\nfunc g() {\n\ty = (\n}\n";
    assert_eq!(go(broken_elsewhere, "x", 2), (1, 0));
    // JavaScript has a `function_declaration` too, with the function's own `name`.
    let script = "function f() {\n  f = get();\n}\n";
    assert_eq!(without_and_with("a.js", script, "f", 1), (1, 1));
}

/// Condition 2: the write is in the body of the owner and in no function literal.
#[test]
fn a_write_in_a_function_literal_keeps_the_pair() {
    let literal = "package p\nfunc f(x int) {\n\tg := func() {\n\t\tx = get()\n\t}\n\tg()\n}\n";
    assert_eq!(go(literal, "x", 2), (1, 1));
    // The twin of an alias is judged at the byte of the written alias.
    let alias = "package p\nfunc f(x *T) {\n\ty := x\n\t*y = get()\n}\n";
    assert_eq!(go(alias, "x", 2), (1, 0));
    let alias_in_literal =
        "package p\nfunc f(x *T) {\n\ty := x\n\tg := func() {\n\t\t*y = get()\n\t}\n\tg()\n}\n";
    assert_eq!(go(alias_in_literal, "x", 2), (1, 1));
}

/// Condition 3: the line is before the line of the first statement. A comment is no statement.
#[test]
fn a_line_of_the_first_statement_keeps_the_pair() {
    let split = "package p\nfunc f(x int,\n\ty int) { use(y)\n\tx = get()\n}\n";
    assert_eq!(go(split, "x", 2), (1, 0));
    let shared = "package p\nfunc f(y int,\n\tx int) { use(y)\n\tx = get()\n}\n";
    assert_eq!(go(shared, "x", 3), (1, 1));
    let comment = "package p\nfunc f(x int) { // c\n\tx = get()\n}\n";
    assert_eq!(go(comment, "x", 2), (1, 0));
}

/// Condition 4: every identifier of the name in the signature declares it.
#[test]
fn a_name_that_the_signature_also_reads_keeps_the_pair() {
    let declared = "package p\nfunc f(x int, b [n]int) (g func(x int)) {\n\tx = 2\n}\n";
    assert_eq!(go(declared, "x", 2), (1, 0));
    let length = "package p\nfunc f(x int, b [x]int) {\n\tx = 2\n}\n";
    assert_eq!(go(length, "x", 2), (1, 1));
}

/// Condition 5: a line with a read of the name keeps the pair. Every identifier of a signature
/// that spells the name already stops at condition 4; a type in a call of an array length is a
/// Use with a width and no identifier.
#[test]
fn a_line_with_a_read_keeps_the_pair() {
    let source = "package p\nfunc f(T int, b [unsafe.Sizeof(T{})]byte) {\n\tT = 2\n}\n";
    let parsed = ParsedFile::parse("a.go", source, Language::Go).unwrap();
    let path = "a.go".to_string();
    let base = with_rule_disabled(|| Producer::file_refs(&path, &parsed));
    let head = Producer::file_refs(&path, &parsed);
    let width = |refs: &FileRefs| {
        refs.uses
            .iter()
            .filter(|((_, _, _, path), _)| path.to_string() == "T")
            .flat_map(|(_, uses)| uses)
            .filter(|u| u.line == 2 && u.start_byte < u.end_byte)
            .count()
    };
    assert!(width(&base) > 0);
    assert!(base
        .edges
        .iter()
        .any(|edge| edge.to.line == 2 && edge.to.path.to_string() == "T"));
    assert_eq!(width(&head), width(&base));
    assert_eq!(head.edges, base.edges);
    assert_eq!(anchors(&head, 2), anchors(&base, 2));
}

/// `f` is over the 2,048-definition limit, so the fallback cap applies to it.
#[test]
fn the_cap_admits_the_same_owners_as_without_the_rule() {
    let source = format!(
        "package p\nfunc f(x int, y int) {{\n\tx = get()\n\tuse(x)\n\tx = get()\n\tuse(x)\n{}}}\n",
        "\tg()\n".repeat(4100)
    );
    let parsed = ParsedFile::parse("a.go", &source, Language::Go).unwrap();
    let path = "a.go".to_string();
    let run = |cap| Producer::file_refs_with_cap(&path, &parsed, cap);
    let (base, head) = (with_rule_disabled(|| run(None)), run(None));
    assert_eq!(head.rd_function_stats.functions_over_cap, 1);
    let count = base.edges.len();
    let withheld = count - head.edges.len();
    assert_eq!(withheld, 2);
    assert_eq!((anchors(&base, 2), anchors(&head, 2)), (1, 0));
    assert_eq!(
        head.rd_function_stats.dfg_pruned_write_only,
        base.rd_function_stats.dfg_pruned_write_only + withheld
    );
    for cap in [
        count - withheld - 1,
        count - withheld,
        count - 1,
        count,
        count + 1,
    ] {
        let (b, h) = (with_rule_disabled(|| run(Some(cap))), run(Some(cap)));
        assert_eq!(
            (
                b.rd_function_stats.fallback_functions_capped,
                b.rd_function_stats.fallback_edges_capped
            ),
            (
                h.rd_function_stats.fallback_functions_capped,
                h.rd_function_stats.fallback_edges_capped
            ),
            "cap {cap}"
        );
        let capped = cap < count;
        assert_eq!(
            h.rd_function_stats.fallback_functions_capped,
            usize::from(capped)
        );
        assert_eq!(
            h.edges,
            if capped {
                Vec::new()
            } else {
                head.edges.clone()
            },
            "cap {cap}"
        );
        assert_eq!(
            h.rd_function_stats.dfg_pruned_write_only,
            head.rd_function_stats.dfg_pruned_write_only
        );
        assert_eq!(anchors(&h, 2), 0);
    }
}
