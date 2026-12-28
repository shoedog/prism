//! Round-1 review controls of the census: parent identity, pending children, publication,
//! the missing-operand split, per-parent id mapping, and the pinned known limits (S2-WC).

use super::census_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::{
    join, Admission, Census, Child, Decision, Parent, Refusal,
};
use crate::algorithms::taint::sink_rules::census_pins::pending_children;
use crate::algorithms::taint::sink_rules::old_visits::{
    callee_leaf, Family, Observation, Tag, Visit,
};
use std::collections::BTreeMap;

fn admission(line: usize) -> Admission {
    Admission {
        input: "fixture".into(),
        variant: "baseline".into(),
        file: "a.js".into(),
        line,
        category: "taint_sink".into(),
        severity: "warning".into(),
    }
}

fn go_tag() -> Tag {
    Tag::Entry {
        language: "Go".into(),
        table: "GO_CWE22_SINKS",
        ordinal: 0,
    }
}

fn synthetic_visit(
    family: Family,
    span: Option<(usize, usize)>,
    path: Option<(usize, Option<usize>)>,
    operand: Option<(usize, usize)>,
) -> Visit {
    Visit {
        round: 0,
        file: "a.js".into(),
        line: 2,
        family,
        tag: go_tag(),
        detector: span,
        path,
        operand,
        guard: Vec::new(),
    }
}

fn observation(visits: Vec<Visit>) -> Observation {
    Observation {
        rounds: vec![Vec::new()],
        visits,
    }
}

fn joined(visits: Vec<Visit>, children: &[Child]) -> Census {
    join(
        &[admission(2)],
        &observation(visits),
        children,
        &BTreeMap::new(),
    )
}

#[test]
fn one_detector_site_reached_by_two_branches_is_one_parent_with_both_channels() {
    let site = Some((4, 9));
    let edge = Some((0, Some(0)));
    for (path_branch, inline_branch) in [
        (Family::Structured, Family::GoPrimary),
        (Family::Structured, Family::JsYaml),
        (Family::Structured, Family::GoSecondary),
        (Family::FlaskPath, Family::FlaskInline),
    ] {
        let both = vec![
            synthetic_visit(path_branch, site, edge, Some((10, 11))),
            synthetic_visit(inline_branch, site, None, None),
        ];
        let census = joined(both, &[]);
        assert_eq!(census.count("parents.located"), 1, "{inline_branch:?}");
        assert_eq!(census.count("parents.multi_channel"), 1);
        assert_eq!(
            census.count(&format!("parents.channels.{}", path_branch.name())),
            1
        );
        assert_eq!(
            census.count(&format!("parents.channels.{}", inline_branch.name())),
            1
        );
        assert_eq!(census.count("visits.raw"), 2);
        // Control: another site is another parent and no parent has two channels.
        let apart = vec![
            synthetic_visit(path_branch, site, edge, Some((10, 11))),
            synthetic_visit(inline_branch, Some((20, 25)), None, None),
        ];
        let census = joined(apart, &[]);
        assert_eq!(census.count("parents.located"), 2);
        assert_eq!(census.count("parents.multi_channel"), 0);
    }
}

#[test]
fn children_of_one_site_merge_across_branches_and_unmatched_groups_keep_their_branch() {
    let site = Some((4, 9));
    let a = synthetic_visit(Family::Structured, site, Some((0, Some(0))), Some((10, 11)));
    let b = synthetic_visit(Family::GoPerPath, site, Some((0, None)), None);
    let child = |v: &Visit| Child {
        parent: Parent::of(v, (4, 9)),
        operand: Some((10, 11)),
        slot: None,
        decision: Decision::Pending,
        edge: None,
    };
    let census = joined(vec![a.clone(), b.clone()], &[child(&a), child(&b)]);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("children.total"), 1);
    // Unlocated visits keep the branch: one group per branch.
    let unlocated = vec![
        synthetic_visit(Family::Structured, None, None, None),
        synthetic_visit(Family::GoPrimary, None, None, None),
    ];
    let census = joined(unlocated, &[]);
    assert_eq!(census.count("unmatched.groups"), 2);
}

#[test]
fn a_go_site_visited_by_a_path_and_by_the_per_path_route_is_one_parent() {
    let run = observe(
        &[("main.go", GO_OPEN, Language::Go)],
        &config("main.go", 4, &[]),
        |files| {
            let parsed = &files["main.go"];
            let from = loc(
                parsed,
                "x",
                at(parsed, "_ = os.Open(x)", "x"),
                VarAccessKind::Def,
                3,
                true,
            );
            let to = loc(
                parsed,
                "x",
                at(parsed, "Open(x)", "x"),
                VarAccessKind::Use,
                3,
                true,
            );
            vec![flow(from, to)]
        },
    );
    let branches: BTreeSet<_> = run.observation.visits.iter().map(|v| v.family).collect();
    assert_eq!(
        branches,
        BTreeSet::from([Family::Structured, Family::GoPerPath])
    );
    let census = census_of(&run, &[]);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("parents.multi_channel"), 1);
}

const PY_OPEN: &str = "def f(x):\n    handle = open(x)\n    return handle\n";

fn open_run(destination: &str) -> Run {
    observe(
        &[("a.py", PY_OPEN, Language::Python)],
        &config("a.py", 1, &["=open"]),
        |files| {
            let parsed = &files["a.py"];
            let from = loc(
                parsed,
                "x",
                at(parsed, "def f(x)", "x"),
                VarAccessKind::Def,
                1,
                true,
            );
            let name = if destination == "target" {
                "handle"
            } else {
                "x"
            };
            let context = if destination == "target" {
                "handle = open"
            } else {
                "open(x)"
            };
            let to = loc(
                parsed,
                name,
                at(parsed, context, name),
                VarAccessKind::Use,
                1,
                true,
            );
            vec![flow(from, to)]
        },
    )
}

#[test]
fn an_edge_destination_outside_every_operand_candidate_gives_no_child() {
    let run = open_run("target");
    let visit = &run.observation.visits[0];
    let target = run.files["a.py"].source.find("handle").unwrap();
    assert_eq!(visit.operand, Some((target, target + "handle".len())));
    assert!(pending_children(&run.observation, &run.files).is_empty());
    let census = census_of(&run, &pending_children(&run.observation, &run.files));
    assert_eq!(census.count("children.total"), 0);
    assert_eq!(census.count("parents.old_only.reason.unreached"), 1);
    // Control: a destination inside the call's argument is a pending child at that operand.
    let run = open_run("argument");
    let children = pending_children(&run.observation, &run.files);
    let arg = run.files["a.py"].source.find("open(x)").unwrap() + "open(".len();
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].operand, Some((arg, arg + 1)));
    assert!(matches!(children[0].decision, Decision::Pending));
}

#[test]
fn a_parent_without_a_located_operand_is_pending_never_unreached() {
    // Spanless edge.
    let (run, _) = audit_run(AUDIT, 1, 1, false);
    let children = pending_children(&run.observation, &run.files);
    assert_eq!(children.len(), 1);
    assert_eq!(children[0].operand, None);
    let census = census_of(&run, &children);
    assert_eq!(census.count("parents.old_only.reason.pending"), 1);
    assert_eq!(census.count("parents.old_only.reason.unreached"), 0);
    // Line hit and per-path visits.
    for family in [Family::JsYaml, Family::GoPerPath] {
        let path = (family == Family::GoPerPath).then_some((0, None));
        let visits = vec![synthetic_visit(family, Some((4, 9)), path, None)];
        let children = pending_children(&observation(visits.clone()), &BTreeMap::new());
        assert_eq!(children.len(), 1, "{family:?}");
        let census = joined(visits, &children);
        assert_eq!(
            census.count("parents.old_only.reason.pending"),
            1,
            "{family:?}"
        );
        assert_eq!(census.count("parents.old_only.reason.unreached"), 0);
    }
    // Control: with no child at all the parent is unreached.
    let census = joined(
        vec![synthetic_visit(Family::JsYaml, Some((4, 9)), None, None)],
        &[],
    );
    assert_eq!(census.count("parents.old_only.reason.unreached"), 1);
}

#[test]
fn ids_are_deduplicated_within_a_child_before_contributions_are_counted() {
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    let visit = &run.observation.visits[0];
    let child = |decision| Child {
        parent: parent_of(visit),
        operand: visit.operand,
        slot: Some(0),
        decision,
        edge: Some((0, 0, 0)),
    };
    let mixed = Decision::Proved(vec![("configured-sink", true), ("configured-sink", false)]);
    let census = census_of(&run, &[child(mixed)]);
    assert_eq!(census.count("publication.contributions"), 1);
    assert_eq!(census.count("publication.collapses"), 0);
    assert_eq!(census.count("publication.ids"), 1);
    assert_eq!(census.count("publication.all_weak_overrides"), 0);
    // The same through the same-slot merge of two children.
    let census = census_of(
        &run,
        &[
            child(Decision::Proved(vec![("configured-sink", true)])),
            child(Decision::Proved(vec![("configured-sink", false)])),
        ],
    );
    assert_eq!(census.count("publication.contributions"), 1);
    assert_eq!(census.count("publication.collapses"), 0);
    // Control: all weak stays weak, and one weak id on a warning is one override.
    let weak = Decision::Proved(vec![("configured-sink", true), ("configured-sink", true)]);
    let census = census_of(&run, &[child(weak)]);
    assert_eq!(census.count("publication.contributions"), 1);
    assert_eq!(census.count("publication.all_weak_overrides"), 1);
}

const YAML_JS: &str = "import express from \"express\";\n\nconst app = express();\n\napp.post(\"/yaml\", (req, res) => {\n  return load(req.body.payload);\n});\n\nconst { load } = require(\"js-yaml\");\n";

#[test]
fn missing_operand_counts_only_edge_driven_visits() {
    let (run, _) = audit_run(AUDIT, 2, 2, false);
    let census = census_of(&run, &[]);
    assert_eq!(census.count("visits.missing_operand"), 2);
    assert_eq!(census.count("visits.line_hit"), 0);
    let run = observe(
        &[("app.js", YAML_JS, Language::JavaScript)],
        &config("app.js", 5, &[]),
        |_| Vec::new(),
    );
    let mut census = Census::default();
    census.merge(
        "yaml",
        join(
            &[Admission {
                file: "app.js".into(),
                line: 6,
                ..admission(6)
            }],
            &run.observation,
            &[],
            &run.files,
        ),
    );
    assert_eq!(census.count("visits.missing_operand"), 0);
    assert_eq!(census.count("visits.line_hit"), 1);
    assert_eq!(census.count("visits.line_hit.js_yaml"), 1);
    let census = joined(
        vec![synthetic_visit(
            Family::GoPerPath,
            Some((4, 9)),
            Some((0, None)),
            None,
        )],
        &[],
    );
    assert_eq!(census.count("visits.missing_operand"), 0);
    assert_eq!(census.count("visits.path_no_edge"), 1);
}

#[test]
fn each_common_parent_reports_its_own_sorted_ids() {
    let source = "function f(x) {\n  audit(x);\n  other(x);\n}\n";
    let run = observe(
        &[("a.js", source, Language::JavaScript)],
        &config("a.js", 1, &["=audit", "=other"]),
        |files| {
            let parsed = &files["a.js"];
            vec![
                x_path(parsed, ("function f(x)", 1), ("audit(x)", 1), true),
                x_path(parsed, ("function f(x)", 1), ("other(x)", 1), true),
            ]
        },
    );
    let children: Vec<Child> = run
        .observation
        .visits
        .iter()
        .map(|v| {
            let ids = if v.line == 2 {
                vec![("format-wrapper", false), ("configured-sink", false)]
            } else {
                vec![("configured-sink", true)]
            };
            Child {
                parent: parent_of(v),
                operand: v.operand,
                slot: Some(0),
                decision: Decision::Proved(ids),
                edge: Some((0, 0, 0)),
            }
        })
        .collect();
    let census = census_of(&run, &children);
    assert_eq!(census.count("parents.common"), 2);
    let common: Vec<_> = census
        .common()
        .iter()
        .map(|c| (c.parent.line, c.ids.clone()))
        .collect();
    assert_eq!(
        common,
        [
            (
                2,
                vec!["configured-sink".to_string(), "format-wrapper".to_string()]
            ),
            (3, vec!["configured-sink".to_string()]),
        ]
    );
    let text = census.render();
    assert!(text.contains("common\ta.js:2\t"), "{text}");
    assert!(text.contains("configured-sink,format-wrapper"), "{text}");
    // Control: a parent with no proved child is not common.
    let census = census_of(&run, &[]);
    assert!(census.common().is_empty());
}

#[test]
fn a_destination_with_no_matching_read_is_unknown_and_merge_labels_unmatched_rows() {
    let run = observe(
        &[(
            "a.js",
            "function f(x, flag) {\n  if (flag) { x = 1; }\n  audit(x);\n}\n",
            Language::JavaScript,
        )],
        &config("a.js", 1, &["=audit"]),
        |files| {
            let parsed = &files["a.js"];
            let use_at = ("audit(x)", 1);
            vec![
                x_path(parsed, ("function f(x", 1), use_at, true),
                x_path(parsed, ("{ x = 1", 1), use_at, true),
            ]
        },
    );
    let mut run = run;
    let visit = run.observation.visits[0].clone();
    let child = Child {
        parent: parent_of(&visit),
        operand: visit.operand,
        slot: Some(0),
        decision: Decision::Refused(Refusal::UnresolvedBinding),
        edge: Some((0, 0, 0)),
    };
    let census = census_of(&run, std::slice::from_ref(&child));
    assert_eq!(census.count("multi_rd.children"), 1);
    // The destination names a variable no identifier of its line spells.
    std::sync::Arc::make_mut(&mut run.observation.rounds[0][0].edges[0].to).path =
        AccessPath::simple("zz");
    let census = census_of(&run, &[child]);
    assert_eq!(census.count("multi_rd.children"), 0);
    assert_eq!(census.count("multi_rd.unknown"), 1);
    let mut total = Census::default();
    total.merge(
        "pin/baseline",
        joined(vec![synthetic_visit(Family::JsYaml, None, None, None)], &[]),
    );
    assert_eq!(total.unmatched()[0].file, "pin/baseline:a.js");
}

// ---- Known limits (constructed, zero pin incidence): current behaviour is pinned. ----

#[test]
fn limit_a_line_with_two_qualifying_yaml_loads_yields_one_visit_at_the_first() {
    let single = "import express from \"express\";\n\nconst app = express();\n\napp.post(\"/yaml\", (req, res) => {\n  return load(req.body.a);\n});\n\nconst { load } = require(\"js-yaml\");\n";
    let double = single.replace("load(req.body.a)", "[load(req.body.a), load(req.body.b)]");
    for (source, first_only) in [(single, false), (double.as_str(), true)] {
        let run = observe(
            &[("app.js", source, Language::JavaScript)],
            &config("app.js", 5, &[]),
            |_| Vec::new(),
        );
        let yaml = visits_of(&run, Family::JsYaml);
        assert_eq!(yaml.len(), 1, "{first_only}");
        let first = run.files["app.js"].source.find("load(").unwrap();
        assert_eq!(yaml[0].detector, Some((first, first + 4)));
    }
}

#[test]
fn limit_imports_mode_rounds_join_by_file_and_line_not_by_round() {
    let mut second = synthetic_visit(
        Family::Structured,
        Some((4, 9)),
        Some((0, Some(0))),
        Some((10, 11)),
    );
    second.round = 1;
    let first = Visit {
        round: 0,
        ..second.clone()
    };
    let census = join(
        &[admission(2)],
        &Observation {
            rounds: vec![Vec::new(), Vec::new()],
            visits: vec![first, second],
        },
        &[],
        &BTreeMap::new(),
    );
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("visits.raw"), 2);
}

#[test]
fn limit_flat_tag_of_a_gated_legacy_name_and_the_callee_span_of_a_parenthesized_callee() {
    let c = "void f(char *x) {\n  xargs_syslog(x);\n}\n";
    let run = observe(
        &[("a.c", c, Language::C)],
        &config("a.c", 1, &[]),
        |files| {
            vec![x_path(
                &files["a.c"],
                ("void f(char *x)", 1),
                ("syslog(x)", 1),
                true,
            )]
        },
    );
    let tags: Vec<_> = run
        .observation
        .visits
        .iter()
        .map(|v| v.tag.clone())
        .collect();
    assert_eq!(tags, [Tag::Flat("legacy:xargs".into())], "{tags:?}");
    // The leaf of a parenthesized callee is the whole parenthesized expression.
    let js = "(f)(x);\nf(x);\n";
    let parsed = ParsedFile::parse("a.js", js, Language::JavaScript).unwrap();
    let call = |text: &str| {
        let start = js.find(text).unwrap();
        parsed
            .tree
            .root_node()
            .descendant_for_byte_range(start, start + text.len())
            .unwrap()
    };
    let wrapped = successors(Some(call("(f)")), Node::parent)
        .find(|n| n.kind() == "call_expression")
        .unwrap();
    assert_eq!(callee_leaf(&wrapped), Some((0, 3)));
    let plain = successors(Some(call("f(x)")), Node::parent)
        .find(|n| n.kind() == "call_expression")
        .unwrap();
    let start = js.rfind("f(x)").unwrap();
    assert_eq!(callee_leaf(&plain), Some((start, start + 1)));
}

#[test]
fn limit_two_definitions_on_one_physical_line_are_one_definition() {
    let source = "function f(x, c) {\n  if (c) { x = 1; } x = 2;\n  audit(x);\n}\n";
    let config = config("a.js", 1, &["=audit"]);
    let make = |defs: &[(&'static str, usize)]| {
        observe(
            &[("a.js", source, Language::JavaScript)],
            &config,
            |files| {
                let parsed = &files["a.js"];
                defs.iter()
                    .map(|&def| x_path(parsed, def, ("audit(x)", 1), true))
                    .collect()
            },
        )
    };
    let bucket = |run: &Run| {
        let children = run
            .observation
            .visits
            .iter()
            .map(|v| Child {
                parent: parent_of(v),
                operand: v.operand,
                slot: Some(0),
                decision: Decision::Refused(Refusal::UnresolvedBinding),
                edge: v.path.map(|(p, e)| (v.round, p, e.unwrap())),
            })
            .collect::<Vec<_>>();
        census_of(run, &children).count("multi_rd.children")
    };
    // Both definitions on line 2: one definition.
    let same_line = make(&[("{ x = 1", 1), ("} x = 2", 1)]);
    assert_eq!(bucket(&same_line), 0);
    // Control: a definition on another line is a second one.
    let two_lines = make(&[("function f(x", 1), ("{ x = 1", 1)]);
    assert_eq!(bucket(&two_lines), 1);
}
