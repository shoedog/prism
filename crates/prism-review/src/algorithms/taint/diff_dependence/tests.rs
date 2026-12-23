use super::*;
use prism::diff::{DiffInfo, FileAnchors, ModifyType};
use prism::languages::Language;

fn site(line: usize) -> Site {
    ("f".to_string(), line)
}

/// Path sources known by their lines only.
fn lines(sources: &[usize]) -> Sources {
    let unknown = || BTreeSet::from([(0, 0)]);
    sources
        .iter()
        .map(|line| (site(*line), unknown()))
        .collect()
}

/// Whether a flow `source -> sink` is pre-existing for a diff adding `added` and deleting at
/// `anchors`.
fn preexisting(
    (language, text): (Language, &str),
    (added, anchors): (&[usize], &[usize]),
    (source, sink): (usize, usize),
) -> bool {
    let parsed = ParsedFile::parse("f", text, language).unwrap();
    let files = BTreeMap::from([("f".to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: "f".into(),
            modify_type: ModifyType::Modified,
            diff_lines: added.iter().copied().collect(),
        }],
    };
    let anchors = FileAnchors {
        lines: anchors.iter().copied().collect(),
        ..FileAnchors::default()
    };
    let anchors = DeletionAnchors::from([("f".to_string(), anchors)]);
    DiffTouch::new(&files, &diff, &anchors, &[]).is_preexisting(&site(sink), &lines(&[source]))
}

const PY: (Language, &str) = (
    Language::Python,
    "import os\n\n@guard\ndef f(a):\n    b = a\n    run(b)\n\nx = 1\ndef g():\n    pass\n",
);

#[test]
fn decorator_lines_belong_to_the_python_function() {
    assert!(!preexisting(PY, (&[3], &[]), (5, 6)));
    assert!(!preexisting(PY, (&[], &[4]), (5, 6)));
    assert!(preexisting(PY, (&[1, 8, 10], &[2, 9]), (5, 6)));
}

#[test]
fn a_module_level_site_counts_only_its_own_line() {
    assert!(!preexisting(PY, (&[8], &[]), (8, 8)));
    assert!(preexisting(PY, (&[1, 5], &[]), (8, 8)));
}

#[test]
fn typescript_method_decorators_belong_to_the_method() {
    let ts = (
        Language::TypeScript,
        "class C {\n  other() {}\n  @UseGuards(G)\n  @Get('a')\n  a(q: string) {\n    run(q);\n  }\n}\n",
    );
    assert!(!preexisting(ts, (&[3], &[]), (5, 6)));
    assert!(preexisting(ts, (&[2], &[]), (5, 6)));
}

#[test]
fn siblings_that_share_a_line_both_hold_it() {
    let js = (
        Language::JavaScript,
        "on((a) => {\n  p(a);\n}, (b) => {\n  run(b);\n});\nconst x = 1;\n",
    );
    assert!(!preexisting(js, (&[2], &[]), (3, 4)));
    assert!(preexisting(js, (&[2], &[]), (4, 4)));
    assert!(preexisting(js, (&[6], &[]), (3, 4)));
}

#[test]
fn a_parse_error_around_the_site_proves_nothing() {
    let broken = (
        Language::JavaScript,
        "function f(a) {\n  const b = ((a;\n  run(a);\n}\nfunction g() {\n  return 1;\n}\n",
    );
    assert!(!preexisting(broken, (&[6], &[]), (1, 3)));
}

#[test]
fn unknown_explicit_or_unloaded_sources_prove_nothing() {
    let parsed = ParsedFile::parse("f", PY.1, PY.0).unwrap();
    let files = BTreeMap::from([("f".to_string(), parsed)]);
    let diff = DiffInput { files: vec![] };
    let anchors = DeletionAnchors::new();
    let explicit = [site(5)];
    let of = |explicit| DiffTouch::new(&files, &diff, &anchors, explicit);
    let sources = lines(&[5]);
    assert!(of(&[]).is_preexisting(&site(6), &sources));
    assert!(!of(&[]).is_preexisting(&site(6), &Sources::new()));
    assert!(!of(&explicit).is_preexisting(&site(6), &sources));
    let elsewhere = Sources::from([(("missing".to_string(), 1), BTreeSet::new())]);
    assert!(!of(&[]).is_preexisting(&site(6), &elsewhere));
}

/// Review round 1: a smaller callable that only shares the line of the source or of the sink.
#[test]
fn code_beside_a_smaller_callable_belongs_to_the_function_around_it() {
    let arrows = (
        Language::JavaScript,
        "function h(req) {\n  const a = xs.map((n) => n); const c = req.q;\n  check(c);\n  const b = xs.map((n) => n); run(c);\n}\nfunction g() {\n  return 1;\n}\n",
    );
    assert!(!preexisting(arrows, (&[], &[3]), (2, 4)));
    assert!(preexisting(arrows, (&[7], &[]), (2, 4)));
    let callback = (
        Language::JavaScript,
        "function h(c) {\n  check(c);\n  run(c, (e) => {\n    log(e);\n  });\n}\n",
    );
    assert!(!preexisting(callback, (&[], &[2]), (3, 3)));
}

#[test]
fn a_deletion_anchor_on_a_module_level_site_counts() {
    assert!(!preexisting(PY, (&[], &[8]), (8, 8)));
}

/// The value a path starts with tells whose function the line `const .. = (req) => {` is.
#[test]
fn the_bytes_of_a_source_choose_its_function() {
    let text = "function f(r) {\n  r.get((req) => {\n    run(req);\n  });\n  r.x = 1;\n}\n";
    let parsed = ParsedFile::parse("f", text, Language::JavaScript).unwrap();
    let files = BTreeMap::from([("f".to_string(), parsed)]);
    let diff = DiffInput {
        files: vec![DiffInfo {
            file_path: "f".into(),
            modify_type: ModifyType::Modified,
            diff_lines: BTreeSet::from([5]),
        }],
    };
    let anchors = DeletionAnchors::new();
    let touch = DiffTouch::new(&files, &diff, &anchors, &[]);
    let from = |name: &str| {
        let start = text.find(name).unwrap();
        let spans = BTreeSet::from([(start, start + name.len())]);
        touch.is_preexisting(&site(3), &Sources::from([(site(2), spans)]))
    };
    assert!(from("req"));
    assert!(!from("r.get"));
    // Known by its line only: both functions hold it.
    assert!(!touch.is_preexisting(&site(3), &lines(&[2])));
}

#[test]
fn the_definition_below_a_deleted_decorator_is_touched() {
    let text = "x = 1\n\n# c\n@other\ndef f(a):\n    run(a)\n\ndef g(a):\n    run(a)\n";
    let parsed = ParsedFile::parse("f", text, Language::Python).unwrap();
    let files = BTreeMap::from([("f".to_string(), parsed)]);
    let diff = DiffInput { files: vec![] };
    let at = FileAnchors {
        next_definition: BTreeSet::from([2]),
        ..FileAnchors::default()
    };
    let anchors = DeletionAnchors::from([("f".to_string(), at)]);
    let touch = DiffTouch::new(&files, &diff, &anchors, &[]);
    assert!(!touch.is_preexisting(&site(6), &lines(&[6])));
    assert!(touch.is_preexisting(&site(9), &lines(&[9])));
}
