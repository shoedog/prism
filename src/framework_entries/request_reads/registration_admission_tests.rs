//! Admission, spans and inventory controls of the certified registrations (lane 6 port, S1b;
//! Refs #845). Each test carries the name of the frozen suite's test it ports (NativeAdmission 21,
//! GateOptions 7, BlobDecoding 7, SpellingsTermination 4, FixtureChecks 1); where the study's
//! switch has no counterpart in prism (the admission file, GATE-strict, a decoded text) the test
//! pins prism's own rule for the same source and says so. Fixtures are the generated file's.
use super::module::ModuleCensus;
use super::registration::{
    admission, option_ruling, span_key, Admission, Handler, OptionRuling, Registration,
};
use super::registration_fixtures::*;
use super::registration_tests::produce;
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::framework_entries::routes::{
    routes, routes_ruled, CallbackStatus, Diagnostic, Reason, Route, RouteTable, SiteRulings,
};
use crate::languages::Language;
use crate::manifest_snapshot::ManifestSnapshot;
use std::collections::{BTreeMap, BTreeSet};

fn one(source: &str) -> Vec<Registration> {
    produce(&[("x.py", source.as_bytes())])
}

/// The bytes of `source` a span covers.
fn text(source: &[u8], (start, end): (usize, usize)) -> &[u8] {
    &source[start..end]
}

fn callback(registration: &Registration) -> (usize, usize) {
    (
        registration.callback.start_byte,
        registration.callback.end_byte,
    )
}

fn admissions(registrations: &[Registration]) -> Vec<(usize, Admission)> {
    registrations
        .iter()
        .map(|r| (r.order, r.admission))
        .collect()
}

/// Each row's order, admission and option-ruling keyword (controller ruling R1: the ruling flags
/// a row beside its admission and never vetoes it).
fn ruled(registrations: &[Registration]) -> Vec<(usize, Admission, Option<&str>)> {
    registrations
        .iter()
        .map(|r| (r.order, r.admission, r.option_ruling.keyword()))
        .collect()
}

fn listing(source: &str) -> (BTreeMap<String, ParsedFile>, RouteTable, SiteRulings) {
    let parsed = ParsedFile::parse("x.py", source, Language::Python).unwrap();
    let files = BTreeMap::from([("x.py".to_owned(), parsed)]);
    let (table, ruling) = routes_ruled(&files, &[]).unwrap();
    (files, table, ruling)
}

// ---- NativeAdmission (21)

#[test]
fn admitted_site_gives_rows_with_spans() {
    let [row] = &one(NATIVE_SRC1)[..] else {
        panic!()
    };
    assert_eq!(row.admission, Admission::Admitted);
    assert_eq!(text(NATIVE_SRC1.as_bytes(), row.site), b"@r.get(\"/p\")");
    assert_eq!(
        text(NATIVE_SRC1.as_bytes(), callback(row)),
        b"@r.get(\"/p\")\ndef f(q: str):\n    return q"
    );
    assert!(!row.candidate);
}

#[test]
fn candidate_is_exposed_from_the_cited_row() {
    // The listing's `candidate` rides along and never vetoes: a candidate row with a resolved
    // callback, no diagnostic and an admitted site is admitted.
    let (files, table, ruling) = listing(NATIVE_SRC1);
    let mut route = table.routes()[0].clone();
    route.candidate = Some(true);
    let handler = handler_of(&route);
    let source = &files["x.py"].source;
    assert_eq!(
        admission(source, &route, &handler, &BTreeSet::new()),
        Admission::Admitted
    );
    assert_eq!(option_ruling(&route, &ruling), OptionRuling::Ok);
    let [row] = &one(GATE_DOCS_URL_CONSTRUCTOR)[..] else {
        panic!()
    };
    assert!(row.candidate);
    assert!(!one(NATIVE_SRC1)[0].candidate);
}

#[test]
fn not_admitted_gives_no_handler_rows() {
    // A certified site the ruling refuses stays a row, admitted and flagged (R1); a site the
    // listing does not prove is no row at all.
    assert_eq!(
        ruled(&one(GATE_MYSTERY)),
        [(0, Admission::Admitted, Some("mystery"))]
    );
    assert_eq!(one(NATIVE_UNRESOLVED_RECEIVER), []);
}

fn handler_of(route: &Route) -> Handler {
    match &route.callbacks[0].status {
        CallbackStatus::Resolved { identity, .. } => Handler {
            name: identity.name.clone(),
            start_byte: identity.start_byte,
            end_byte: identity.end_byte,
        },
        other => panic!("{other:?}"),
    }
}

#[test]
fn admission_needs_equal_site_and_callback_and_file() {
    let (files, table, ruling) = listing(NATIVE_SRC1);
    let source = &files["x.py"].source;
    let route = table.routes()[0].clone();
    let handler = handler_of(&route);
    let none = BTreeSet::new();
    assert_eq!(
        admission(source, &route, &handler, &none),
        Admission::Admitted
    );
    for (start, end) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
        let mut moved = handler.clone();
        moved.start_byte = moved.start_byte.checked_add_signed(start).unwrap();
        moved.end_byte = moved.end_byte.checked_add_signed(end).unwrap();
        let got = admission(source, &route, &moved, &none);
        assert_eq!(got, Admission::CallbackUnresolved, "{start} {end}");
    }
    let mut other_file = route.clone();
    other_file.site.file = "y.py".into();
    let got = admission(source, &other_file, &handler, &none);
    assert_eq!(got, Admission::CallbackUnresolved);
    for (start, end) in [(1, 0), (0, -1)] {
        let mut moved = route.clone();
        moved.site.start_byte = moved.site.start_byte.checked_add_signed(start).unwrap();
        moved.site.end_byte = moved.site.end_byte.checked_add_signed(end).unwrap();
        // The listing predicate does not read the ruling; a site the ruling has no verdict for
        // is flagged, failing closed.
        let got = admission(source, &moved, &handler, &none);
        assert_eq!(got, Admission::Admitted, "{start} {end}");
        let unruled = OptionRuling::Refused {
            keyword: "(unruled)".into(),
        };
        assert_eq!(option_ruling(&moved, &ruling), unruled, "{start} {end}");
    }
    let diagnostic = Diagnostic {
        site: route.site.clone(),
        reason: Reason::UnsupportedRegistration,
    };
    let unsupported = BTreeSet::from([span_key(&diagnostic.site)]);
    let got = admission(source, &route, &handler, &unsupported);
    assert_eq!(got, Admission::UnsupportedRegistration);
}

#[test]
fn pilot_certificates_other_than_options_are_kept() {
    // S1b decides no parameter: a handler whose only formal is a dependency, or whose formal is
    // rebound, is still a certified registration (S2 onward decides its reads).
    assert_eq!(
        admissions(&one(NATIVE_NO_CLAIMABLE_PARAMETER)),
        [(0, Admission::Admitted)]
    );
    assert_eq!(
        admissions(&one(NATIVE_REBOUND_FORMAL)),
        [(0, Admission::Admitted)]
    );
    assert_eq!(one(NATIVE_UNRESOLVED_RECEIVER), []);
    assert_eq!(one(NATIVE_TEMPLATE_MISMATCH), []);
}

/// S2 design K: a handler with two sites has no row at all (the script ranks them 0 and 1), so a
/// consumer has nothing to select and cannot fall through from a refused first site to a second.
#[test]
fn no_fall_through_to_a_second_registration() {
    assert_eq!(ruled(&one(NATIVE_FIRST_MYSTERY)), []);
    assert_eq!(admissions(&one(NATIVE_TWO_SITES)), []);
}

/// The script ranks the unflagged site 0 and the flagged one 1; under design K the handler has
/// no row (stricter).
#[test]
fn selected_registration_is_checked_even_where_pilot_options_pass() {
    assert_eq!(ruled(&one(NATIVE_SECOND_UNLISTED)), []);
}

#[test]
fn constructor_option_pilot_refuses_fastapi_openapi_tags() {
    assert_eq!(
        admissions(&one(NATIVE_CTOR_OPENAPI_TAGS)),
        [(0, Admission::Admitted)]
    );
}

#[test]
fn unlisted_constructor_option() {
    // prism's constructor check refuses the option and reports it at the registration site.
    let rows = one(NATIVE_CTOR_UNLISTED);
    assert_eq!(admissions(&rows), [(0, Admission::UnsupportedRegistration)]);
}

#[test]
fn listed_constructor_option_with_non_literal_value() {
    let rows = one(NATIVE_CTOR_NONLITERAL_TAGS);
    assert_eq!(admissions(&rows), [(0, Admission::UnsupportedRegistration)]);
}

#[test]
fn unlisted_registration_option() {
    assert_eq!(
        ruled(&one(NATIVE_REG_UNLISTED)),
        [(0, Admission::Admitted, Some("unlisted_option"))]
    );
}

#[test]
fn listed_registration_option_with_unproved_value() {
    // `status_code` only feeds OpenAPI and an inert name is admitted by the native rule.
    assert_eq!(
        admissions(&one(NATIVE_REG_UNPROVED_STATUS)),
        [(0, Admission::Admitted)]
    );
}

#[test]
fn double_star_keywords_are_still_refused() {
    assert_eq!(one(NATIVE_DOUBLE_STAR), []);
}

#[test]
fn switch_absent_is_byte_identical_to_the_pilot() {
    // No switch in prism: the producer's listing is the public listing of the same files, so
    // nothing a user sees moves.
    for (_, files) in FIXTURES {
        let Ok(source) = std::str::from_utf8(files[0].1) else {
            continue;
        };
        let parsed = ParsedFile::parse("x.py", source, Language::Python).unwrap();
        let files = BTreeMap::from([("x.py".to_owned(), parsed)]);
        let public = routes(
            &files,
            &CallGraph::empty(),
            &ManifestSnapshot::default(),
            None,
        );
        let (ruled, _) = routes_ruled(&files, &[]).unwrap();
        assert_eq!(public.unwrap(), ruled);
    }
}

#[test]
fn switch_requires_handler_rule() {
    // The rule is FastAPI only: a Flask blueprint route is no registration.
    let flask = "from flask import Blueprint\nr = Blueprint('b', __name__)\n\
                 @r.route(\"/p/<q>\")\ndef f(q):\n    return q\n";
    assert_eq!(one(flask), []);
}

#[test]
fn admission_files_without_rows_are_an_error() {
    // No admission file in prism: a repository without Python or without routes gives no row and
    // no error.
    assert_eq!(produce(&[]), []);
    assert_eq!(produce(&[("README.md", b"# x\n")]), []);
    assert_eq!(one("x = 1\n"), []);
}

#[test]
fn byte_spans_with_non_ascii_text_and_crlf() {
    // The listing's convention: a trailing comment belongs to the decorator span and the callback
    // end, the line break does not (tree-sitter's comment takes the `\r`; the row does not).
    let raw = NATIVE_CRLF_NON_ASCII.as_bytes();
    let [row] = &one(NATIVE_CRLF_NON_ASCII)[..] else {
        panic!()
    };
    assert_eq!(text(raw, row.site), "@r.get(\"/p\")  # \u{e9}".as_bytes());
    let body =
        "@r.get(\"/p\")  # \u{e9}\r\ndef f(q: str):\r\n    \"\u{e9}\"\r\n    return q  # \u{2603}";
    assert_eq!(text(raw, callback(row)), body.as_bytes());
    let lf = NATIVE_LF_NON_ASCII.as_bytes();
    let [twin] = &one(NATIVE_LF_NON_ASCII)[..] else {
        panic!()
    };
    assert_eq!(text(lf, twin.site), text(raw, row.site));
    assert_ne!(callback(twin), callback(row));
    assert_eq!(
        text(lf, callback(twin)),
        body.replace("\r\n", "\n").as_bytes()
    );
}

#[test]
fn raw_bytes_input_equals_decoded_input_and_bom() {
    let raw = NATIVE_BOM_CRLF.as_bytes();
    assert!(raw.starts_with(b"\xef\xbb\xbf"));
    let [row] = &one(NATIVE_BOM_CRLF)[..] else {
        panic!()
    };
    assert_eq!(text(raw, row.site), b"@r.get(\"/p\")  # c");
    assert_eq!((row.line, row.column), (3, 0));
}

#[test]
fn install_call_and_undecorated_callback_spans() {
    let raw = NATIVE_INSTALL_ASYNC.as_bytes();
    let [row] = &one(NATIVE_INSTALL_ASYNC)[..] else {
        panic!()
    };
    assert_eq!(
        text(raw, row.site),
        b"r.add_api_route(path=\"/p\", endpoint=f)"
    );
    assert_eq!(
        text(raw, callback(row)),
        b"async def f(q: str):\n    return q"
    );
    assert_eq!(row.admission, Admission::Admitted);
}

#[test]
fn decorator_with_space_after_at_and_parentheses() {
    // A space after `@` is a listing site; a parenthesized decorator expression is not (declared
    // deviation, `native_space_parens_is_a_declared_deviation`).
    assert_eq!(
        admissions(&one(CONTROL_SPACE_ONLY)),
        [(0, Admission::Admitted)]
    );
    assert_eq!(one(NATIVE_SPACE_PARENS), []);
}

/// A decorator that is no site above the one site is inside the callback span (the script's
/// row, `port/s2/k/oracle_k.py` `k_stack_between_single`: `(f, post, 6, 0, 0)`). The two-site
/// stack of `NATIVE_STACK_BETWEEN` has no row under design K.
#[test]
fn other_decorators_between_stack_are_inside_the_callback_span() {
    assert_eq!(one(NATIVE_STACK_BETWEEN), []);
    let source = "from fastapi import APIRouter\nr = APIRouter()\ndef mark(fn):\n    return fn\n\
        @mark\n@r.post(\"/p\")\ndef f(q: str):\n    return q\n";
    let [row] = &one(source)[..] else { panic!() };
    assert_eq!((row.line, row.column, row.order), (6, 0, 0));
    assert_eq!(
        text(source.as_bytes(), (row.callback.start_byte, row.site.1)),
        b"@mark\n@r.post(\"/p\")"
    );
    assert_eq!(text(source.as_bytes(), row.site), b"@r.post(\"/p\")");
}

// ---- GateOptions (7), rewritten to prism's ruling

#[test]
fn pilot_refuses_each_case() {
    // GATE certifies every option case (the copy's rows, frozen in the generated tests); prism
    // refuses at the listing (constructor) or flags at the site (registration keyword).
    let unsupported = Admission::UnsupportedRegistration;
    let cases = [
        (GATE_ROUTE_CLASS_CUSTOM, unsupported, None),
        (GATE_REDIRECT_SLASHES_NON_BOOL, unsupported, None),
        (
            GATE_ROUTE_CLASS_OVERRIDE_CUSTOM,
            Admission::Admitted,
            Some("route_class_override"),
        ),
        (
            GATE_UNKNOWN_REGISTRATION_KEYWORD,
            Admission::Admitted,
            Some("bogus"),
        ),
        (GATE_UNKNOWN_CONSTRUCTOR_KEYWORD, unsupported, None),
        (GATE_STATUS_CODE_OUT_OF_RANGE, Admission::Admitted, None),
    ];
    for (source, expected, flag) in cases {
        assert_eq!(ruled(&one(source)), [(0, expected, flag)], "{source}");
    }
}

#[test]
fn option_refused_by_pilot_is_credited_when_admitted() {
    // `tags=TAG_LIST`: an inert name the pilot refused, admitted by the native rule.
    assert_eq!(admissions(&one(GATE_TAGS_NAME)), [(0, Admission::Admitted)]);
}

#[test]
fn same_site_not_admitted_is_a_miss() {
    // `mystery=1`: GATE admitted it (the listing predicate alone); prism admits it too and the
    // native ruling flags it (R1).
    assert_eq!(
        ruled(&one(GATE_MYSTERY)),
        [(0, Admission::Admitted, Some("mystery"))]
    );
}

#[test]
fn gate_strict_keeps_the_pilot_option_refusals() {
    // `docs_url="/{item:bogus}"`: no registration keyword at the site (admitted, the ruling flags
    // it), and an invalid docs path on the application (the listing refuses it at the site).
    assert_eq!(
        ruled(&one(GATE_DOCS_URL_REGISTRATION)),
        [(0, Admission::Admitted, Some("docs_url"))]
    );
    let constructor = one(GATE_DOCS_URL_CONSTRUCTOR);
    assert_eq!(
        admissions(&constructor),
        [(0, Admission::UnsupportedRegistration)]
    );
}

#[test]
fn gate_strict_still_credits_an_option_clean_admitted_site() {
    assert_eq!(admissions(&one(NATIVE_SRC1)), [(0, Admission::Admitted)]);
}

#[test]
fn keep_option_refusals_needs_the_admission_switch() {
    // No switch in prism: the ruling is per site and needs no replay (it rules a site whose
    // receiver the replay never reaches, an `add_api_route` keyword included).
    let rows = one(CONTROL_METHODS_ON_VERB);
    assert_eq!(ruled(&rows), [(0, Admission::Admitted, Some("methods"))]);
}

#[test]
fn retained_certificates_still_refuse_when_admitted() {
    for source in [
        GATE_METHODS_EMPTY,
        GATE_PREFIX_TRAILING_SLASH,
        GATE_PATH_NOT_ABSOLUTE,
    ] {
        assert_eq!(one(source), [], "{source}");
    }
}

// ---- BlobDecoding (7): prism reads UTF-8 only; a non-UTF-8 file is skipped, never decoded

#[test]
fn decode_blob_keeps_newlines_and_uses_the_declared_encoding() {
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(repo.path().join("x.py"), BLOB_LATIN1_CRLF).unwrap();
    std::fs::write(repo.path().join("y.py"), BLOB_UTF8_BOM).unwrap();
    let inventory = super::Inventory::load(repo.path()).unwrap();
    let skipped: Vec<_> = inventory
        .skipped()
        .iter()
        .map(|s| (s.path.as_str(), &s.reason))
        .collect();
    assert_eq!(
        skipped,
        [("x.py", &crate::repo_loader::SkipReason::NotUtf8)]
    );
    assert!(inventory.files()["y.py"].source.starts_with('\u{feff}'));
}

#[test]
fn latin1_crlf_spans_via_bytes_source() {
    assert_eq!(produce(&[("x.py", BLOB_LATIN1_CRLF)]), []);
}

#[test]
fn latin1_crlf_spans_via_text_plus_blob_encoding() {
    // The same handler in UTF-8 is admitted with the same span texts.
    let utf8: String = BLOB_LATIN1_CRLF
        .iter()
        .map(|&byte| char::from(byte))
        .collect();
    let utf8 = utf8.replace("# -*- coding: latin-1 -*-", "# -*- coding: utf-8 -*-");
    let [row] = &one(&utf8)[..] else { panic!() };
    assert_eq!(
        text(utf8.as_bytes(), row.site),
        "@r.get(\"/p\")  # \u{e9}".as_bytes()
    );
}

#[test]
fn wrong_assumed_encoding_does_not_match() {
    assert_eq!(produce(&[("x.py", BLOB_LATIN1_INSTALL)]), []);
}

#[test]
fn install_call_after_non_ascii_on_the_same_line() {
    let raw = BLOB_UTF8_INSTALL.as_bytes();
    let [row] = &one(BLOB_UTF8_INSTALL)[..] else {
        panic!()
    };
    assert_eq!(text(raw, row.site), b"r.add_api_route(\"/p\", f)");
    let start = raw.windows(4).position(|w| w == b"_ = ").unwrap();
    assert_eq!(row.column, row.site.0 - start);
}

#[test]
fn utf8_bom_offsets_include_the_bom() {
    let [row] = &produce(&[("x.py", BLOB_UTF8_BOM)])[..] else {
        panic!()
    };
    assert_eq!(text(BLOB_UTF8_BOM, row.site), b"@r.get(\"/p\")");
    assert_eq!(
        row.site.0,
        3 + BLOB_UTF8_BOM[3..]
            .windows(2)
            .position(|w| w == b"@r")
            .unwrap()
    );
}

#[test]
fn lone_cr_line_endings() {
    assert_eq!(produce(&[("x.py", BLOB_LONE_CR)]), []);
    let crlf = String::from_utf8(BLOB_LONE_CR.to_vec())
        .unwrap()
        .replace('\r', "\r\n");
    assert_eq!(admissions(&one(&crlf)), [(0, Admission::Admitted)]);
}

// ---- SpellingsTermination (4)

#[test]
fn self_named_import_terminates() {
    assert_eq!(
        admissions(&one(SELF_NAMED_IMPORT)),
        [(0, Admission::Admitted)]
    );
}

#[test]
fn two_module_cycle_terminates() {
    assert_eq!(admissions(&one(IMPORT_CYCLE)), [(0, Admission::Admitted)]);
}

fn census(source: &str) -> ModuleCensus {
    let parsed = ParsedFile::parse("x.py", source, Language::Python).unwrap();
    ModuleCensus::build(&parsed).unwrap()
}

#[test]
fn path_length_belt() {
    let census = census("from celery_app import celery_app\n");
    let spellings = census.spellings("celery_app.conf");
    assert!(spellings.iter().all(|path| path.split('.').count() <= 17));
}

#[test]
fn unchanged_on_terminating_inputs() {
    let census =
        census("import os.path as osp\nx = osp\nfrom pkg import thing\nfrom . import rel\n");
    assert_eq!(census.spellings("x.a"), ["x.a", "osp.a", "os.path.a"]);
    assert_eq!(
        census.spellings("thing.a.b"),
        ["thing.a.b", "pkg.thing.a.b"]
    );
    assert_eq!(census.spellings("rel.a"), ["rel.a"]);
    assert_eq!(census.spellings("plain.a"), ["plain.a"]);
}

// ---- FixtureChecks (1)

#[test]
fn sources_and_legacy_controls() {
    // Every fixture compiles under CPython 3.13 but the one with a syntax error (the generator
    // records it); prism has a census for each UTF-8 one but that and the lone-CR file.
    let no_census = ["control_syntax_error_elsewhere", "blob_lone_cr"];
    for (label, files) in FIXTURES {
        for (path, source) in *files {
            let Ok(source) = std::str::from_utf8(source) else {
                continue;
            };
            let parsed = ParsedFile::parse(path, source, Language::Python).unwrap();
            let has = ModuleCensus::build(&parsed).is_some();
            assert_eq!(has, !no_census.contains(label), "{label} {path}");
        }
    }
}

// ---- Inventory controls (PLAN S1)

#[test]
fn an_unreadable_fastapi_directory_certifies_nothing() {
    use std::os::unix::fs::PermissionsExt;
    let repo = tempfile::tempdir().unwrap();
    std::fs::write(repo.path().join("x.py"), NATIVE_SRC1).unwrap();
    let shadow = repo.path().join("fastapi");
    std::fs::create_dir(&shadow).unwrap();
    std::fs::write(shadow.join("__init__.py"), "").unwrap();
    std::fs::set_permissions(&shadow, std::fs::Permissions::from_mode(0o000)).unwrap();
    let inventory = super::Inventory::load(repo.path()).unwrap();
    let rows = super::registrations(&inventory).unwrap();
    std::fs::set_permissions(&shadow, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(rows, []);
    assert_eq!(admissions(&one(NATIVE_SRC1)), [(0, Admission::Admitted)]);
}

#[test]
fn an_oversized_fastapi_module_certifies_nothing() {
    let big = vec![b'#'; 2 * 1024 * 1024 + 1];
    assert_eq!(
        produce(&[("x.py", NATIVE_SRC1.as_bytes()), ("fastapi.py", &big)]),
        []
    );
    let small = b"# not the library\n";
    assert_eq!(
        produce(&[("x.py", NATIVE_SRC1.as_bytes()), ("fastapi.py", small)]),
        []
    );
}

#[test]
fn the_full_width_import_spelling_certifies() {
    assert!(FULL_WIDTH_IMPORT.contains("\u{ff46}\u{ff41}\u{ff53}\u{ff54}\u{ff41}\u{ff50}\u{ff49}"));
    assert_eq!(
        admissions(&one(FULL_WIDTH_IMPORT)),
        [(0, Admission::Admitted)]
    );
}

#[test]
fn a_file_with_a_parse_error_node_gives_no_claim() {
    // Python parses a lone CR as a line break; tree-sitter does not: the declared deviation.
    assert_eq!(produce(&[("x.py", BLOB_LONE_CR)]), []);
    assert_eq!(one(CONTROL_SYNTAX_ERROR_ELSEWHERE), []);
}
