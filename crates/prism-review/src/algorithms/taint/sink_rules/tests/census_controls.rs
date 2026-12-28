//! Controls of the joined census over supplied children (S2-WC).

use super::census_support::*;
use super::*;
use crate::algorithms::taint::sink_rules::census::{join, Admission, Child, Decision, Refusal};
use crate::algorithms::taint::sink_rules::old_visits::{Family, Tag};
use std::collections::BTreeMap;

#[test]
fn audit_formal_gives_one_parent_two_visits_two_missing_spans_and_one_proved_child() {
    let (run, config) = audit_run(AUDIT, 2, 2, false);
    let children = standin_children(&run, "a.js", &config);
    let census = census_of(&run, &children);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("visits.raw"), 2);
    assert_eq!(census.count("visits.missing_operand"), 2);
    assert_eq!(census.count("children.total"), 1);
    assert_eq!(census.count("children.proved"), 1);
    assert_eq!(census.rules("a.js", 2), ["configured-sink"]);
    assert_eq!(census.count("publication.admitted_empty"), 0);
    assert_eq!(census.count("admission.sink_keys_without_visit"), 0);
    assert!(census.unmatched().is_empty());
    for visit in &run.observation.visits {
        assert_eq!(visit.family, Family::Configured);
        assert_eq!(visit.tag, Tag::Name("=audit".into()));
        let start = run.files["a.js"].source.find("audit").unwrap();
        assert_eq!(visit.detector, Some((start, start + "audit".len())));
        assert_eq!(visit.operand, None);
    }
}

#[test]
fn audit_with_provenance_at_another_callables_formal_proves_nothing() {
    let (run, config) = audit_run(AUDIT_AFTER_G, 2, 2, true);
    let children = standin_children(&run, "a.js", &config);
    let census = census_of(&run, &children);
    assert_eq!(census.count("admission.keys.taint_sink"), 1);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("visits.raw"), 2);
    assert_eq!(census.count("visits.missing_operand"), 2);
    assert_eq!(census.count("children.proved"), 0);
    assert_eq!(census.count("children.refused.unresolved_binding"), 1);
    assert_eq!(census.count("publication.admitted_empty"), 1);
    assert!(census.rules("a.js", 5).is_empty());
}

#[test]
fn zero_one_and_two_unlocated_visits_are_unmatched_groups_not_parents() {
    let admitted = [Admission {
        input: "fixture".into(),
        variant: "baseline".into(),
        file: "a.js".into(),
        line: 2,
        category: "taint_sink".into(),
        severity: "warning".into(),
    }];
    let files = BTreeMap::new();
    for unlocated in 0..=2usize {
        let census = join(&admitted, &synthetic(unlocated), &[], &files);
        assert_eq!(census.count("parents.located"), 0, "{unlocated}");
        assert_eq!(census.count("visits.raw"), unlocated);
        assert_eq!(census.count("visits.unlocated"), unlocated);
        assert_eq!(census.count("unmatched.groups"), usize::from(unlocated > 0));
        assert_eq!(census.count("unmatched.raw_visits"), unlocated);
        assert_eq!(census.unmatched().len(), usize::from(unlocated > 0));
        if unlocated > 0 {
            assert_eq!(census.unmatched()[0].raw_visits, unlocated);
        }
        assert_eq!(census.count("publication.admitted_empty"), 1);
        // The observer's coverage check: an admitted sink with no visit at all.
        assert_eq!(
            census.count("admission.sink_keys_without_visit"),
            usize::from(unlocated == 0)
        );
    }
}

#[test]
fn zero_one_and_two_missing_operand_spans_on_a_located_site() {
    for (paths, spanless) in [(1usize, 0usize), (2, 1), (2, 2)] {
        let (run, _) = audit_run(AUDIT, paths, spanless, false);
        let census = census_of(&run, &[]);
        assert_eq!(census.count("parents.located"), 1, "{paths}/{spanless}");
        assert_eq!(census.count("visits.raw"), paths);
        assert_eq!(census.count("visits.missing_operand"), spanless);
        assert_eq!(census.count("visits.unlocated"), 0);
        assert!(census.unmatched().is_empty());
        let located: Vec<_> = run
            .observation
            .visits
            .iter()
            .filter(|v| v.operand.is_some())
            .collect();
        assert_eq!(located.len(), paths - spanless);
    }
}

#[test]
fn two_paths_to_one_response_call_make_one_parent_one_child_one_id_and_no_collapse() {
    let source = "function f(x) {\n  res.send(x);\n}\n";
    let run = observe(
        &[("a.js", source, Language::JavaScript)],
        &config("a.js", 1, &[]),
        |files| {
            let parsed = &files["a.js"];
            (0..2)
                .map(|_| x_path(parsed, ("function f(x)", 1), ("send(x)", 1), true))
                .collect()
        },
    );
    let flat: Vec<_> = run
        .observation
        .visits
        .iter()
        .filter(|v| v.family == Family::Flat)
        .collect();
    assert_eq!(flat.len(), 2, "{:?}", run.observation.visits);
    let parent = parent_of(flat[0]);
    assert_eq!(parent, parent_of(flat[1]));
    let operand = flat[0].operand.unwrap();
    let child = |path| Child {
        parent: parent.clone(),
        operand: Some(operand),
        slot: Some(0),
        decision: Decision::proved(&[(&JS_EVAL, false)]),
        edge: Some((0, path, 0)),
    };
    let census = census_of(&run, &[child(0), child(1)]);
    assert_eq!(census.count("parents.located.flat"), 1);
    assert_eq!(census.count("children.total"), 1);
    assert_eq!(census.count("children.proved"), 1);
    assert_eq!(census.count("publication.contributions"), 1);
    assert_eq!(census.count("publication.ids"), 1);
    assert_eq!(census.count("publication.collapses"), 0);
    assert_eq!(census.count("parents.common"), 1);
}

#[test]
fn a_substitution_only_hit_is_one_old_only_parent_one_refusal_and_one_admitted_empty() {
    let source = "package main\nimport \"fmt\"\nfunc f(format string, x string) {\n\t_ = fmt.Sprintf(format, x)\n}\n";
    for pending in [false, true] {
        let run = observe(
            &[("main.go", source, Language::Go)],
            &config("main.go", 3, &["=Sprintf"]),
            |files| {
                let parsed = &files["main.go"];
                vec![x_path(
                    parsed,
                    ("func f(format string, x string)", 3),
                    ("format, x)", 3),
                    true,
                )]
            },
        );
        let visit = run
            .observation
            .visits
            .iter()
            .find(|v| matches!(v.family, Family::Flat | Family::Configured))
            .expect("the old format hit");
        let decision = if pending {
            Decision::Pending
        } else {
            Decision::Refused(Refusal::WrongSlot)
        };
        let child = Child {
            parent: parent_of(visit),
            operand: visit.operand,
            slot: Some(1),
            decision,
            edge: Some((0, 0, 0)),
        };
        let census = census_of(&run, &[child]);
        assert_eq!(census.count("parents.old_only"), 1);
        assert_eq!(census.count("parents.common"), 0);
        assert_eq!(census.count("publication.admitted_empty"), 1);
        if pending {
            assert_eq!(census.count("children.pending"), 1);
            assert_eq!(census.count("children.refused"), 0);
            assert_eq!(census.count("parents.old_only.reason.pending"), 1);
        } else {
            assert_eq!(census.count("children.refused.wrong_slot"), 1);
            assert_eq!(census.count("parents.old_only.reason.wrong_slot"), 1);
            assert_eq!(
                census.location("children.refused.wrong_slot"),
                Some("main.go:4")
            );
        }
    }
}

#[test]
fn refusals_take_f_first_applicable_order_and_unreached_parents_are_named() {
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    let visit = &run.observation.visits[0];
    let operand = visit.operand.unwrap();
    let child = |decision| Child {
        parent: parent_of(visit),
        operand: Some(operand),
        slot: Some(0),
        decision,
        edge: Some((0, 0, 0)),
    };
    let census = census_of(
        &run,
        &[
            child(Decision::Refused(Refusal::UnmodeledRole)),
            child(Decision::Refused(Refusal::CleansedOrSafe)),
        ],
    );
    assert_eq!(census.count("children.total"), 1);
    assert_eq!(census.count("children.refused.cleansed_or_safe"), 1);
    assert_eq!(census.count("children.refused.unmodeled_role"), 0);
    let census = census_of(&run, &[]);
    assert_eq!(census.count("parents.old_only.reason.unreached"), 1);
    let census = census_of(
        &run,
        &[
            child(Decision::Pending),
            child(Decision::Refused(Refusal::WrongSlot)),
        ],
    );
    assert_eq!(census.count("children.pending"), 1);
    assert_eq!(census.count("children.refused"), 0);
}

#[test]
fn publication_stages_are_counted_separately() {
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    let visit = &run.observation.visits[0];
    let operand = visit.operand.unwrap();
    let make = |slot, row: &'static prism::rule_registry::RuleInfo, weak| Child {
        parent: parent_of(visit),
        operand: Some(operand),
        slot: Some(slot),
        decision: Decision::proved(&[(row, weak)]),
        edge: Some((0, 0, 0)),
    };
    // Two children (distinct slots) select the same id: one collapse, and all weak
    // on a warning is one override.
    let census = census_of(
        &run,
        &[
            make(0, &CONFIGURED_SINK, true),
            make(1, &CONFIGURED_SINK, true),
        ],
    );
    assert_eq!(census.count("publication.contributions"), 2);
    assert_eq!(census.count("publication.ids"), 1);
    assert_eq!(census.count("publication.collapses"), 1);
    assert_eq!(census.count("publication.all_weak_overrides"), 1);
    assert_eq!(census.count("publication.admitted_empty"), 0);
    // One strong contribution wins the reduction: no override.
    let census = census_of(
        &run,
        &[
            make(0, &CONFIGURED_SINK, true),
            make(1, &CONFIGURED_SINK, false),
        ],
    );
    assert_eq!(census.count("publication.all_weak_overrides"), 0);
}

const MULTI_RD: &str = "function f(x, flag) {\n  if (flag) { x = 1; }\n  audit(x);\n}\n";

#[test]
fn a_single_read_reached_by_two_definitions_is_its_own_bucket() {
    let config = config("a.js", 1, &["=audit"]);
    let make = |second_def: bool, spanless: bool| {
        observe(
            &[("a.js", MULTI_RD, Language::JavaScript)],
            &config,
            |files| {
                let parsed = &files["a.js"];
                let use_at = ("audit(x)", 1);
                let mut paths = vec![x_path(parsed, ("function f(x", 1), use_at, !spanless)];
                if second_def {
                    paths.push(x_path(parsed, ("{ x = 1", 1), use_at, !spanless));
                }
                paths
            },
        )
    };
    let pending = |run: &Run| {
        run.observation
            .visits
            .iter()
            .filter(|v| v.operand.is_some() || v.path.is_some())
            .map(|v| Child {
                parent: parent_of(v),
                operand: v.operand,
                slot: Some(0),
                decision: Decision::Refused(Refusal::UnresolvedBinding),
                edge: v.path.map(|(p, e)| (v.round, p, e.unwrap())),
            })
            .collect::<Vec<_>>()
    };
    let two = make(true, false);
    let census = census_of(&two, &pending(&two));
    assert_eq!(census.count("multi_rd.children"), 1);
    assert_eq!(census.count("multi_rd.keys"), 1);
    assert_eq!(census.count("multi_rd.cause.unresolved_binding"), 1);
    assert_eq!(census.count("multi_rd.unknown"), 0);
    assert!(census.multi_rd_keys().contains(&("a.js".to_string(), 3)));
    // One reaching definition only: not the bucket.
    let one = make(false, false);
    let census = census_of(&one, &pending(&one));
    assert_eq!(census.count("multi_rd.children"), 0);
    // A spanless edge cannot locate the read: unknown reachability, counted apart.
    let unknown = make(true, true);
    let census = census_of(&unknown, &pending(&unknown));
    assert_eq!(census.count("multi_rd.children"), 0);
    assert!(census.count("multi_rd.unknown") >= 1);
}

#[test]
fn another_token_of_the_definition_line_is_not_a_second_definition() {
    // Pin shape: `name := c.Param(..)` then `use(name)`. Edges from the line's other
    // tokens (a source, a different variable) end at the same use but define nothing of it.
    let config = config("a.js", 1, &["=audit"]);
    let run = observe(
        &[("a.js", MULTI_RD, Language::JavaScript)],
        &config,
        |files| {
            let parsed = &files["a.js"];
            let use_at = ("audit(x)", 1);
            let own = x_path(parsed, ("function f(x", 1), use_at, true);
            let mut other = x_path(parsed, ("function f(x", 1), use_at, true);
            other.edges[0].from = loc(
                parsed,
                "flag",
                at(parsed, "function f(x, flag", "flag"),
                VarAccessKind::Def,
                1,
                true,
            )
            .into();
            vec![own, other]
        },
    );
    let children: Vec<_> = run
        .observation
        .visits
        .iter()
        .filter(|v| v.operand.is_some() || v.path.is_some())
        .map(|v| Child {
            parent: parent_of(v),
            operand: v.operand,
            slot: Some(0),
            decision: Decision::Refused(Refusal::UnresolvedBinding),
            edge: v.path.map(|(p, e)| (v.round, p, e.unwrap())),
        })
        .collect();
    let census = census_of(&run, &children);
    assert_eq!(census.count("multi_rd.children"), 0);
}
