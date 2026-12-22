use super::*;
use std::{collections::BTreeMap, sync::Arc};

#[path = "builtin_declarators_tests.rs"]
mod builtin;
#[path = "updates_tests.rs"]
mod updates;
#[path = "vla_bound_tests.rs"]
mod vla;

#[test]
fn xread_s1m_macro_facts_distinguish_purity() {
    let p = ParsedFile::parse(
        "a.c",
        "#define ID(x) (x)\n#define STEP(x) (x++)\n",
        Language::C,
    )
    .unwrap();
    let census = CMacroCensus::of_file(&p);
    assert_ne!(
        census.get("ID"),
        census.get("STEP"),
        "the census must distinguish a parameter read from an update"
    );
}

#[test]
fn xread_s1a_evaluation_and_array_bundles_keep_exact_geometry() {
    let source = "int f(int o) {\n int a[2];\n int n = sizeof(o = 1) + sizeof(int[o++]);\n int q = _Alignof(int[o]);\n return a[0]+n+q;\n}";
    let p = ParsedFile::parse("a.c", source, Language::C).unwrap();
    let census = CMacroCensus::of_file(&p);
    for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
        let request = Request {
            file: &p,
            owner: p.tree.root_node(),
            lines: &(1..=7).collect(),
            route,
            census: &census,
        };
        let (old, _) = legacy::collect(&request, DefSiteDispatch::C, false);
        let (new, ledger) = collect(request, true);
        // S1a preserved the full sizeof bundles until S4b. Restore only
        // S4b's removals and compare their original geometry and multiplicity.
        let mut historical = new.clone();
        historical.extend(
            ledger
                .removed
                .iter()
                .filter(|c| c.rule_id == "fixed-evaluation")
                .map(|c| c.span.clone()),
        );
        historical.sort_by_key(|s| (s.line, s.start_byte, s.end_byte));
        let type_bound_update = PathSpan {
            path: crate::access_path::AccessPath::simple("o"),
            line: 3,
            start_byte: 62,
            end_byte: 63,
        };
        let mut nodes = vec![p.tree.root_node()];
        while let Some(node) = nodes.pop() {
            nodes.extend(node.named_children(&mut node.walk()));
            if matches!(node.kind(), "array_declarator" | "sizeof_expression") {
                let control = if node.kind() == "sizeof_expression" {
                    &historical
                } else {
                    &new
                };
                let select = |s: &&PathSpan| {
                    node.start_byte() <= s.start_byte && s.end_byte <= node.end_byte()
                };
                let mut expected: Vec<_> = old.iter().filter(select).collect();
                if p.node_text(&node) == "sizeof(int[o++])" {
                    expected.push(&type_bound_update);
                }
                assert_eq!(
                    expected,
                    control.iter().filter(select).collect::<Vec<_>>(),
                    "{}",
                    p.node_text(&node)
                );
            }
        }
        // The assignment is unevaluated. Decision 32 restores the postfix
        // in the evaluated VLA bound that the legacy int[] span masked.
        for (text, had_exact, live_count) in [("o = 1", true, 0), ("o++", false, 1)] {
            let start = source.find(text).unwrap();
            let origins = |spans: &[PathSpan]| {
                spans
                    .iter()
                    .filter(|s| s.start_byte == start && s.end_byte == start + 1)
                    .count()
            };
            assert_eq!(origins(&old) > 0, had_exact, "{text} {route:?}");
            assert_eq!(origins(&new), live_count, "{text} {route:?}");
        }
        let wide = source.find("int[o++]").unwrap();
        assert!(old.iter().any(|s| s.start_byte == wide
            && s.end_byte == wide + 8
            && s.path.to_string() == "int[]"));
        assert!(!new
            .iter()
            .any(|s| s.start_byte == wide && s.end_byte == wide + 8));
        assert!(!new.iter().any(|s| s.path.to_string() == "a"));
        let q = source.find("_Alignof").unwrap();
        let in_alignof =
            |s: &&PathSpan| q <= s.start_byte && s.end_byte <= q + "_Alignof(int[o])".len();
        assert!(old.iter().any(|s| in_alignof(&s)));
        assert!(new.iter().filter(in_alignof).next().is_none());
        assert!(ledger.removed.iter().all(|c| matches!(
            c.rule_id,
            "c-value" | "never-evaluated" | "fixed-evaluation"
        )));
    }
}

#[test]
fn xread_s1a_macro_capture_is_not_owner_wide() {
    let source =
        "#define SET(x) ((x)=3)\nint f(int o) {\n int n = o;\n int q = SET(o);\n return n+q;\n}";
    let p = ParsedFile::parse("a.c", source, Language::C).unwrap();
    let got = p.observe_assignment_lvalue_spans(
        &p.tree.root_node(),
        &(1..=7).collect(),
        AssignmentSpanRoute::Query,
        &CMacroCensus::of_file(&p),
    );
    let read = source.find("n = o").unwrap() + 4;
    assert!(!got.iter().any(|c| c.span.start_byte == read));
    let removed = got
        .removed
        .iter()
        .find(|c| c.span.start_byte == read)
        .unwrap();
    assert!(
        removed.macro_calls.is_empty(),
        "an unrelated SET call cannot protect this span"
    );
    assert!(got
        .iter()
        .any(|c| c.span.start_byte == source.find("SET(o)").unwrap() + 4));
}

#[test]
fn xread_s1p_local_census_cache_invalidation() {
    let mut p = ParsedFile::parse("a.c", "int f(){ return 0; }", Language::C).unwrap();
    assert!(std::ptr::eq(
        p.assignment_local_census(),
        p.assignment_local_census()
    ));
    assert!(p.assignment_local_census().get("HEADER").is_none());
    for text in ["#define HEADER(x) (x)", "#define HEADER(x) x ## x"] {
        p.set_c_census_texts(Arc::new(BTreeMap::from([("defs.h".into(), text.into())])));
        assert!(
            p.assignment_census.get().is_none(),
            "stamped-text change invalidates cache"
        );
        assert_eq!(*p.assignment_local_census(), CMacroCensus::of_file(&p));
        assert!(p.assignment_local_census().get("HEADER").is_some());
    }
    p.mark_c_family_skipped_in_repo();
    assert!(p.assignment_census.get().is_none());
    assert!(p.assignment_local_census().incomplete());
    let _ = p.assignment_local_census();
    p.set_c_census_lost(Arc::new(BTreeSet::from(["missing.h".into()])));
    assert!(p.assignment_census.get().is_none());
}

#[test]
fn xread_s1p_production_dfg_records_repository_census() {
    let files = BTreeMap::from([
        (
            "a.c".to_string(),
            ParsedFile::parse(
                "a.c",
                "int f(int x) {\n int a = HEADER(x);\n return a;\n}\n",
                Language::C,
            )
            .unwrap(),
        ),
        (
            "defs.h".to_string(),
            ParsedFile::parse("defs.h", "#define HEADER(x) ((x)+1)\n", Language::C).unwrap(),
        ),
    ]);
    let repo = CMacroCensus::from_files(&files);
    assert_ne!(repo.digest(), CMacroCensus::of_file(&files["a.c"]).digest());
    let graph = crate::cpg::CodePropertyGraph::build(&files);
    assert_eq!(graph.dfg.c_macro_census_digest(), repo.digest());
}

#[test]
fn xread_s1a_non_plain_declared_name_gain_does_not_panic() {
    // `$` is accepted in identifiers by tree-sitter-c but fails the plain-identifier check.
    let source = "int f(void) {\n int x$ [[maybe_unused]] = 1;\n return 0;\n}";
    let p = ParsedFile::parse("a.c", source, Language::C).unwrap();
    let census = CMacroCensus::of_file(&p);
    for route in [AssignmentSpanRoute::Query, AssignmentSpanRoute::Manual] {
        let request = Request {
            file: &p,
            owner: p.tree.root_node(),
            lines: &(1..=4).collect(),
            route,
            census: &census,
        };
        let (_spans, _ledger) = collect(request, true);
    }
}

#[test]
fn js_default_alias_discovery_ids_skip_the_python_emitter() {
    // PR #1111 review 2 finding 3: every `emit` advances the discovery counter, so the Python
    // header emitter must not run for another language. Base order: one id per `@assign`
    // capture, then `query.gaps` and `query.go-header`, then `query.js-default-alias`.
    use crate::queries::{get_query, QueryKind};
    use tree_sitter::StreamingIterator;
    let source = "function f(o, u = o) { return u; }\n";
    let file = ParsedFile::parse("a.js", source, Language::JavaScript).unwrap();
    let owner = file.tree.root_node().named_child(0).unwrap();
    let census = CMacroCensus::of_file(&file);
    let observed = file.observe_assignment_lvalue_spans(
        &owner,
        &BTreeSet::from([1]),
        AssignmentSpanRoute::Query,
        &census,
    );
    let query = get_query(Language::JavaScript, QueryKind::Assignments).unwrap();
    let assign = query.capture_index_for_name("assign").unwrap();
    let mut cursor = tree_sitter::QueryCursor::new();
    cursor.set_byte_range(owner.byte_range());
    let mut matches = cursor.matches(query, file.tree.root_node(), source.as_bytes());
    let mut captures = 0;
    while let Some(m) = matches.next() {
        captures += m.captures.iter().filter(|c| c.index == assign).count();
    }
    let alias: Vec<_> = observed
        .iter()
        .filter(|c| c.baseline_id.emitter == "query.js-default-alias")
        .collect();
    assert!(!alias.is_empty(), "{observed:?}");
    for c in alias {
        assert_eq!(c.baseline_id.discovery, captures + 2, "{c:?}");
    }
}
