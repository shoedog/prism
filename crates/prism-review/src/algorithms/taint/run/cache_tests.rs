use super::*;
use prism::ast::ParsedFile;
use prism::diff::DiffInfo;
use std::cell::Cell;

fn review(files: &[(&str, &str, Vec<usize>)], collections: &Cell<usize>) -> SliceResult {
    let mut scope = RunScope::default();
    scope.js_sink_collections = Some(collections);
    review_scoped(files, scope)
}

fn review_scoped(files: &[(&str, &str, Vec<usize>)], scope: RunScope<'_>) -> SliceResult {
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

#[test]
fn js_paths_that_meet_on_a_line_keep_their_own_answers() {
    // The options are no file name: only the path of `file` reaches the sink, whichever is first.
    for (options, file) in [(3, 4), (4, 3)] {
        let mut body = ["", ""];
        body[options - 3] = "  const options = a;";
        body[file - 3] = "  const file = b;";
        let source = format!(
            "import * as fs from 'node:fs';\nfunction f(a, b) {{\n{}\n{}\n  fs.readFileSync(file, options);\n  fs.readFileSync('fixed', file);\n}}\n",
            body[0], body[1],
        );
        let sinks = |lines: Vec<usize>| {
            let result = review(&[("a.js", &source, lines)], &Cell::new(0));
            let found = sinks_with_categories(&result);
            found.into_iter().map(|(line, _)| line).collect::<Vec<_>>()
        };
        assert_eq!(sinks(vec![options]), [0; 0], "{source}");
        assert_eq!(sinks(vec![file]), [5], "{source}");
        assert_eq!(sinks(vec![options, file]), [5], "{source}");
    }
}

#[test]
fn python_sink_syntax_is_collected_once_per_file() {
    let source = "import aiohttp as http
                  def handle(raw):
                      value = raw
                      http.request('GET', value); http.request('GET', 'fixed')
";
    assert_two_sink_collections([("a.py", source, 3, 4), ("b.py", source, 3, 4)]);
}

#[test]
fn go_sink_syntax_is_collected_once_per_file() {
    let source = "package sample
import \"os/exec\"
                  func handle(raw string) {
                      value := raw
                      exec.Command(value); exec.Command(\"fixed\")
}
";
    assert_two_sink_collections([("a.go", source, 4, 5), ("b.go", source, 4, 5)]);
}

fn assert_two_sink_collections(files: [(&str, &str, usize, usize); 2]) {
    let collections = Cell::new(0);
    let mut scope = RunScope::default();
    scope.py_go_sink_collections = Some(&collections);
    let result = review_scoped(
        &files.map(|(file, source, seed, sink)| (file, source, vec![seed, sink])),
        scope,
    );
    for (file, _, _, sink) in files {
        assert!(
            result.findings.iter().any(|finding| {
                finding.file == file
                    && finding.line == sink
                    && finding.category.as_deref() == Some("taint_sink")
            }),
            "{file}:{sink} must be a sink"
        );
    }
    assert_eq!(collections.get(), 2, "sink syntax collections");
}

#[test]
fn python_sink_facts_keep_client_scopes_and_converted_values_distinct() {
    let source = r#"import aiohttp as http
from flask import Flask, request
from django.utils.html import format_html
from django.utils.safestring import mark_safe

app = Flask(__name__)

def client_scope(raw):
    with http.ClientSession() as client:
        value = raw
        client.get(value); client.get('fixed')

def ordinary_scope(raw, client):
    value = raw
    client.get(value)

@app.route('/profile')
def profile():
    value = request.args.get('name')
    converted = format_html('<b>{}</b>', value)
    mark_safe(converted)
    mark_safe(value)
"#;
    let result = review(&[("a.py", source, vec![10, 14])], &Cell::new(0));
    assert_eq!(
        sinks_with_categories(&result),
        BTreeSet::from([(11, "taint_sink"), (22, "taint_sink_preexisting")]),
    );
}

#[test]
fn go_sink_facts_keep_inline_scope_and_guarded_values_distinct() {
    let source = r#"package p
import (
    "os"
    "path/filepath"
    "strings"
    "github.com/gin-gonic/gin"
)

func handler(c *gin.Context) {
    name := c.Param("file")
    cleaned := filepath.Clean(name)
    if !strings.HasPrefix(cleaned, "/safe/") {
        return
    }
    os.ReadFile(cleaned)
    os.ReadFile(name); os.ReadFile("fixed")
}

func inline(c *gin.Context) {
    c.File(c.Param("file"))
}

func unrelated(c localContext) {
    c.File(c.Param("file"))
}
"#;
    let result = review(&[("app.go", source, vec![1])], &Cell::new(0));
    assert_eq!(
        sinks_with_categories(&result),
        BTreeSet::from([
            (16, "taint_sink_preexisting"),
            (20, "taint_sink_preexisting")
        ]),
    );
}

fn sinks_with_categories(result: &SliceResult) -> BTreeSet<(usize, &str)> {
    result
        .findings
        .iter()
        .filter_map(|f| match f.category.as_deref() {
            Some(category @ ("taint_sink" | "taint_sink_preexisting")) => Some((f.line, category)),
            _ => None,
        })
        .collect()
}
