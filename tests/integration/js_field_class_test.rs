//! `this.f.m()` in JS/TS where the source writes the class of the field `f`. The programs are in
//! `tests/fixtures/js_field_class.txt`: `=== program`, `--- file`; each marked line checks a call.
//! A line that ends in `//= C.m` has the one certain target `m` of class `C`, and a line with
//! `//= -` has no certain target. A caller prefix limits an assertion to that caller.

use prism::ast::ParsedFile;
use prism::call_graph::CallGraph;
use prism::languages::Language;
use prism::repo_loader::load_repo;
use prism::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::BTreeMap;

const PROGRAMS: &str = include_str!("../fixtures/js_field_class.txt");

/// The files of a program, in order.
fn program(programs: &'static str, name: &str) -> Vec<(&'static str, &'static str)> {
    let (_, text) = programs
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

pub(super) fn failures(
    programs: &'static str,
    name: &str,
    confidence_limit: ResolutionConfidence,
) -> Vec<String> {
    let files = program(programs, name);
    let graph = if files.iter().any(|(path, _)| path.ends_with(".json")) {
        let root = tempfile::tempdir().unwrap();
        for (path, source) in &files {
            let path = root.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, source).unwrap();
        }
        let repo = load_repo(root.path()).unwrap();
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
    } else {
        let parsed: BTreeMap<_, _> = files
            .iter()
            .map(|(path, text)| {
                let language = Language::from_path(path).unwrap();
                (
                    path.to_string(),
                    ParsedFile::parse(path, text, language).unwrap(),
                )
            })
            .collect();
        CallGraph::build(&parsed)
    };
    files
        .iter()
        .flat_map(|&(file, text)| site_failures(name, file, text, &files, &graph, confidence_limit))
        .collect()
}

fn site_failures(
    name: &str,
    file: &str,
    text: &str,
    files: &[(&str, &str)],
    graph: &CallGraph,
    confidence_limit: ResolutionConfidence,
) -> Vec<String> {
    let mut failures = Vec::new();
    for (line, row) in text.lines().enumerate().map(|(i, l)| (i + 1, l)) {
        let Some((code, want)) = row.split_once("//= ") else {
            continue;
        };
        let callee = code.trim().rsplit_once('(').unwrap().0;
        let method = callee.rsplit('.').next().unwrap();
        for want in want.split_whitespace() {
            let (caller, want) = want.split_once(':').unwrap_or(("", want));
            let (want, kind) = match want.split_once('@') {
                Some((want, "self")) => (want, ResolutionKind::SelfReceiver),
                Some((want, "super")) => (want, ResolutionKind::SuperCall),
                Some((want, "param")) => (want, ResolutionKind::TypedParam),
                Some((_, kind)) => panic!("unknown resolution kind {kind}"),
                None => (want, ResolutionKind::FieldTyped),
            };
            let sites = graph.calls.values().flatten().filter(|s| {
                s.caller.file == file
                    && s.line == line
                    && s.callee_name == method
                    && (caller.is_empty() || s.caller.name == caller)
            });
            let mut seen = false;
            let mut found = Vec::new();
            for site in sites {
                seen = true;
                for callee in graph.resolve_call_site_full(site).resolved {
                    if callee.confidence > confidence_limit {
                        continue;
                    }
                    if want != "-" {
                        assert_eq!(callee.kind, kind, "{name}/{file}:{line}");
                    }
                    let target = callee.target;
                    let text = files.iter().find(|f| f.0 == target.file).unwrap().1;
                    let class = class_of(text, target.start_line);
                    found.push(format!("{class}.{}", target.name));
                }
            }
            found.dedup();
            let wanted: Vec<&str> = Some(want).filter(|w| *w != "-").into_iter().collect();
            if !seen || found != wanted {
                failures.push(format!(
                    "{name}/{file}:{line} {caller}: {found:?}, wanted {want} (site: {seen})"
                ));
            }
        }
    }
    failures
}

fn check(names: &[&str]) {
    let failures: Vec<_> = names
        .iter()
        .flat_map(|n| failures(PROGRAMS, n, ResolutionConfidence::Exact))
        .collect();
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

#[test]
fn js_field_class_round_one_regressions() {
    check(&[
        "r1-earlier-exact",
        "r1-caller",
        "r1-type-exports",
        "r1-merges",
        "r1-private",
        "r1-comments",
        "r1-escaped",
        "r1-project-hop",
        "r1-wide",
    ]);
}

#[test]
fn js_field_class_caller_project() {
    check(&["r2-project-base", "r2-project-control"]);
}

#[test]
fn js_field_class_strict_relative_routes() {
    check(&[
        "r2-suffix",
        "r2-js-shadow",
        "r2-directory-types",
        "r2-relative-barrel",
    ]);
}

#[test]
fn js_field_class_local_type_scopes() {
    check(&[
        "r2-switch",
        "r2-switch-local-merge",
        "r2-namespace",
        "r2-nested-block",
    ]);
}

#[test]
fn js_field_class_commented_and_escaped_writes() {
    check(&[
        "r2-comment-write",
        "r2-escaped-this-write",
        "r2-direct-write",
        "r2-no-write",
    ]);
}

#[test]
fn js_field_class_quoted_constructor() {
    check(&["r2-quoted-constructor", "r2-quoted-control"]);
}

#[test]
fn js_field_class_declaration_competitors() {
    check(&[
        "declaration-js-direct",
        "declaration-js-barrel",
        "declaration-jsx-direct",
        "declaration-mjs-direct",
        "declaration-mjs-barrel",
        "declaration-cjs-direct",
        "declaration-cjs-barrel",
    ]);
}

#[test]
fn js_field_class_merged_namespaces() {
    check(&[
        "namespace-reopened",
        "namespace-dotted",
        "namespace-script",
        "namespace-single",
    ]);
}

#[test]
fn js_field_class_preserves_legacy_arrow_targets() {
    check(&["legacy-escaped-write", "legacy-commented-write"]);
}

#[test]
fn js_field_class_wrapped_arrow_writes() {
    check(&[
        "arrow-write-as",
        "arrow-write-non-null",
        "arrow-write-satisfies",
        "arrow-write-assertion",
        "arrow-write-undecorated",
        "r2-no-write",
    ]);
}

#[test]
fn js_field_class_typescript_sources() {
    check(&[
        "typescript-js-target",
        "typescript-js-barrel",
        "typescript-js-base",
        "typescript-js-caller",
        "typescript-js-caller-local",
        "type-only-star",
        "plain-star-control",
    ]);
}

#[test]
fn js_field_class_arrow_target_positions() {
    check(&[
        "arrow-target-non-null",
        "arrow-target-as",
        "arrow-target-assertion",
        "arrow-target-satisfies",
        "arrow-target-array",
        "arrow-target-object",
        "arrow-target-object-pattern",
        "arrow-target-for-of",
        "arrow-target-for-of-wrapped",
        "arrow-target-alias",
        "arrow-target-quoted",
        "arrow-target-augmented",
        "arrow-target-delete",
        "arrow-target-update",
        "arrow-target-no-write",
        "arrow-target-other-name",
        "arrow-target-read",
        "arrow-target-private-name",
        "arrow-target-rhs",
        "arrow-this-object-assign",
        "arrow-this-argument",
        "arrow-this-reflect",
        "arrow-this-member",
        "method-this-argument",
    ]);
}
