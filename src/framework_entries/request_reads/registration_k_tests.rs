//! Design K of S2 (lane 6 port, Refs #845): the single-site certificate (K1), the install shape
//! (K2), the column-zero decorator certificate (K3), the ported per-formal half of
//! `_hp_installable` (K4) and evidence lines at the script's CR/LF boundaries (K5).
//!
//! Every expectation is the frozen script's own output for the same source (`port/s2/k/oracle_k.py`
//! and `oracle_k5.py`, GATE all-on, the REAL `_hp_installable`), quoted beside each test as
//! `script:`. The reader may be stricter (a row missing; the test says why) and is never looser.
//! A row is `(handler, method, line, column, order)`.
use super::read_tests::produce as produce_reads;
use super::registration_tests::produce;
use super::Registration;

const FA: &str = "from fastapi import APIRouter\n";
const H: &str = "def f(q: str):\n    return q\n";

fn rows(registrations: &[Registration]) -> Vec<(&str, &str, usize, usize, usize)> {
    let mut out: Vec<_> = registrations
        .iter()
        .map(|r| {
            let name = r.callback.name.as_str();
            (name, r.method.as_str(), r.line, r.column, r.order)
        })
        .collect();
    out.sort();
    out
}

fn one(source: &str) -> Vec<Registration> {
    produce(&[("x.py", source.as_bytes())])
}

fn src(parts: &[&str]) -> String {
    parts.concat()
}

// ---- sol round 2, finding 1: an undecodable `setattr`/`delattr` member name

fn sol1(call: &str, name: &str) -> String {
    src(&[
        FA,
        "from fastapi import routing\na = routing.APIRouter()\nb = APIRouter()\n",
        &format!("def helper():\n    {call}(routing, '{name}', 1)\n"),
        "@a.get('/first')\n@b.get('/second')\n",
        H,
    ])
}

/// script: `[(f, get, 7, 0, 0), (f, get, 8, 0, 1)]`. The census reads the undecodable name as a
/// write of the whole `routing`, so `/first` is refused and, ranked alone, `/second` would be
/// promoted to rank 0. K1: two sites in the widest reading, no row (stricter).
#[test]
fn k1_an_undecodable_setattr_name_promotes_no_site() {
    assert_eq!(
        rows(&one(&sol1("setattr", "\\N{LATIN SMALL LETTER X}"))),
        []
    );
    assert_eq!(rows(&one(&sol1("delattr", "\\ud800"))), []);
}

// ---- finding 2: a Flask route decorator above a FastAPI one

/// script: `[(f, route, 5, 0, 0) flask, (f, get, 6, 0, 1) fastapi]`; the reader counts the Flask
/// site in the widest reading and withholds the handler (stricter).
#[test]
fn k1_a_flask_decorator_above_withholds_the_handler() {
    for constructor in ["Flask(__name__)", "Blueprint('b', __name__)"] {
        let class = constructor.split('(').next().unwrap();
        let source = src(&[
            &format!("from flask import {class}\nfrom fastapi import APIRouter\n"),
            &format!("app = {constructor}\nr = APIRouter()\n"),
            "@app.route('/<q>')\n@r.get('/second')\n",
            H,
        ]);
        assert_eq!(rows(&one(&source)), [], "{class}");
    }
}

// ---- finding 3: a one-element tuple install (K2)

/// script: `[]` (the statement is a tuple, no site).
#[test]
fn k2_a_one_element_tuple_install_is_no_site() {
    let alone = src(&[
        FA,
        "r = APIRouter()\n",
        H,
        "(r.add_api_route('/first', f)),\n",
    ]);
    assert_eq!(rows(&one(&alone)), []);
    let bare = src(&[
        FA,
        "r = APIRouter()\n",
        H,
        "r.add_api_route('/first', f),\n",
    ]);
    assert_eq!(rows(&one(&bare)), []);
}

/// script: `[(f, add_api_route, 6, 0, 0)]` (the tuple is no site, the second install is rank 0).
/// Both calls name `f`, so the widest reading has two sites: no row (stricter).
#[test]
fn k1_a_tuple_install_beside_a_second_install_withholds_the_handler() {
    let source = src(&[
        FA,
        "r = APIRouter()\n",
        H,
        "(r.add_api_route('/first', f)),\nr.add_api_route('/second', f)\n",
    ]);
    assert_eq!(rows(&one(&source)), []);
}

/// script: `[]`: an assigned install is no site (K2); it is the one site of the widest reading.
#[test]
fn k2_an_assigned_install_is_no_site() {
    let source = src(&[
        FA,
        "r = APIRouter()\n",
        H,
        "x = r.add_api_route('/first', f)\n",
    ]);
    assert_eq!(rows(&one(&source)), []);
}

// ---- finding 4: a form feed before a decorator (K3)

/// script: `[(f, get, 3, 2, 0)]`: with no column-zero `@` before it the script takes the call's
/// position (column 2), where the reader would take the `@` (column 1). No row (stricter).
#[test]
fn k3_a_form_feed_before_a_lone_decorator_yields_no_row() {
    let source = src(&[FA, "r = APIRouter()\n\x0c@r.get('/x')\n", H]);
    assert_eq!(rows(&one(&source)), []);
}

/// script: `[(f, get, 3, 0, 0), (f, get, 3, 0, 1)]` (both sites take the first `@`'s position).
#[test]
fn k3_a_form_feed_beside_a_second_decorator_yields_no_row() {
    let source = src(&[
        FA,
        "r = APIRouter()\n@r.get('/first')\n\x0c@r.get('/second')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

/// script: `[(f, get, 3, 0, 0), (g, get, 3, 0, 0)]`: `f`'s row takes `g`'s `@` position. The
/// reader keeps `g`'s row and withholds `f` (stricter).
#[test]
fn k3_a_form_feed_after_another_handler_withholds_only_that_handler() {
    let source = src(&[
        FA,
        "r = APIRouter()\n@r.get('/a')\ndef g(p: str):\n    return p\n\x0c@r.get('/x')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), [("g", "get", 3, 0, 0)]);
}

// ---- K1: the widest reading

/// M0's real shape (two stacked `@router.get` on one function). script: `[(f, get, 3, 0, 0),
/// (f, get, 4, 0, 1)]`; no row (stricter).
#[test]
fn k1_two_stacked_gets_yield_no_row() {
    let source = src(&[
        FA,
        "router = APIRouter()\n@router.get('/a')\n@router.get('/b')\n",
        H,
    ]);
    assert_eq!(rows(&one(&source)), []);
}

/// script: `[(f, get, 3, 0, 0)]` for each; an install in a block and a verb decorator on any
/// receiver count in the widest reading, so the reader withholds both (stricter).
#[test]
fn k1_sites_the_script_does_not_read_still_count() {
    let nested = src(&[
        FA,
        "r = APIRouter()\n@r.get('/a')\n",
        H,
        "if True:\n    r.add_api_route('/b', f)\n",
    ]);
    assert_eq!(rows(&one(&nested)), []);
    let other = src(&[
        FA,
        "r = APIRouter()\n@something.app.post('/b')\n@r.get('/a')\n",
        H,
    ]);
    assert_eq!(rows(&one(&other)), []);
}

/// script: `[(f, get, 3, 0, 0)]`: one site, rank 0, the row the script has.
#[test]
fn k1_a_single_site_keeps_its_row_at_rank_zero() {
    let source = src(&[FA, "r = APIRouter()\n@r.get('/a')\n", H]);
    assert_eq!(rows(&one(&source)), [("f", "get", 3, 0, 0)]);
}

// ---- K4: the per-formal half of `_hp_installable` (INVALID-TABLE.md row 6)

/// script: `[]` (a captured bare `dict`/`list` formal without a marker is `_HP_INVALID`).
#[test]
fn k4_a_captured_container_formal_refuses_the_site() {
    let dict = src(&[
        FA,
        "r = APIRouter()\n@r.get('/{x}')\ndef f(x: dict):\n    return x\n",
    ]);
    assert_eq!(rows(&one(&dict)), []);
    let list = src(&[
        FA,
        "r = APIRouter()\n@r.get('/{x}')\ndef f(x: list = None):\n    return x\n",
    ]);
    assert_eq!(rows(&one(&list)), []);
    let install = src(&[
        FA,
        "r = APIRouter()\ndef f(q: str, x: (dict)):\n    return x\nr.add_api_route('/{x}', f)\n",
    ]);
    assert_eq!(rows(&one(&install)), []);
}

/// script: one row each: an uncaptured `dict`, a shadowed `dict` (no type) and a non-literal
/// default (`_hp_fallback` refuses, the formal is unclassified) are not `_HP_INVALID`.
#[test]
fn k4_controls_keep_the_row() {
    let uncaptured = src(&[
        FA,
        "r = APIRouter()\n@r.get('/p')\ndef f(x: dict):\n    return x\n",
    ]);
    assert_eq!(rows(&one(&uncaptured)), [("f", "get", 3, 0, 0)]);
    let shadowed = src(&[
        FA,
        "dict = None\nr = APIRouter()\n@r.get('/{x}')\ndef f(x: dict):\n    return x\n",
    ]);
    assert_eq!(rows(&one(&shadowed)), [("f", "get", 4, 0, 0)]);
    let default = src(&[
        FA,
        "r = APIRouter()\n@r.get('/{x}')\ndef f(x: dict = {}):\n    return x\n",
    ]);
    assert_eq!(rows(&one(&default)), [("f", "get", 3, 0, 0)]);
}

// ---- K5: evidence lines at CR/LF boundaries, stripped as Python's `str.strip`

/// script (`oracle_k5.py`, the row's own `proof`): `type`/`formal` on line 4 `def f(q: str):`,
/// `read` on line 5 `return q  # c\x0cd` (the trailing `\x1c` stripped), `registration` on line 3.
/// A line separator on line 2 and a form feed on line 5 split no line.
#[test]
fn k5_evidence_text_splits_at_carriage_returns_and_line_feeds_only() {
    let source = src(&[
        FA,
        "r = APIRouter()  # a\u{2028}b\n@r.get('/p')\ndef f(q: str):\n    return q  # c\x0cd\x1c\n",
    ]);
    let (_, reads) = produce_reads(&[("x.py", source.as_bytes())]);
    let [read] = &reads[..] else {
        panic!("{reads:?}")
    };
    let evidence: Vec<(&str, usize, usize, &str)> = (read.evidence.iter())
        .map(|(kind, line, column, text)| (kind.as_str(), *line, *column, text.as_str()))
        .collect();
    assert_eq!(
        evidence,
        [
            ("type", 4, 9, "def f(q: str):"),
            ("formal", 4, 6, "def f(q: str):"),
            ("read", 5, 11, "return q  # c\x0cd"),
            ("registration", 3, 0, "@r.get('/p')"),
        ]
    );
}
