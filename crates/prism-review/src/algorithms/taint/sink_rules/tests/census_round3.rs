//! Round-4 review controls of the census: keyword labels, per-edge decisions in the
//! multi-definition bucket, the positive read-node list, and the uncovered call shapes (S2-WC).

use super::census_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::{join, Admission, Refusal};
use crate::algorithms::taint::sink_rules::census_pins::{pending_children, READ_KINDS};
use crate::algorithms::taint::sink_rules::old_visits::{Family, Observation, Tag, Visit};
use std::collections::BTreeMap;

fn span_of(parsed: &ParsedFile, context: &str, needle: &str) -> (usize, usize) {
    let start = at(parsed, context, needle);
    (start, start + needle.len())
}

fn edge_visit(
    name: &str,
    line: usize,
    detector: (usize, usize),
    operand: Option<(usize, usize)>,
) -> Visit {
    Visit {
        round: 0,
        file: name.into(),
        line,
        family: Family::Configured,
        tag: Tag::Name("=run".into()),
        detector: Some(detector),
        path: operand.map(|_| (0, Some(0))),
        operand,
        guard: Vec::new(),
    }
}

fn parsed_files(name: &str, source: &str, language: Language) -> BTreeMap<String, ParsedFile> {
    BTreeMap::from([(
        name.to_string(),
        ParsedFile::parse(name, source, language).unwrap(),
    )])
}

/// Children for one edge-driven visit whose destination is `destination` of `context`.
fn children_at(
    name: &str,
    source: &str,
    language: Language,
    line: usize,
    context: &str,
    destination: &str,
    nth: usize,
) -> usize {
    let files = parsed_files(name, source, language);
    let parsed = &files[name];
    let detector = span_of(parsed, "run", "run");
    let base = parsed.source.find(context).unwrap();
    let start = base
        + context
            .match_indices(destination)
            .nth(nth)
            .expect("destination")
            .0;
    let visit = edge_visit(
        name,
        line,
        detector,
        Some((start, start + destination.len())),
    );
    let observation = Observation {
        rounds: vec![Vec::new()],
        visits: vec![visit],
    };
    pending_children(&observation, &files).len()
}

#[test]
fn a_keyword_label_is_not_an_operand_but_its_value_is() {
    let py = "def f(name):\n    return run(\"t\", name=name)\n";
    // `name=name`: the first `name` is the label, the second the value.
    assert_eq!(
        children_at("a.py", py, Language::Python, 2, "name=name", "name", 0),
        0
    );
    assert_eq!(
        children_at("a.py", py, Language::Python, 2, "name=name", "name", 1),
        1
    );
    // The same for a JS object property: the key is a label, the value a read.
    let js = "function f(v) {\n  run({ k: v });\n}\n";
    assert_eq!(
        children_at("a.js", js, Language::JavaScript, 2, "{ k: v }", "k", 0),
        0
    );
    assert_eq!(
        children_at("a.js", js, Language::JavaScript, 2, "{ k: v }", "v", 0),
        1
    );
}

#[test]
fn the_accepted_read_kinds_are_exactly_this_list() {
    assert_eq!(
        READ_KINDS,
        [
            "identifier",
            "shorthand_property_identifier",
            "this",
            "member_expression",
            "attribute",
            "selector_expression",
            "field_expression",
            "subscript_expression",
            "subscript",
            "index_expression",
        ]
    );
}

#[test]
fn a_go_rune_literal_is_not_a_read_but_an_identifier_is() {
    let go = "package p\nfunc f(x string) {\n\trun(x, 'r')\n}\n";
    assert_eq!(
        children_at("a.go", go, Language::Go, 3, "run(x, 'r')", "'r'", 0),
        0
    );
    assert_eq!(
        children_at("a.go", go, Language::Go, 3, "run(x, 'r')", "x", 0),
        1
    );
}

const SOURCE: &str = "function f(x, y, c) {\n  if (c) { x = 1; }\n  audit(y + x);\n}\n";

#[test]
fn the_multi_definition_bucket_uses_each_edges_own_decision() {
    let config = config("a.js", 1, &["=audit"]);
    let cases: [(Refusal, Option<Refusal>, usize); 3] = [
        // y unresolved, both x edges cleansed: the x edges are not eligible.
        (Refusal::UnresolvedBinding, Some(Refusal::CleansedOrSafe), 0),
        // x edges unresolved: eligible and reached by two definitions.
        (Refusal::CleansedOrSafe, Some(Refusal::UnresolvedBinding), 1),
        (
            Refusal::UnresolvedBinding,
            Some(Refusal::UnresolvedBinding),
            1,
        ),
    ];
    for x_first in [false, true] {
        for (y_decision, x_decision, expected) in cases {
            let run = observe(
                &[("a.js", SOURCE, Language::JavaScript)],
                &config,
                |files| {
                    let parsed = &files["a.js"];
                    let use_at = ("audit(y + x)", 1);
                    let path = |def: (&str, usize), name: &str| {
                        let from = loc(
                            parsed,
                            name,
                            at(parsed, def.0, name),
                            VarAccessKind::Def,
                            def.1,
                            true,
                        );
                        let to = loc(
                            parsed,
                            name,
                            at(parsed, use_at.0, name),
                            VarAccessKind::Use,
                            1,
                            true,
                        );
                        flow(from, to)
                    };
                    let y = path(("x, y, c", 1), "y");
                    let x_formal = path(("function f(x", 1), "x");
                    let x_branch = path(("{ x = 1", 1), "x");
                    if x_first {
                        vec![x_formal, x_branch, y]
                    } else {
                        vec![y, x_formal, x_branch]
                    }
                },
            );
            let mut children = pending_children(&run.observation, &run.files);
            for child in &mut children {
                let (round, path, edge) = child.edge.unwrap();
                let name = run.observation.rounds[round][path].edges[edge]
                    .to
                    .var_name();
                let reason = if name == "y" {
                    Some(y_decision)
                } else {
                    x_decision
                };
                child.decision = crate::algorithms::taint::sink_rules::census::Decision::Refused(
                    reason.unwrap(),
                );
            }
            let census = census_of(&run, &children);
            assert_eq!(census.count("children.total"), 1);
            assert_eq!(
                census.count("multi_rd.children"),
                expected,
                "{x_first} {x_decision:?}"
            );
        }
    }
}

#[test]
fn uncovered_call_shapes_give_no_candidate_but_a_spanless_visit_still_gets_a_parent_child() {
    let cases = [
        (
            "a.java",
            "class A {\n  Object f(String x) {\n    return new Run(x);\n  }\n}\n",
            Language::Java,
            "Run",
            "Run(x)",
            "x",
        ),
        (
            "a.cpp",
            "void f(int x) {\n  new Run(x);\n}\n",
            Language::Cpp,
            "Run",
            "Run(x)",
            "x",
        ),
        (
            "a.rs",
            "fn f(x: i32) {\n    run!(x);\n}\n",
            Language::Rust,
            "run",
            "run!(x)",
            "x",
        ),
    ];
    for (name, source, language, callee, context, operand) in cases {
        let files = parsed_files(name, source, language);
        let parsed = &files[name];
        let detector = span_of(parsed, context, callee);
        let destination = span_of(parsed, context, operand);
        let line = parsed.source[..detector.0].matches('\n').count() + 1;
        let edge = edge_visit(name, line, detector, Some(destination));
        let spanless = edge_visit(name, line, detector, None);
        let observation = |v: Visit| Observation {
            rounds: vec![Vec::new()],
            visits: vec![v],
        };
        assert!(
            pending_children(&observation(edge), &files).is_empty(),
            "{name}"
        );
        let children = pending_children(&observation(spanless.clone()), &files);
        assert_eq!(children.len(), 1, "{name}");
        let census = join(
            &[Admission {
                input: "fixture".into(),
                variant: "baseline".into(),
                file: name.into(),
                line,
                category: "taint_sink".into(),
                severity: "warning".into(),
            }],
            &observation(spanless),
            &children,
            &files,
        );
        assert_eq!(census.count("parents.old_only.reason.pending"), 1, "{name}");
    }
}
