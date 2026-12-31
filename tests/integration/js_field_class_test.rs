//! `this.f.m()` in JS/TS where the source writes the class of the field `f`. The programs are in
//! `tests/fixtures/js_field_class.txt`: `=== program`, `--- file`; the first file holds the calls.
//! A line that ends in `//= C.m` has the one certain target `m` of class `C`, and a line with
//! `//= -` has no certain target.

use prism::ast::ParsedFile;
use prism::call_graph::CallGraph;
use prism::languages::Language;
use prism::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::BTreeMap;

const PROGRAMS: &str = include_str!("../fixtures/js_field_class.txt");

/// The files of a program, in order.
fn program(name: &str) -> Vec<(&'static str, &'static str)> {
    let (_, text) = PROGRAMS
        .split("=== ")
        .filter_map(|p| p.split_once('\n'))
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("no program {name}"));
    let files = text.split("--- ").skip(1);
    files.map(|f| f.split_once('\n').unwrap()).collect()
}

/// The name of the class that is written last up to line `line`.
fn class_of(text: &str, line: usize) -> &str {
    let above: Vec<&str> = text.lines().take(line).collect();
    let name = above.iter().rev().find_map(|l| l.split("class ").nth(1));
    name.and_then(|n| n.split([' ', '<']).next()).unwrap_or("")
}

fn failures(name: &str) -> Vec<String> {
    let files = program(name);
    let parse = |(path, text): &(&str, &str)| {
        let language = Language::from_path(path).unwrap();
        let file = ParsedFile::parse(path, text, language).unwrap();
        (path.to_string(), file)
    };
    let parsed: BTreeMap<String, ParsedFile> = files.iter().map(parse).collect();
    let graph = CallGraph::build(&parsed);
    let (first, text) = files[0];
    let mut failures = Vec::new();
    let mut rows = 0;
    for (line, row) in text.lines().enumerate().map(|(i, l)| (i + 1, l)) {
        let Some((code, want)) = row.split_once("//= ") else {
            continue;
        };
        let callee = code.trim_end().rsplit_once('(').unwrap().0;
        let method = callee.rsplit('.').next().unwrap();
        let sites = graph
            .calls
            .values()
            .flatten()
            .filter(|s| s.caller.file == first && s.line == line && s.callee_name == method);
        let mut found = Vec::new();
        for site in sites {
            rows += 1;
            for callee in graph.resolve_call_site_full(site).resolved {
                if callee.confidence != ResolutionConfidence::Exact {
                    continue;
                }
                assert_eq!(callee.kind, ResolutionKind::FieldTyped, "{name}:{line}");
                let target = callee.target;
                let text = files.iter().find(|f| f.0 == target.file).unwrap().1;
                let class = class_of(text, target.start_line);
                found.push(format!("{class}.{}", target.name));
            }
        }
        found.dedup();
        let wanted: Vec<&str> = Some(want).filter(|w| *w != "-").into_iter().collect();
        if found != wanted {
            failures.push(format!("{name}:{line}: {found:?}, wanted {want}"));
        }
    }
    assert!(rows > 0, "{name}: no call");
    failures
}

fn check(names: &[&str]) {
    let failures: Vec<_> = names.iter().flat_map(|n| failures(n)).collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The forms that write the class.
#[test]
fn a_written_class_binds_the_method() {
    check(&[
        "f-param-private",
        "f-param-public",
        "f-param-protected",
        "f-param-readonly",
        "f-param-decorated",
        "f-param-decorated-class",
        "f-annotated",
        "f-init-new",
        "f-private-name",
        "f-ctor-param",
        "f-generic",
        "m-decorated",
        "m-decorated-class-arrow",
    ]);
}

/// Every way to the one class, beside a second class with the same method.
#[test]
fn an_import_leads_to_the_class() {
    check(&[
        "i-type-only",
        "i-renamed",
        "i-default",
        "i-default-name",
        "i-barrel",
        "i-same-file",
        "i-later-class",
        "w-same-named",
        "t-mock",
    ]);
}

/// Own and inherited methods, and members that are no method.
#[test]
fn the_member_is_the_one_the_class_binds() {
    check(&[
        "m-inherited",
        "m-own-field-fn",
        "m-field-hides-base",
        "m-accessor",
        "m-static",
        "m-abstract",
        "m-outside-base",
        "m-index",
        "m-computed-field",
        "m-subclass",
        "m-self",
    ]);
}

/// Arrow functions keep `this`; other functions and static members do not.
#[test]
fn this_is_the_instance() {
    check(&[
        "t-nested",
        "t-this-param",
        "t-inner-class",
        "t-class-expression",
        "w-static-field",
        "w-inherited-field",
    ]);
}

/// Controls: no certain target here before or after.
#[test]
fn no_certain_target_without_a_written_class() {
    check(&[
        "f-param-plain-is-no-field",
        "f-union-other",
        "f-interface",
        "f-alias",
        "f-type-param",
        "f-namespace",
        "f-cast",
        "i-require",
        "i-interface-hides-star",
        "i-two-stars",
        "w-shadowed-type",
        "w-accessor-field",
        "w-twice",
        "m-merged",
        "m-provider-parse-error",
        "t-declaration-file",
        "f-js-init",
    ]);
}

/// The declared type binds; without one a second class refuses.
#[test]
fn a_write_does_not_change_the_written_type() {
    check(&["w-second-class"]);
}
