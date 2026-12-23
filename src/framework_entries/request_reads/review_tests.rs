//! S3 reader seams (lane 6 port, Refs #845, #1079): stage one against the full read rows, the
//! restricted certification, the fact rows a review consumes, and the fixture where `self` or
//! `cls` is the only unclassified formal. Fixtures are inline.
use super::read_fixtures::FIXTURES;
use super::read_fixtures_more::FIXTURES as MORE;
use super::read_tests::produce;
use super::review::{candidate_roots, facts, stage_one_roots};
use super::{Admission, Inventory};
use crate::ast::ParsedFile;
use crate::framework_entries::routes::routes_ruled;
use crate::languages::Language;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;

const APP: &str = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/{item_id}\")\ndef f(item_id: int, q: str):\n    use(q)\n    return item_id\n";

fn repo(files: &[(&str, &[u8])]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    for (path, source) in files {
        let path = repo.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, source).unwrap();
    }
    repo
}

fn parse(path: &str, source: &str) -> ParsedFile {
    ParsedFile::parse(path, source, Language::Python).unwrap()
}

/// The review's own parse of each `.py` file, as `load_review_inputs` holds it.
fn review_files(files: &[(&str, &str)]) -> BTreeMap<String, ParsedFile> {
    files
        .iter()
        .map(|(path, source)| ((*path).to_owned(), parse(path, source)))
        .collect()
}

/// The review's diff of `APP`: lines 5 and 6 of `app.py`.
fn diff() -> BTreeMap<String, BTreeSet<usize>> {
    BTreeMap::from([("app.py".to_owned(), BTreeSet::from([5, 6]))])
}

fn span(source: &str, needle: &str, nth_from_end: bool) -> (usize, usize) {
    let at = if nth_from_end {
        source.rfind(needle)
    } else {
        source.find(needle)
    }
    .unwrap();
    (at, at + needle.len())
}

/// T12: every read of the full rows has its root among the stage-one roots of its file, so stage
/// two can only drop what stage one proposed.
#[test]
fn stage_one_roots_contain_every_full_read_root() {
    let mut checked = 0;
    for (label, files) in FIXTURES.iter().chain(MORE) {
        let (_, reads) = produce(files);
        let dir = repo(files);
        let inventory = Inventory::load(dir.path()).unwrap();
        for read in &reads {
            let file = &inventory.files()[read.file.as_str()];
            let roots = stage_one_roots(&read.file, file);
            assert!(roots.contains(&read.root), "{label}: {:?}", read.root);
            checked += 1;
        }
    }
    assert!(checked > 100, "{checked}");
}

/// T12: the certification restricted to some files equals the full one filtered to them.
#[test]
fn restricted_certification_equals_the_full_one_filtered() {
    let mut compared = 0;
    for (label, files) in FIXTURES.iter().chain(MORE) {
        let dir = repo(files);
        let inventory = Inventory::load(dir.path()).unwrap();
        let (table, rulings) = routes_ruled(inventory.files(), &[]).unwrap();
        let full = super::registration::certify(&inventory, &table, &rulings);
        let only: BTreeSet<String> = BTreeSet::from(["x.py".to_owned()]);
        let restricted =
            super::registration::certify_files(&inventory, &table, &rulings, Some(&only));
        let expected: Vec<_> = full.into_iter().filter(|r| r.file == "x.py").collect();
        assert_eq!(restricted, expected, "{label}");
        compared += expected.len();
    }
    assert!(compared > 50, "{compared}");
}

#[test]
fn candidate_roots_are_the_stage_one_roots_on_diff_lines() {
    let file = parse("app.py", APP);
    let all = stage_one_roots("app.py", &file);
    assert_eq!(all.len(), 2, "{all:?}");
    let q = span(APP, "q", true);
    let q_use = (
        APP.find("use(q)").unwrap() + 4,
        APP.find("use(q)").unwrap() + 5,
    );
    let item = span(APP, "item_id", true);
    assert!(all.contains(&q_use) && all.contains(&item), "{all:?} {q:?}");
    let lines = |lines: &[usize]| lines.iter().copied().collect::<BTreeSet<_>>();
    assert_eq!(
        candidate_roots("app.py", &file, &lines(&[5])),
        BTreeSet::from([q_use])
    );
    assert_eq!(
        candidate_roots("app.py", &file, &lines(&[6])),
        BTreeSet::from([item])
    );
    assert_eq!(candidate_roots("app.py", &file, &lines(&[5, 6])).len(), 2);
    assert!(candidate_roots("app.py", &file, &lines(&[2, 4])).is_empty());
    assert!(candidate_roots("app.py", &file, &lines(&[])).is_empty());
}

#[test]
fn stage_one_refuses_what_it_can_decide_locally() {
    // the module of the framework itself is never a handler file
    for path in ["fastapi.py", "fastapi/routes.py"] {
        assert!(
            stage_one_roots(path, &parse(path, APP)).is_empty(),
            "{path}"
        );
    }
    // no census: Python refuses the file
    let broken = format!("{APP}def g(:\n");
    assert!(stage_one_roots("app.py", &parse("app.py", &broken)).is_empty());
    // a handler with a formal no scalar claim covers: no read, so no candidate
    let depends = "from fastapi import APIRouter, Depends\nr = APIRouter()\ndef dep():\n    return 1\n@r.get(\"/{item_id}\")\ndef f(item_id: int, x=Depends(dep)):\n    return item_id\n";
    assert!(stage_one_roots("app.py", &parse("app.py", depends)).is_empty());
}

#[test]
fn facts_carry_byte_spans_channel_and_the_proving_lines() {
    let dir = repo(&[("app.py", APP.as_bytes())]);
    let inventory = Inventory::load(dir.path()).unwrap();
    let review = review_files(&[("app.py", APP)]);
    let candidates = BTreeMap::from([(
        "app.py".to_owned(),
        stage_one_roots("app.py", &review["app.py"]),
    )]);
    let found = facts(&inventory, &review, &candidates, &diff()).unwrap();
    let reads = &found.reads["app.py"];
    assert_eq!(reads.len(), 2, "{reads:?}");
    let q = reads.iter().find(|r| r.channel == "request").unwrap();
    let item = reads.iter().find(|r| r.channel == "path").unwrap();
    let q_use = APP.find("use(q)").unwrap() + 4;
    assert_eq!(q.root, (q_use, q_use + 1));
    assert_eq!(q.handler, "f");
    assert_eq!(q.formal_start, APP.find("q: str").unwrap());
    assert_eq!(q.site_start, APP.find("@r.get").unwrap());
    assert_eq!(item.root, span(APP, "item_id", true));
    assert_eq!(item.formal_start, APP.find("item_id: int").unwrap());
    assert_eq!(found.counts.byte_mismatch, 0);
    assert_eq!(found.counts.not_inventoried, 0);
    assert_eq!(found.counts.formals_dropped, 0);
    assert_eq!(found.counts.stage1_missing, 0);
}

#[test]
fn a_file_whose_bytes_differ_from_the_review_parse_gives_no_fact() {
    let dir = repo(&[("app.py", APP.as_bytes())]);
    let inventory = Inventory::load(dir.path()).unwrap();
    let edited = format!("{APP}# x\n");
    let review = review_files(&[("app.py", &edited)]);
    let candidates = BTreeMap::from([(
        "app.py".to_owned(),
        stage_one_roots("app.py", &review["app.py"]),
    )]);
    let found = facts(&inventory, &review, &candidates, &diff()).unwrap();
    assert!(found.reads.is_empty());
    assert_eq!(found.counts.byte_mismatch, 1);
    assert_eq!(found.counts.not_inventoried, 0);
}

#[test]
fn a_candidate_file_the_load_lacks_gives_no_fact() {
    let dir = repo(&[("other.py", b"x = 1\n")]);
    let inventory = Inventory::load(dir.path()).unwrap();
    let review = review_files(&[("app.py", APP)]);
    let candidates = BTreeMap::from([(
        "app.py".to_owned(),
        stage_one_roots("app.py", &review["app.py"]),
    )]);
    let found = facts(&inventory, &review, &candidates, &diff()).unwrap();
    assert!(found.reads.is_empty());
    assert_eq!(found.counts.not_inventoried, 1);
    assert_eq!(found.counts.byte_mismatch, 0);
}

#[test]
fn a_full_read_off_the_candidate_set_is_dropped_and_counted() {
    // a root the candidate set lacks is dropped and counted
    let dir = repo(&[("app.py", APP.as_bytes())]);
    let inventory = Inventory::load(dir.path()).unwrap();
    let review = review_files(&[("app.py", APP)]);
    let q_use = APP.find("use(q)").unwrap() + 4;
    let only_q = BTreeMap::from([("app.py".to_owned(), BTreeSet::from([(q_use, q_use + 1)]))]);
    let found = facts(&inventory, &review, &only_q, &diff()).unwrap();
    assert_eq!(found.reads["app.py"].len(), 1);
    assert_eq!(found.counts.stage1_missing, 1);
}

const DEPS: &str = "from fastapi import APIRouter, Depends\nr = APIRouter()\ndef dep():\n    return 1\n@r.get(\"/{item_id}\")\ndef f(item_id: int, NAME=Depends(dep)):\n    return item_id\n";

/// T5: `self` or `cls` carrying a `Depends` default is the only unclassified formal: the row
/// exists, its `formals_classified` flag is false and the handler has no read.
#[test]
fn self_or_cls_as_the_only_unclassified_formal_gives_a_row_and_no_read() {
    for name in ["self", "cls"] {
        let source = DEPS.replace("NAME", name);
        let (registrations, reads) = produce(&[("x.py", source.as_bytes())]);
        let [row] = &registrations[..] else {
            panic!("{name}: {registrations:?}");
        };
        assert!(!row.formals_classified, "{name}");
        assert_eq!(row.admission, Admission::Admitted, "{name}");
        assert_eq!(row.callback.name, "f", "{name}");
        assert_eq!(row.method, "get", "{name}");
        assert!(row.exact && row.order == 0, "{name}");
        assert!(reads.is_empty(), "{name}: {reads:?}");
        assert!(
            stage_one_roots("x.py", &parse("x.py", &source)).is_empty(),
            "{name}"
        );
    }
}

/// T5 control: `self: str` classifies, the row is flagged true and `item_id` is read; `self` is
/// never a read.
#[test]
fn self_with_a_scalar_annotation_is_classified_and_never_read() {
    let source = "from fastapi import APIRouter\nr = APIRouter()\n@r.get(\"/{item_id}\")\ndef f(item_id: int, self: str):\n    return item_id + self\n";
    let (registrations, reads) = produce(&[("x.py", source.as_bytes())]);
    let [row] = &registrations[..] else {
        panic!("{registrations:?}");
    };
    assert!(row.formals_classified);
    let tokens: Vec<&str> = reads.iter().map(|r| r.token.as_str()).collect();
    assert_eq!(tokens, ["item_id"]);
}

/// #1079, the cookie-name member, checked with `python3.13` (2026-12): `compile()` and
/// `tokenize.detect_encoding` read `# coding: utf-8é` and `# coding: utf8é` by their ASCII prefix
/// (`utf-8`, `utf8`) and accept the file, so the reader, which reads the same prefix, does not
/// refuse it (a refusal would be stricter than Python). A name that Python reads as `ascii`
/// still refuses a byte above 0x7F.
#[test]
fn a_cookie_name_followed_by_a_non_ascii_character_is_read_by_its_ascii_prefix() {
    use super::module::ModuleCensus;
    for header in [
        "# coding: utf-8é",
        "# coding: utf8é",
        "# -*- coding: utf-8é -*-",
    ] {
        let source = format!("{header}\nx = 1\n");
        assert!(
            ModuleCensus::build(&parse("c.py", &source)).is_some(),
            "{header}"
        );
    }
    let ascii = "# coding: ascii\nx = 'é'\n";
    assert!(ModuleCensus::build(&parse("c.py", ascii)).is_none());
}

/// The reads a review would take from `source` with every line changed.
fn review_reads(source: &str) -> usize {
    let dir = repo(&[("app.py", source.as_bytes())]);
    let inventory = Inventory::load(dir.path()).unwrap();
    let review = review_files(&[("app.py", source)]);
    let candidates = BTreeMap::from([(
        "app.py".to_owned(),
        stage_one_roots("app.py", &review["app.py"]),
    )]);
    let lines = BTreeMap::from([("app.py".to_owned(), (1..=40).collect())]);
    let found = facts(&inventory, &review, &candidates, &lines).unwrap();
    found.reads.get("app.py").map_or(0, Vec::len)
}

const OPTIONS_HEAD: &str = "from fastapi import APIRouter, Depends\nfrom fastapi.responses import PlainTextResponse\nfrom fastapi.routing import APIRoute\nr = APIRouter()\ndef dep():\n    return 1\ndef make(name):\n    return dep\ndef wrap(route):\n    return \"x\"\nclass Custom(APIRoute):\n    pass\nextra = {}\n";

/// Round 1, ruling 2: every keyword the registration signatures of FastAPI 0.115.12 to 0.138.0
/// accept (`get` and the other verbs, `api_route`, `add_api_route`, `websocket`), and an unknown
/// one, `**kw` and `*args`, classified. A review takes a read only where the native option ruling
/// proves the site's options inert.
#[test]
fn only_registrations_whose_options_are_proved_inert_give_facts() {
    let verb = |options: &str| {
        format!("{OPTIONS_HEAD}@r.get(\"/p\", {options})\ndef f(q: str):\n    return q\n")
    };
    let api_route = |options: &str| {
        format!("{OPTIONS_HEAD}@r.api_route(\"/p\", {options})\ndef f(q: str):\n    return q\n")
    };
    let install = |options: &str| {
        format!(
            "{OPTIONS_HEAD}def f(q: str):\n    return q\nr.add_api_route(\"/p\", f, {options})\n"
        )
    };
    let socket = |options: &str| {
        format!(
            "{OPTIONS_HEAD}@r.websocket(\"/p\", {options})\nasync def f(q: str):\n    return q\n"
        )
    };
    let inert = [
        verb("response_model=int"),
        verb("status_code=201"),
        verb("tags=[\"a\"]"),
        verb("dependencies=[Depends(dep)]"),
        verb("summary=\"s\""),
        verb("openapi_extra={}"),
        verb("responses={404: {}}"),
        verb("deprecated=True"),
        verb("include_in_schema=False"),
        verb("response_model_exclude_none=True"),
        verb("response_class=PlainTextResponse"),
        verb("name=\"n\""),
        verb("operation_id=\"o\""),
        api_route("methods=[\"GET\"]"),
        install("methods=[\"GET\"]"),
        socket("name=\"n\""),
    ];
    let refused = [
        verb("description=\"d\""),
        verb("response_description=\"d\""),
        verb("response_model_include={\"a\"}"),
        verb("response_model_exclude={\"a\"}"),
        verb("response_model_by_alias=False"),
        verb("response_model_exclude_unset=True"),
        verb("response_model_exclude_defaults=True"),
        verb("callbacks=[]"),
        verb("generate_unique_id_function=wrap"),
        verb("dependencies=[Depends(make(\"a\"))]"),
        verb("mystery=1"),
        verb("**extra"),
        api_route("methods=[\"GET\"], generate_unique_id_function=wrap"),
        install("route_class_override=Custom"),
        install("strict_content_type=False"),
        install("generate_unique_id_function=wrap"),
        install("*extra"),
        socket("dependencies=[Depends(dep)]"),
    ];
    let mut wrong: Vec<(bool, String)> = Vec::new();
    for (expected, sources) in [(true, &inert[..]), (false, &refused[..])] {
        for source in sources {
            if (review_reads(source) == 1) != expected {
                let site = &source[OPTIONS_HEAD.len()..];
                wrong.push((expected, site.to_owned()));
            }
        }
    }
    assert!(wrong.is_empty(), "(fact expected, site): {wrong:#?}");
}

/// Control: a constructor option that can replace the endpoint already withholds the read.
#[test]
fn a_constructor_id_function_already_withholds_the_read() {
    let source = "from fastapi import APIRouter\ndef wrap(route):\n    return \"x\"\nr = APIRouter(generate_unique_id_function=wrap)\n@r.get(\"/p\")\ndef f(q: str):\n    return q\n";
    assert_eq!(review_reads(source), 0);
}
