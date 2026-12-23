//! #622 D1: a `taint_sink` finding whose flow the diff does not touch is pre-existing.
//!
//! Diff-dependent (stays `taint_sink`) when a diff line is a path source, the sink line is a diff
//! line, or a diff line lies in a function holding the sink line or a path-source line. Rows
//! marked "control" pass before the category exists.
use crate::common::*;
use prism::slice::SliceFinding;
use prism_review::algorithms::taint::{self, TaintConfig};

const APP_JS: &str = "const express = require('express');
const { exec } = require('child_process');
const app = express();
const VERSION = '1.0.1';
app.get('/run', (req, res) => {
  const c = req.query.c;
  const c2 = c.trim();
  exec(c2);
  res.end(VERSION);
});
app.get('/version', (req, res) => {
  const v = VERSION;
  res.json(v);
});
";

const APP_PY: &str = "import os
from flask import Flask, request

app = Flask(__name__)
VERSION = '1.0.1'


@app.route('/run')
def run():
    c = request.args['c']
    c2 = c.strip()
    os.system(c2)
    return VERSION
";

const APP_GO: &str = "package main

import (
\t\"net/http\"
\t\"os/exec\"
)

var version = \"1.0.1\"

func run(w http.ResponseWriter, r *http.Request) {
\tc := r.FormValue(\"c\")
\tc2 := c + \"\"
\tcmd := exec.Command(\"sh\", \"-c\", c2)
\tcmd.Run()
\tw.Write([]byte(version))
}
";

/// The directus router shape: every handler is a callback inside one exported function.
const ROUTER_JS: &str = "const express = require('express');
const { exec } = require('child_process');
function createRouter(name) {
  const router = express.Router();
  router.get('/a', (req, res) => {
    const label = name;
    res.json(label);
  });
  router.post('/callback', (req, res) => {
    res.redirect(303, `./callback?${new URLSearchParams(req.body)}`);
  });
  router.get('/run', (req, res) => {
    const c = req.query.c;
    [1].forEach((n) => {
      exec(c);
    });
  });
  return router;
}
module.exports = { createRouter };
";

const MODULE_PY: &str = "import os
from flask import request

FLAG = 1
c = request.args['c']
os.system(c)


def other():
    return FLAG
";

fn run_config(
    sources: &[(&str, &str)],
    diff: &[(&str, &[usize])],
    config: &TaintConfig,
) -> SliceResult {
    let files: BTreeMap<String, ParsedFile> = sources
        .iter()
        .map(|(path, text)| {
            let language = Language::from_path(path).unwrap();
            let parsed = ParsedFile::parse(path, text, language).unwrap();
            (path.to_string(), parsed)
        })
        .collect();
    let diff = DiffInput {
        files: diff
            .iter()
            .map(|(path, lines)| DiffInfo {
                file_path: path.to_string(),
                modify_type: ModifyType::Modified,
                diff_lines: lines.iter().copied().collect(),
            })
            .collect(),
    };
    taint::slice(&CpgContext::build(&files, None), &diff, config).unwrap()
}

/// The one sink finding at `path:line`, whichever sink category it carries.
fn sink_at(result: &SliceResult, path: &str, line: usize) -> SliceFinding {
    let at: Vec<_> = result
        .findings
        .iter()
        .filter(|f| {
            f.file == path
                && f.line == line
                && f.category
                    .as_deref()
                    .is_some_and(|c| c.starts_with("taint_sink"))
        })
        .cloned()
        .collect();
    assert_eq!(
        at.len(),
        1,
        "one sink at {path}:{line}: {:#?}",
        result.findings
    );
    at.into_iter().next().unwrap()
}

#[track_caller]
fn assert_preexisting(finding: &SliceFinding, row: &str) {
    assert_eq!(
        finding.category.as_deref(),
        Some("taint_sink_preexisting"),
        "{row}"
    );
    assert_eq!(finding.severity, "suggestion", "{row}");
    assert!(
        finding
            .description
            .ends_with(" (pre-existing: no diff line on the route)"),
        "{row}: {}",
        finding.description
    );
}

#[track_caller]
fn assert_diff_dependent(finding: &SliceFinding, row: &str) {
    assert_eq!(finding.category.as_deref(), Some("taint_sink"), "{row}");
    assert_eq!(finding.severity, "warning", "{row}");
    assert!(!finding.description.contains("pre-existing"), "{row}");
}

fn one(path: &str, source: &str, seeds: &[usize], sink: usize) -> SliceFinding {
    let result = run_config(&[(path, source)], &[(path, seeds)], &TaintConfig::default());
    sink_at(&result, path, sink)
}

#[test]
fn test_taint_preexisting_unrelated_line_javascript() {
    assert_preexisting(&one("app.js", APP_JS, &[4], 8), "z1-js: a module constant");
    assert_preexisting(&one("app.js", APP_JS, &[], 8), "z2-js: no diff line at all");
    assert_preexisting(&one("app.js", APP_JS, &[12], 8), "another handler");
}

#[test]
fn test_taint_preexisting_unrelated_line_python() {
    assert_preexisting(&one("app.py", APP_PY, &[5], 12), "z1-py");
}

#[test]
fn test_taint_preexisting_unrelated_line_go() {
    assert_preexisting(&one("app.go", APP_GO, &[8], 13), "z1-go");
}

/// Handlers that are callbacks of one factory function: the function holding the site is the
/// innermost one, so a hunk in a sibling handler or in the factory body does not count.
#[test]
fn test_taint_preexisting_nested_function_javascript() {
    let row = |seeds: &[usize], sink| one("r.js", ROUTER_JS, seeds, sink);
    assert_preexisting(
        &row(&[6], 10),
        "inline request read, hunk in a sibling handler",
    );
    assert_preexisting(
        &row(&[4], 10),
        "inline request read, hunk in the factory body",
    );
    assert_preexisting(
        &row(&[6], 15),
        "sink in a nested callback, hunk in a sibling handler",
    );
}

/// Control: module-level code has no flow owner, so a module-level site has no sink finding to
/// grade; only a module-level HUNK occurs (the `z1` rows).
#[test]
fn test_taint_module_level_site_has_no_sink_python() {
    for seed in [4, 5, 6, 10] {
        let result = run_config(
            &[("m.py", MODULE_PY)],
            &[("m.py", &[seed])],
            &TaintConfig::default(),
        );
        assert!(result.findings.is_empty(), "{seed}: {:#?}", result.findings);
    }
}

#[test]
fn test_taint_preexisting_two_files_javascript() {
    let result = run_config(
        &[
            ("app.js", APP_JS),
            ("other.js", "const a = 1;\nmodule.exports = { a };\n"),
        ],
        &[("app.js", &[]), ("other.js", &[1])],
        &TaintConfig::default(),
    );
    assert_preexisting(
        &sink_at(&result, "app.js", 8),
        "the diff edits another file",
    );
}

/// Control rows: the diff edits the source, a step, or the sink line.
#[test]
fn test_taint_diff_dependent_route_lines_stay_warning() {
    for seed in [6, 7, 8] {
        assert_diff_dependent(
            &one("app.js", APP_JS, &[seed], 8),
            &format!("js line {seed}"),
        );
    }
    for seed in [10, 11, 12] {
        assert_diff_dependent(
            &one("app.py", APP_PY, &[seed], 12),
            &format!("py line {seed}"),
        );
    }
    for seed in [11, 12, 13] {
        assert_diff_dependent(
            &one("app.go", APP_GO, &[seed], 13),
            &format!("go line {seed}"),
        );
    }
}

/// Control rows: any hunk in the function holding the sink or the source keeps the finding, a
/// statement after the sink included (an edited guard cannot be told from an unrelated edit).
#[test]
fn test_taint_diff_dependent_same_function_stays_warning() {
    assert_diff_dependent(&one("app.js", APP_JS, &[9], 8), "z6-js");
    assert_diff_dependent(&one("app.py", APP_PY, &[13], 12), "z6-py");
    assert_diff_dependent(&one("app.go", APP_GO, &[15], 13), "z6-go");
    assert_diff_dependent(
        &one("app.py", APP_PY, &[8], 12),
        "a decorator line of the handler",
    );
    assert_diff_dependent(
        &one("r.js", ROUTER_JS, &[12], 15),
        "registration line of the source's handler",
    );
}

const SAML_JS: &str = "const express = require('express');
const { resolveLoginRedirect } = require('./redirect');
const router = express.Router();
router.post('/acs', (req, res) => {
  const relayState = req.body.RelayState;
  const ok = isAllowed(relayState);
  if (!ok) {
    throw new Error('no');
  }
  return res.redirect(relayState);
});
";

/// Control rows, the S21 shape: the diff swaps the validator between the source and the sink.
#[test]
fn test_taint_diff_dependent_edited_guard_stays_warning() {
    assert_diff_dependent(&one("saml.js", SAML_JS, &[6], 10), "guard value");
    assert_diff_dependent(&one("saml.js", SAML_JS, &[7], 10), "guard condition");
    assert_diff_dependent(&one("saml.js", SAML_JS, &[8], 10), "guard body");
}

const CALLER_PY: &str = "from flask import Flask, request
from lib import run_cmd
app = Flask(__name__)
@app.route('/run')
def handler():
    x = request.args.get('c')
    run_cmd(x)
    return 'ok'


def other():
    return 1
";

const LIB_PY: &str = "import os


def run_cmd(c):
    full = 'ls ' + c
    os.system(full)


def unrelated():
    return 2
";

/// A cross-file route: the hunk counts in the source's function and in the sink's function.
#[test]
fn test_taint_cross_file_function_clause_python() {
    let files = [("app.py", CALLER_PY), ("lib.py", LIB_PY)];
    let row = |app: &[usize], lib: &[usize]| {
        let diff = [("app.py", app), ("lib.py", lib)];
        let result = run_config(&files, &diff, &TaintConfig::default());
        sink_at(&result, "lib.py", 6)
    };
    assert_diff_dependent(&row(&[8], &[10]), "control: hunk in the source's function");
    assert_diff_dependent(&row(&[12], &[4]), "control: hunk in the sink's function");
    assert_preexisting(&row(&[12], &[10]), "hunks in neither function");
}

/// Control rows: a caller-chosen source is a request, not a flow the review came across.
#[test]
fn test_taint_explicit_source_stays_warning() {
    let config = |from_diff| TaintConfig {
        sources: vec![("app.js".into(), 6)],
        taint_from_diff: from_diff,
        ..TaintConfig::default()
    };
    for from_diff in [false, true] {
        let result = run_config(
            &[("app.js", APP_JS)],
            &[("app.js", &[4])],
            &config(from_diff),
        );
        assert_diff_dependent(
            &sink_at(&result, "app.js", 8),
            &format!("from_diff={from_diff}"),
        );
    }
}
