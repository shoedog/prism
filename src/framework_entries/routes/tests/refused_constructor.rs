//! A Flask constructor imported where the static-binding certificate refuses it (a `try`, an
//! `if`) must not hide the application: each registration on a receiver built by it is listed
//! as a CANDIDATE (receiver `unproven`, reason `receiver_unproven`, no proven row), and the
//! refused import is reported once as a counted diagnostic at the imported name.
//!
//! Every fixture must parse cleanly, and every row asserts the exact row count, each row's
//! candidate flag and receiver status, the proven count and the exact diagnostics, so "no event"
//! is never accepted as "withheld".

use super::*;
use crate::languages::Language;

fn listing(sources: &[(&str, &str)]) -> RouteTable {
    let files = sources
        .iter()
        .map(|&(path, source)| {
            let file = ParsedFile::parse(path, source, Language::Python).unwrap();
            assert!(
                !file.tree.root_node().has_error(),
                "fixture {path} does not parse cleanly (a failed probe, not a row)"
            );
            (path.to_owned(), file)
        })
        .collect();
    routes(
        &files,
        &CallGraph::empty(),
        &ManifestSnapshot::default(),
        None,
    )
    .unwrap()
}

/// `(line, reason, spelling)` of every summary diagnostic.
fn diagnostics<'a>(table: &RouteTable, source: &'a str) -> Vec<(usize, String, &'a str)> {
    serde_json::to_value(&table.summary().diagnostics)
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|d| {
            let (start, end) = (
                d["site"]["start_byte"].as_u64().unwrap() as usize,
                d["site"]["end_byte"].as_u64().unwrap() as usize,
            );
            (
                d["site"]["line"].as_u64().unwrap() as usize,
                d["reason"].as_str().unwrap().to_owned(),
                &source[start..end],
            )
        })
        .collect()
}

/// `(candidate, receiver status, receiver reason)` of every listed row.
fn rows(table: &RouteTable) -> Vec<(Option<bool>, String, Option<String>)> {
    table
        .routes()
        .iter()
        .map(|route| {
            let value = serde_json::to_value(route).unwrap();
            let receiver = &value["receiver"];
            (
                route.candidate,
                receiver["status"].as_str().unwrap_or("?").to_owned(),
                receiver["reason"].as_str().map(str::to_owned),
            )
        })
        .collect()
}

fn candidate_row() -> (Option<bool>, String, Option<String>) {
    (
        Some(true),
        "unproven".to_owned(),
        Some("receiver_unproven".to_owned()),
    )
}

/// The row/diagnostic contract: `n` candidate rows, nothing proven, and exactly `diags`.
fn assert_candidates(source: &str, n: usize, diags: Vec<(usize, &str, &str)>) {
    let table = listing(&[("main.py", source)]);
    assert_eq!(table.routes().len(), n, "row count\n{source}");
    assert_eq!(rows(&table), vec![candidate_row(); n], "{source}");
    assert_eq!(table.summary().proven, 0, "{source}");
    let want: Vec<(usize, String, &str)> = diags
        .into_iter()
        .map(|(l, r, s)| (l, r.to_owned(), s))
        .collect();
    assert_eq!(diagnostics(&table, source), want, "{source}");
}

fn assert_nothing(files: &[(&str, &str)], file: &str) {
    let table = listing(files);
    let source = files.iter().find(|f| f.0 == file).unwrap().1;
    assert_eq!(table.routes().len(), 0, "row count");
    assert_eq!(rows(&table), vec![]);
    assert_eq!(diagnostics(&table, source), vec![]);
}

const TRY_FLASK: &str =
    "try:\n    from flask import Flask\nexcept ImportError:\n    raise RuntimeError('x')\n";
const TWO_ROUTES: &str = "app = Flask(__name__)\n@app.route('/a')\ndef a(): pass\n@app.route('/b', methods=['POST'])\ndef b(): pass\n";
const MORE_ROUTES: &str = "@app.route('/c')\ndef c(): pass\n@app.route('/d')\ndef d(): pass\n";

#[test]
fn r01_try_import_lists_candidates_and_one_diagnostic() {
    let source = format!("{TRY_FLASK}{TWO_ROUTES}");
    assert_candidates(&source, 2, vec![(2, "nested_single", "Flask")]);
}

#[test]
fn r02_four_sites_dedup_to_one_diagnostic() {
    let source = format!("{TRY_FLASK}{TWO_ROUTES}{MORE_ROUTES}");
    assert_candidates(&source, 4, vec![(2, "nested_single", "Flask")]);
}

#[test]
fn r03_blueprint_in_try() {
    let source = "try:\n    from flask import Blueprint\nexcept ImportError:\n    raise RuntimeError('x')\nbp = Blueprint('bp', __name__)\n@bp.route('/x')\ndef x(): pass\n";
    assert_candidates(source, 1, vec![(2, "nested_single", "Blueprint")]);
}

#[test]
fn r04_import_under_if() {
    let source = "if True:\n    from flask import Flask\napp = Flask(__name__)\n@app.route('/x')\ndef x(): pass\n";
    assert_candidates(source, 1, vec![(2, "nested_single", "Flask")]);
}

#[test]
fn r05_try_import_of_the_module() {
    let source = "try:\n    import flask\nexcept ImportError:\n    raise RuntimeError('x')\napp = flask.Flask(__name__)\n@app.route('/x')\ndef x(): pass\n";
    assert_candidates(source, 1, vec![(2, "nested_single", "flask")]);
}

#[test]
fn r06_add_url_rule_with_try_import() {
    let source = format!(
        "{TRY_FLASK}app = Flask(__name__)\ndef f(): pass\napp.add_url_rule('/x', view_func=f)\n"
    );
    assert_candidates(&source, 1, vec![(2, "nested_single", "Flask")]);
}

#[test]
fn r07_second_binding_of_the_name_constructed() {
    let source = "try:\n    from flask import Flask\nexcept ImportError:\n    Flask = None\napp = Flask(__name__)\n@app.route('/x')\ndef x(): pass\n";
    assert_candidates(source, 1, vec![(2, "multi_write", "Flask")]);
}

#[test]
fn r08_parenthesised_multi_name_import_reports_the_item() {
    let source = "try:\n    from flask import (Flask, g, request)\nexcept ImportError:\n    raise RuntimeError('x')\napp = Flask(__name__)\n@app.route('/x')\ndef x(): pass\n";
    assert_candidates(source, 1, vec![(2, "nested_single", "Flask")]);
}

#[test]
fn r09_top_level_import_stays_proven() {
    let source = format!("from flask import Flask\n{TWO_ROUTES}");
    let table = listing(&[("main.py", &source)]);
    assert_eq!(table.routes().len(), 2);
    assert_eq!(
        rows(&table),
        vec![(None, "router".to_owned(), None); 2],
        "proven rows carry no candidate flag and a proven router"
    );
    assert_eq!(table.summary().proven, 2);
    assert_eq!(diagnostics(&table, &source), vec![]);
}

#[test]
fn r10a_mock_patch_beside_a_try_imported_app_lists_only_the_real_route() {
    let source = format!(
        "from unittest import mock\n@mock.patch('a.b')\ndef t(): pass\n{TRY_FLASK}app = Flask(__name__)\n@app.route('/x')\ndef x(): pass\n"
    );
    let table = listing(&[("main.py", &source)]);
    assert_eq!(table.routes().len(), 1);
    assert_eq!(rows(&table), vec![candidate_row()]);
    assert_eq!(table.summary().proven, 0);
    assert_eq!(diagnostics(&table, &source).len(), 1);
}

#[test]
fn r10b_mock_patch_without_flask_lists_nothing() {
    let plain = "from unittest import mock\n@mock.patch('a.b')\ndef t(): pass\n";
    assert_nothing(&[("main.py", plain)], "main.py");
}

#[test]
fn r11_nested_import_of_a_non_constructor() {
    let source = "from other import make_app\ntry:\n    from flask import jsonify\nexcept ImportError:\n    raise RuntimeError('x')\napp = make_app()\n@app.route('/x')\ndef x(): pass\n";
    assert_nothing(
        &[("main.py", source), ("other.py", "def make_app(): pass\n")],
        "main.py",
    );
}

#[test]
fn r12_nested_flask_that_is_not_flasks() {
    let source = "try:\n    from other import Flask\nexcept ImportError:\n    raise RuntimeError('x')\napp = Flask(__name__)\n@app.route('/x')\ndef x(): pass\n";
    assert_nothing(&[("main.py", source)], "main.py");
}

#[test]
fn r13a_type_checking_import_with_imported_factory() {
    let source = "from typing import TYPE_CHECKING\nfrom other import get_app\nif TYPE_CHECKING:\n    from flask import Flask\napp = get_app()\n@app.route('/x')\ndef x(): pass\n";
    assert_nothing(
        &[("main.py", source), ("other.py", "def get_app(): pass\n")],
        "main.py",
    );
}

#[test]
fn r13b_type_checking_import_never_bound_at_run_time() {
    let source = "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from flask import Flask\napp = Flask(__name__)\n@app.route('/x')\ndef x(): pass\n";
    assert_nothing(&[("main.py", source)], "main.py");
}

#[test]
fn r14_repository_own_flask_module() {
    let source = format!("{TRY_FLASK}{TWO_ROUTES}");
    assert_nothing(
        &[("main.py", &source), ("flask.py", "class Flask: pass\n")],
        "main.py",
    );
}

#[test]
fn r15_nested_import_that_feeds_no_registration() {
    let source = "from other import app\ntry:\n    import flask\nexcept ImportError:\n    raise RuntimeError('x')\n";
    assert_nothing(
        &[("main.py", source), ("other.py", "app = object()\n")],
        "main.py",
    );
}

#[test]
fn r16_registration_inside_a_function_stays_omitted() {
    let source = format!(
        "{TRY_FLASK}app = Flask(__name__)\ndef configure():\n    @app.route('/x')\n    def x(): pass\n"
    );
    assert_nothing(&[("main.py", &source)], "main.py");
}

const ROUTE_X: &str = "@app.route('/x')\ndef x(): pass\n";

#[test]
fn r17a_parenthesised_allocation_with_try_import() {
    let source = format!("{TRY_FLASK}app = (Flask(__name__))\n{ROUTE_X}");
    assert_candidates(&source, 1, vec![(2, "nested_single", "Flask")]);
}

#[test]
fn r17b_parenthesised_allocation_with_top_level_import_stays_proven() {
    let source = format!("from flask import Flask\napp = (Flask(__name__))\n{ROUTE_X}");
    let table = listing(&[("main.py", &source)]);
    assert_eq!(table.routes().len(), 1);
    assert_eq!(rows(&table), vec![(None, "router".to_owned(), None)]);
    assert_eq!(table.summary().proven, 1);
    assert_eq!(diagnostics(&table, &source), vec![]);
}

#[test]
fn r18a_type_checking_else_arm_is_a_run_time_import() {
    let source = format!(
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    pass\nelse:\n    from flask import Flask\napp = Flask(__name__)\n{ROUTE_X}"
    );
    assert_candidates(&source, 1, vec![(5, "nested_single", "Flask")]);
}

#[test]
fn r18b_type_checking_consequence_with_an_else_importing_something_else() {
    let source = format!(
        "from typing import TYPE_CHECKING\nif TYPE_CHECKING:\n    from flask import Flask\nelse:\n    from other import thing\napp = Flask(__name__)\n{ROUTE_X}"
    );
    assert_nothing(&[("main.py", &source)], "main.py");
}
