use super::*;
use prism::ast::ParsedFile;
use prism::diff::DiffInfo;
use std::cell::Cell;

fn review(files: &[(&str, &str, Vec<usize>)], collections: &Cell<usize>) -> SliceResult {
    let parsed = files
        .iter()
        .map(|(path, source, _)| {
            (
                (*path).to_string(),
                ParsedFile::parse(path, source, Language::from_path(path).unwrap()).unwrap(),
            )
        })
        .collect();
    let diff = DiffInput {
        files: files
            .iter()
            .map(|(path, _, lines)| DiffInfo {
                file_path: (*path).to_string(),
                modify_type: ModifyType::Modified,
                diff_lines: lines.iter().copied().collect(),
            })
            .collect(),
    };
    let mut scope = RunScope::default();
    scope.js_sink_collections = Some(collections);
    slice_attributed_impl(
        &CpgContext::build(&parsed, None),
        &diff,
        &TaintConfig::default(),
        None,
        scope,
        None,
    )
    .unwrap()
}

#[test]
fn js_sink_syntax_is_collected_once_for_many_path_visits() {
    let mut source = String::from("function f(q) {\n  var v0 = q.g(q);\n");
    for n in 1..40 {
        source.push_str(&format!("  var v{n} = q.g(v{});\n", n - 1));
    }
    source.push_str("  eval(v39);\n}\n");
    let collections = Cell::new(0);
    let result = review(&[("chain.js", &source, (1..=43).collect())], &collections);
    assert!(result
        .findings
        .iter()
        .any(|f| f.line == 42 && f.category.as_deref() == Some("taint_sink")));
    assert_eq!(collections.get(), 1, "whole-file sink collections");
}

#[test]
fn js_sink_cache_keeps_files_and_shadowing_distinct() {
    let sinks = "import { readFileSync as read } from 'node:fs';\n\
        function first(props) {\n\
          const value = props.v;\n\
          read(value);\n\
          return <div title={value} dangerouslySetInnerHTML={{__html: value}} />;\n\
        }\n\
        function second(props, read) {\n\
          const value = props.v;\n\
          read(value);\n\
          return <div title={value} data-id={value} />;\n\
        }\n";
    let clean = sinks.replace("'node:fs'", "'custom'").replace(
        "dangerouslySetInnerHTML={{__html: value}}",
        "data-id={value}",
    );
    let result = review(
        &[
            ("sinks.tsx", sinks, vec![3, 8]),
            ("clean.tsx", &clean, vec![3, 8]),
        ],
        &Cell::new(0),
    );
    let findings: Vec<_> = result
        .findings
        .iter()
        .map(|f| {
            (
                f.file.as_str(),
                f.line,
                f.category.as_deref(),
                f.severity.as_str(),
            )
        })
        .collect();
    assert_eq!(
        findings,
        [
            ("sinks.tsx", 4, Some("taint_sink"), "warning"),
            ("sinks.tsx", 5, Some("taint_sink"), "warning"),
            ("sinks.tsx", 3, Some("taint_source"), "info"),
        ]
    );
}
