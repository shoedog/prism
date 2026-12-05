//! The routes summary reports an import refusal only when a registration or mount was
//! withheld or omitted because of it; a call or assignment that is no candidate leaves none.

use super::*;
use crate::languages::Language;

fn listing(sources: &[(&str, &str)]) -> RouteTable {
    let files = sources
        .iter()
        .map(|&(path, source)| {
            (
                path.to_owned(),
                ParsedFile::parse(path, source, Language::Python).unwrap(),
            )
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

/// `(line, reason, spelling)` of every summary diagnostic of `file`.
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

const PKG: &str = "from flask import Blueprint\nbp = Blueprint('bp', __name__)\n";
const HELPER: &str = "def available(): pass\n";
const STRAY_DEF: &str =
    "def f():\n    from pkg import helper\n    helper.available()\n    from pkg import helper\n";
const FLASK_FILE: &str =
    "from pkg import bp\nfrom pkg import bp\n@bp.route('/x')\ndef view(): pass\n";

#[test]
fn a_call_that_is_no_candidate_reports_no_diagnostic() {
    let table = listing(&[("main.py", STRAY_DEF), ("pkg.py", HELPER)]);
    assert_eq!(diagnostics(&table, STRAY_DEF), vec![]);
}

#[test]
fn an_assignment_or_try_use_that_is_no_candidate_reports_no_diagnostic() {
    for source in [
        "def f():\n    from pkg import helper\n    a = helper.available()\n    from pkg import helper\n",
        "def f():\n    from pkg import helper\n    try:\n        helper.available()\n    except Exception:\n        pass\n    from pkg import helper\n",
        "def f():\n    from pkg import helper\n    try:\n        a = helper.available()\n    finally:\n        pass\n    from pkg import helper\n",
    ] {
        let table = listing(&[("main.py", source), ("pkg.py", HELPER)]);
        assert_eq!(diagnostics(&table, source), vec![], "{source}");
    }
}

#[test]
fn a_multi_written_receiver_of_a_registration_still_reports() {
    let table = listing(&[("main.py", FLASK_FILE), ("pkg.py", PKG)]);
    assert_eq!(
        diagnostics(&table, FLASK_FILE),
        vec![(2, "multi_write".to_owned(), "bp")]
    );
}

#[test]
fn a_stray_refusal_beside_a_candidate_one_is_dropped() {
    let source = format!("{FLASK_FILE}{STRAY_DEF}");
    let table = listing(&[("main.py", &source), ("pkg.py", &format!("{PKG}{HELPER}"))]);
    assert_eq!(
        diagnostics(&table, &source),
        vec![(2, "multi_write".to_owned(), "bp")]
    );
}

const APP: &str = "from flask import Flask\napp = Flask(__name__)\n";
const ESCAPE: &str = "from views import f as callback\nimport views\nfrom helpers import patch\ncallback = object()\npatch(callback)\n";
const SINK: &str = "def patch(v): consume(v)\n";

#[test]
fn a_refusal_met_only_by_the_index_is_reported_when_it_withheld_a_row_fact() {
    // `patch(callback)` hands the registered view to an opaque function through a refused
    // import: the registration's methods are withheld, so the refusal is reported although only
    // the mutation index met it.
    let app = format!("{APP}{ESCAPE}app.add_url_rule('/x', view_func=views.f)\n");
    let table = listing(&[
        ("app.py", &app),
        ("views.py", "def f(): pass\n"),
        ("helpers.py", SINK),
    ]);
    assert_eq!(
        diagnostics(&table, &app),
        vec![(3, "multi_write".to_owned(), "f")]
    );
}

#[test]
fn the_same_refusal_is_dropped_when_no_registration_uses_the_view() {
    let app = format!("{APP}{ESCAPE}");
    let table = listing(&[
        ("app.py", &app),
        ("views.py", "def f(): pass\n"),
        ("helpers.py", SINK),
    ]);
    assert_eq!(diagnostics(&table, &app), vec![]);
}

const FACTORY: &str =
    "from flask import Flask\ndef make():\n    app = Flask(__name__)\n    return app\n";

#[test]
fn a_refused_factory_receiver_of_a_registration_reports() {
    let main =
        "from pkg import make\nfrom pkg import make\nmake().add_url_rule('/x', endpoint='x')\n";
    let table = listing(&[("main.py", main), ("pkg.py", FACTORY)]);
    assert_eq!(
        diagnostics(&table, main),
        vec![(3, "multi_write".to_owned(), "make()")]
    );
}

#[test]
fn a_refused_class_behind_as_view_reports() {
    let app = format!(
        "{APP}from views import V\nfrom views import V\napp.add_url_rule('/x', view_func=V.as_view('x'))\n"
    );
    let views = "class V:\n    pass\n";
    let table = listing(&[("app.py", &app), ("views.py", views)]);
    assert_eq!(
        diagnostics(&table, &app),
        vec![(4, "multi_write".to_owned(), "V")]
    );
}

#[test]
fn a_refused_wrapper_call_callback_reports_for_its_argument() {
    let app = format!(
        "{APP}from util import wrap\nfrom util import wrap\nfrom views import v\nv = v\napp.add_url_rule('/x', view_func=wrap(v))\n"
    );
    let util = "def wrap(f): return f\n";
    let table = listing(&[
        ("app.py", &app),
        ("util.py", util),
        ("views.py", "def v(): pass\n"),
    ]);
    assert_eq!(
        diagnostics(&table, &app),
        vec![(5, "multi_write".to_owned(), "v")]
    );
}

#[test]
fn a_refused_import_of_no_candidate_call_value_stays_dropped() {
    let main = "from pkg import make\nfrom pkg import make\nmake()\n";
    let table = listing(&[("main.py", main), ("pkg.py", FACTORY)]);
    assert_eq!(diagnostics(&table, main), vec![]);
}

const DEFERRED: &str = "def view(): pass\n@bp.record_once\ndef defer(state):\n    state.add_url_rule('/x', view_func=view)\n";

#[test]
fn a_refused_record_once_owner_of_a_registration_reports() {
    let main = format!("from pkg import bp\nfrom pkg import bp\n{DEFERRED}");
    let table = listing(&[("main.py", &main), ("pkg.py", PKG)]);
    assert_eq!(
        diagnostics(&table, &main),
        vec![(2, "multi_write".to_owned(), "bp")]
    );
}

#[test]
fn a_single_binding_record_once_owner_reports_nothing() {
    let main = format!("from pkg import bp\n{DEFERRED}");
    let table = listing(&[("main.py", &main), ("pkg.py", PKG)]);
    assert_eq!(diagnostics(&table, &main), vec![]);
}
