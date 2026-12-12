//! The option ruling as a flag beside admission (lane 6 port, S1b; Refs #845; controller ruling
//! R1: the ruling does not veto admission), the reader's flagged-count tripwire, and the shared
//! FastAPI index of `routes_ruled` (one index for the listing and the ruling, no output change).
use super::registration::{Admission, OptionRuling, Registration};
use super::registration_fixtures::*;
use super::registration_tests::produce;
use super::rows::{flagged_by_keyword, flagged_line, registration_row};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::{routes_ruled, routes_ruled_unshared};
use crate::languages::Language;
use std::collections::BTreeMap;

fn one(source: &str) -> Vec<Registration> {
    produce(&[("x.py", source.as_bytes())])
}

fn refused(keyword: &str) -> OptionRuling {
    OptionRuling::Refused {
        keyword: keyword.into(),
    }
}

const DEPENDS_ON_A_CALL: &str = "from fastapi import APIRouter, Depends\nr = APIRouter()\n\
    @r.get(\"/p\", dependencies=[Depends(require(\"x\"))])\ndef f(q: str):\n    return q\n";

const UNSUPPORTED_AND_FLAGGED: &str = "from fastapi import APIRouter\n\
    r = APIRouter(totally_new=1)\n@r.get(\"/p\", mystery=1)\ndef f(q: str):\n    return q\n";

#[test]
fn a_flagged_row_carries_its_keyword() {
    let [row] = &one(GATE_MYSTERY)[..] else {
        panic!()
    };
    assert_eq!(row.admission, Admission::Admitted);
    assert_eq!(row.option_ruling, refused("mystery"));
    let printed = serde_json::to_value(registration_row(row)).unwrap();
    assert_eq!(printed["admission"], "admitted");
    assert_eq!(printed["option_ruling"], "refused");
    assert_eq!(printed["option_keyword"], "mystery");
}

#[test]
fn an_unflagged_row_carries_no_flag() {
    let [row] = &one(NATIVE_SRC1)[..] else {
        panic!()
    };
    assert_eq!(row.admission, Admission::Admitted);
    assert_eq!(row.option_ruling, OptionRuling::Ok);
    assert_eq!(row.option_ruling.keyword(), None);
    let printed = serde_json::to_value(registration_row(row)).unwrap();
    assert_eq!(printed["option_ruling"], "ok");
    assert!(printed.get("option_keyword").is_none(), "{printed}");
}

/// 924 of the 929 rows the ruling refused on the 50 pairs: `Depends(<call>)` under
/// `dependencies`. Admitted (the listing predicate holds) and flagged.
#[test]
fn a_dependency_on_a_call_result_is_admitted_and_flagged() {
    let [row] = &one(DEPENDS_ON_A_CALL)[..] else {
        panic!()
    };
    assert_eq!(row.admission, Admission::Admitted);
    assert_eq!(row.option_ruling, refused("dependencies"));
}

/// A constructor-level refusal reaches the listing as `unsupported_registration` and stays
/// refused; the ruling is still computed for the row, whatever its admission.
#[test]
fn an_unsupported_registration_is_still_not_admitted() {
    let [row] = &one(NATIVE_CTOR_UNLISTED)[..] else {
        panic!()
    };
    assert_eq!(row.admission, Admission::UnsupportedRegistration);
    assert_eq!(row.option_ruling, OptionRuling::Ok);
    let [row] = &one(UNSUPPORTED_AND_FLAGGED)[..] else {
        panic!()
    };
    assert_eq!(row.admission, Admission::UnsupportedRegistration);
    assert_eq!(row.option_ruling, refused("mystery"));
}

/// The tripwire counts admitted rows only, by keyword; a flagged row that is not admitted and
/// an unflagged admitted row count nothing.
#[test]
fn flagged_counts_count_admitted_rows_by_keyword() {
    let rows = produce(&[
        ("a.py", GATE_MYSTERY.as_bytes()),
        ("b.py", DEPENDS_ON_A_CALL.as_bytes()),
        ("c.py", UNSUPPORTED_AND_FLAGGED.as_bytes()),
        ("d.py", NATIVE_SRC1.as_bytes()),
        ("e.py", NATIVE_FIRST_MYSTERY.as_bytes()),
    ]);
    assert_eq!(rows.len(), 6);
    let counts = flagged_by_keyword(&rows);
    let expected = BTreeMap::from([("dependencies".to_owned(), 1), ("mystery".to_owned(), 2)]);
    assert_eq!(counts, expected);
    assert_eq!(
        flagged_line(&counts),
        "option_ruling: flagged 3 admitted registrations: dependencies=1 mystery=2"
    );
}

#[test]
fn no_flagged_row_prints_a_zero_count() {
    let counts = flagged_by_keyword(&one(NATIVE_SRC1));
    assert!(counts.is_empty());
    assert_eq!(
        flagged_line(&counts),
        "option_ruling: flagged 0 admitted registrations"
    );
    assert_eq!(flagged_by_keyword(&[]), BTreeMap::new());
}

fn parsed(files: &[(&str, &[u8])]) -> BTreeMap<String, ParsedFile> {
    (files.iter())
        .filter(|(path, _)| path.ends_with(".py"))
        .filter_map(|(path, source)| Some((*path, std::str::from_utf8(source).ok()?)))
        .map(|(path, source)| {
            let file = ParsedFile::parse(path, source, Language::Python).unwrap();
            (path.to_owned(), file)
        })
        .collect()
}

/// `routes_ruled` builds one FastAPI index for the listing and the ruling; the result equals the
/// two-index computation it replaced on every fixture, with and without unparsed paths, and the
/// fixtures hold refused and admitted rulings (the comparison is not vacuous).
#[test]
fn the_shared_index_changes_no_output() {
    let mixed: &[(&str, &[u8])] = &[
        ("x.py", GATE_MYSTERY.as_bytes()),
        ("y.py", DEPENDS_ON_A_CALL.as_bytes()),
        ("z.py", UNSUPPORTED_AND_FLAGGED.as_bytes()),
        ("w.py", NATIVE_TWO_SITES.as_bytes()),
    ];
    let unparsed_sets: [&[&str]; 3] = [&[], &["pkg/broken.py"], &["fastapi.py"]];
    let (mut refused, mut admitted, mut routes) = (0, 0, 0);
    for files in FIXTURES.iter().map(|(_, files)| *files).chain([mixed]) {
        let files = parsed(files);
        for unparsed in unparsed_sets {
            let shared = routes_ruled(&files, unparsed).unwrap();
            let unshared = routes_ruled_unshared(&files, unparsed).unwrap();
            assert_eq!(shared, unshared, "{:?} {unparsed:?}", files.keys());
            routes += shared.0.routes().len();
            refused += shared.1.values().filter(|ruling| ruling.is_some()).count();
            admitted += shared.1.values().filter(|ruling| ruling.is_none()).count();
        }
    }
    assert!(routes > 0 && refused > 0 && admitted > 0);
}
