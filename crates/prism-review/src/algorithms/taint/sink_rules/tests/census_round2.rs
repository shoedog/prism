//! Round-2 review controls of the census: parent-only children, read positions, every
//! contributing edge of a child, and the languages with no operand candidates (S2-WC).

use super::census_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::{join, Admission};
use crate::algorithms::taint::sink_rules::census_pins::pending_children;
use crate::algorithms::taint::sink_rules::old_visits::{Family, Observation, Tag, Visit};
use std::collections::BTreeMap;

fn admission(file: &str, line: usize) -> Admission {
    Admission {
        input: "fixture".into(),
        variant: "baseline".into(),
        file: file.into(),
        line,
        category: "taint_sink".into(),
        severity: "warning".into(),
    }
}

fn span_of(parsed: &ParsedFile, context: &str, needle: &str) -> (usize, usize) {
    let start = at(parsed, context, needle);
    (start, start + needle.len())
}

fn visit(
    file: &str,
    line: usize,
    family: Family,
    detector: (usize, usize),
    path: Option<(usize, Option<usize>)>,
    operand: Option<(usize, usize)>,
) -> Visit {
    Visit {
        round: 0,
        file: file.into(),
        line,
        family,
        tag: Tag::Name("=run".into()),
        detector: Some(detector),
        path,
        operand,
        guard: Vec::new(),
    }
}

fn files(name: &str, source: &str, language: Language) -> BTreeMap<String, ParsedFile> {
    BTreeMap::from([(
        name.to_string(),
        ParsedFile::parse(name, source, language).unwrap(),
    )])
}

fn observed(visits: Vec<Visit>) -> Observation {
    Observation {
        rounds: vec![Vec::new()],
        visits,
    }
}

#[test]
fn a_parent_only_child_is_emitted_only_for_a_parent_without_an_operand_child() {
    let files = files(
        "a.js",
        "function f(x) {\n  run(x);\n}\n",
        Language::JavaScript,
    );
    let parsed = &files["a.js"];
    let detector = span_of(parsed, "run(x)", "run");
    let operand = span_of(parsed, "run(x)", "x");
    let edge = visit(
        "a.js",
        2,
        Family::Structured,
        detector,
        Some((0, Some(0))),
        Some(operand),
    );
    let line_hit = visit("a.js", 2, Family::GoPrimary, detector, None, None);
    let both = observed(vec![edge, line_hit.clone()]);
    let children = pending_children(&both, &files);
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].operand, Some((operand.0, operand.1)));
    let census = join(&[admission("a.js", 2)], &both, &children, &files);
    assert_eq!(census.count("children.total"), 1);
    // Control: a parent with only the line hit still gets its pending child.
    let only = observed(vec![line_hit]);
    let children = pending_children(&only, &files);
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].operand, None);
    let census = join(&[admission("a.js", 2)], &only, &children, &files);
    assert_eq!(census.count("parents.old_only.reason.pending"), 1);
}

#[test]
fn a_destination_inside_a_string_literal_is_not_a_read_position() {
    let c = "void f(char *path) {\n  fopen(path, \"r\");\n}\n";
    let run = observe(
        &[("a.c", c, Language::C)],
        &config("a.c", 1, &["=fopen"]),
        |files| {
            let parsed = &files["a.c"];
            let from = loc(
                parsed,
                "path",
                at(parsed, "f(char *path)", "path"),
                VarAccessKind::Def,
                1,
                true,
            );
            let to = loc(
                parsed,
                "r",
                at(parsed, "\"r\"", "r"),
                VarAccessKind::Use,
                1,
                true,
            );
            vec![flow(from, to)]
        },
    );
    let literal = run.observation.visits[0].operand.unwrap();
    assert_eq!(&run.files["a.c"].source[literal.0..literal.1], "r");
    let children = pending_children(&run.observation, &run.files);
    assert!(children.is_empty());
    let census = census_of(&run, &children);
    assert_eq!(census.count("multi_rd.unknown"), 0);
    assert_eq!(census.count("parents.old_only.reason.unreached"), 1);
    // Control: the identifier argument is a read.
    let run = observe(
        &[("a.c", c, Language::C)],
        &config("a.c", 1, &["=fopen"]),
        |files| {
            let parsed = &files["a.c"];
            let from = loc(
                parsed,
                "path",
                at(parsed, "f(char *path)", "path"),
                VarAccessKind::Def,
                1,
                true,
            );
            let to = loc(
                parsed,
                "path",
                at(parsed, "fopen(path", "path"),
                VarAccessKind::Use,
                1,
                true,
            );
            vec![flow(from, to)]
        },
    );
    let children = pending_children(&run.observation, &run.files);
    assert_eq!(children.len(), 1);
    assert_eq!(
        census_of(&run, &children).count("parents.old_only.reason.pending"),
        1
    );
    // Control: a substitution identifier inside a template literal is a read.
    let js = "function f(x) {\n  run(`a${x}`);\n}\n";
    let files = files("a.js", js, Language::JavaScript);
    let parsed = &files["a.js"];
    let detector = span_of(parsed, "run(", "run");
    let operand = span_of(parsed, "${x}", "x");
    let template = visit(
        "a.js",
        2,
        Family::Configured,
        detector,
        Some((0, Some(0))),
        Some(operand),
    );
    assert_eq!(pending_children(&observed(vec![template]), &files).len(), 1);
}

#[test]
fn a_child_keeps_every_contributing_edge_in_either_order() {
    let source = "function f(x, y, c) {\n  if (c) { x = 1; }\n  audit(y + x);\n}\n";
    let config = config("a.js", 1, &["=audit"]);
    for x_first in [false, true] {
        let run = observe(
            &[("a.js", source, Language::JavaScript)],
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
        let children = pending_children(&run.observation, &run.files);
        let census = census_of(&run, &children);
        assert_eq!(census.count("children.total"), 1, "{x_first}");
        assert_eq!(census.count("multi_rd.children"), 1, "{x_first}");
        assert_eq!(census.count("multi_rd.keys"), 1, "{x_first}");
    }
}

#[test]
fn java_bash_and_lua_calls_give_no_operand_candidate_and_js_does() {
    let cases = [
        (
            "a.java",
            "class A {\n  void f(String x) {\n    run(x);\n  }\n}\n",
            Language::Java,
            3,
        ),
        ("a.sh", "run \"$x\"\n", Language::Bash, 1),
        ("a.lua", "run(x)\n", Language::Lua, 1),
        (
            "a.js",
            "function f(x) {\n  run(x);\n}\n",
            Language::JavaScript,
            2,
        ),
    ];
    for (name, source, language, line) in cases {
        let files = files(name, source, language);
        let parsed = &files[name];
        let detector = span_of(parsed, "run", "run");
        let operand = if language == Language::Bash {
            span_of(parsed, "$x", "x")
        } else {
            span_of(parsed, "run(x)", "x")
        };
        let v = visit(
            name,
            line,
            Family::Configured,
            detector,
            Some((0, Some(0))),
            Some(operand),
        );
        let observation = observed(vec![v]);
        let children = pending_children(&observation, &files);
        assert_eq!(
            children.len(),
            usize::from(language == Language::JavaScript),
            "{name}"
        );
        let census = join(&[admission(name, line)], &observation, &children, &files);
        let reason = if language == Language::JavaScript {
            "pending"
        } else {
            "unreached"
        };
        assert_eq!(
            census.count(&format!("parents.old_only.reason.{reason}")),
            1,
            "{name}"
        );
    }
}
