//! R2 shares marked inputs with the host's differential span probes.
use super::*;

pub(super) fn live_and_observed(req: &Request<'_, '_>) -> AssignmentSpanObservation {
    let run = |observe| super::super::super::collect(Request { ..*req }, observe);
    let (live, _) = run(false);
    let (enabled, observed) = run(true);
    let projected: Vec<_> = observed.iter().map(|r| r.span.clone()).collect();
    assert_eq!(
        live,
        projected,
        "{:?} {:?}",
        req.route,
        req.owner.byte_range()
    );
    assert_eq!(enabled, projected);
    assert_eq!(
        req.file
            .observe_assignment_lvalue_spans(&req.owner, req.lines, req.route, req.census),
        observed
    );
    observed
}

// The standalone public API always uses Query. Run both production routes
// internally on precisely the files and owners exercised by the AST adapter.
pub(super) fn witness_owners() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let local = dir.join("xread_tools/s6");
    let frames: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&std::fs::read_to_string(local.join("witness-owners.json")).unwrap())
            .unwrap();
    for (fixture, frame) in frames {
        let (lang, stem) = fixture.split_once('/').unwrap();
        let mut path = local.join(stem).with_extension(lang);
        if !path.exists() {
            path = dir
                .join("fixtures/dfg_xread")
                .join(&fixture)
                .with_extension(lang);
        }
        let source = std::fs::read_to_string(&path).unwrap();
        let file = ParsedFile::parse(
            path.to_str().unwrap(),
            &source,
            if lang == "c" { C } else { Cpp },
        )
        .unwrap();
        let census = CMacroCensus::of_file(&file);
        let mut owners = Vec::new();
        for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
            owners.push(format!("{}..{}", owner.start_byte(), owner.end_byte()));
            let (lo, hi) = file.node_line_range(&owner);
            let lines = (lo..=hi).collect();
            for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
                live_and_observed(&Request {
                    file: &file,
                    owner,
                    lines: &lines,
                    route,
                    census: &census,
                });
            }
        }
        assert_eq!(serde_json::json!(owners), frame["owners"]);
    }
}

fn cases(group: &str) {
    let rows: BTreeMap<String, BTreeMap<String, String>> =
        serde_json::from_str(include_str!("../../../tests/xread_tools/s6/r2-cases.json")).unwrap();
    assert!(!rows[group].is_empty());
    for (id, src) in &rows[group] {
        if group == "census" {
            let census = CMacroCensus::of_file(&parse(Cpp, &src.replace('@', "")));
            assert_eq!(census.incomplete(), id.starts_with("incomplete-"), "{id}");
            assert_eq!(census.len(), usize::from(src.contains("#define M")), "{id}");
        }
        check(Cpp, src);
    }
}

#[test]
fn xread_s6_discard_and_lambda_scope() {
    cases("discard");
    // Unlike DISCARD, this malformed linkage encloses a clean function in ERROR.
    let src = r#"extern "C" { void f(){int (h)(1);} )"#;
    let file = parse(Cpp, src);
    let f = syntax(&file, "int (h)", "function_definition");
    assert!(f.parent().unwrap().is_error());
    assert!(file.all_functions().contains(&f));
    check(Cpp, src);
    check(Cpp, r#"extern "C" { void f(){int (@h)(1);} }"#);
}

#[test]
fn xread_s6_enclosing_callee() {
    cases("callee");
    for head in [
        "(PICK())",
        "obj.PICK()",
        "N::PICK()",
        "PICK().take",
        "PICK()()",
    ] {
        check(
            Cpp,
            &format!("#define PICK() DROP\nvoid f(){{{head}([]{{int (h)(1);}});}}"),
        );
    }
}

#[test]
fn xread_s6_keyword_prefix() {
    cases("keyword");
    check_source(
        Cpp,
        "void f(bool x){if(x and x) int (n)(1);}",
        None,
        Some("#define and X\n"),
    );
}

#[test]
fn xread_s6_hidden_qualification() {
    cases("qualification");
}

fn no_gains(file: &ParsedFile, facts: usize, incomplete: bool) {
    let census = CMacroCensus::of_file(file);
    assert_eq!((census.len(), census.incomplete()), (facts, incomplete));
    for owner in std::iter::once(file.tree.root_node()).chain(file.all_functions()) {
        let (lo, hi) = file.node_line_range(&owner);
        let lines = (lo..=hi).collect();
        for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
            let obs = live_and_observed(&Request {
                file,
                owner,
                lines: &lines,
                route,
                census: &census,
            });
            assert!(
                obs.iter().all(|r| r.rule_id != "builtin-recovery"),
                "{obs:?}"
            );
        }
    }
}

#[test]
fn xread_s6_identifier_spellings() {
    cases("spelling");
    // A text-only include may record the other spelling without marking
    // the census incomplete. The token check must work independently.
    for (key, spelling) in [(r"\u00e9", "é"), ("é", r"\U000000E9")] {
        let mut file = parse(Cpp, &format!("void f(){{int({spelling}), g(7);}}"));
        file.set_c_census_texts(
            BTreeMap::from([("defs.inc".into(), format!("#define {key} 0\n"))]).into(),
        );
        no_gains(&file, 1, false);
    }
}

#[test]
fn xread_s6_incomplete_and_digit_separator() {
    cases("census");
    for (facts, prefix) in ["", "#define M 2\n"].into_iter().enumerate() {
        let mut file = parse(
            Cpp,
            &format!("{prefix}void f(){{int (h)(1); int (*p)[2]=0;}}"),
        );
        file.mark_c_family_skipped_in_repo();
        no_gains(&file, facts, true);
    }
}
