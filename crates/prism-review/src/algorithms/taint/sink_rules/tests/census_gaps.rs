//! Behaviour controls for the census join and the old-visit observer branches the other census
//! tests leave dark (S2-WC coverage). Each case pairs a negative with a control.

use super::census_support::*;
use super::*;
use crate::algorithms::taint::js_ts::sink_index::JsSinkIndex;
use crate::algorithms::taint::js_ts::sink_tables::JS_CWE22_SINKS;
use crate::algorithms::taint::python::sink_index::PythonSinkIndex;
use crate::algorithms::taint::sink_match::SinkMatchOutcome;
use crate::algorithms::taint::sink_rules::census::{
    join, Admission, Child, Decision, DetectorFamily, Parent, Refusal,
};
use crate::algorithms::taint::sink_rules::old_visits::{
    begin_site, entry_tag, flask_inline, take_selected, Family, Observation, Observer, Tag, Visit,
};
use std::collections::BTreeMap;

fn sink_admission(line: usize) -> Admission {
    Admission {
        input: "fixture".into(),
        variant: "baseline".into(),
        file: "a.js".into(),
        line,
        category: "taint_sink".into(),
        severity: "warning".into(),
    }
}

fn audit_child(run: &Run, slot: usize, decision: Decision) -> Child {
    let visit = &run.observation.visits[0];
    Child {
        parent: parent_of(visit),
        operand: visit.operand,
        slot: Some(slot),
        decision,
        edge: Some((0, 0, 0)),
    }
}

#[test]
fn every_refusal_reaches_its_census_key_and_only_its_own() {
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    let all = [
        (Refusal::FrameworkSourceFlat, "framework_source_flat"),
        (Refusal::WrongSlot, "wrong_slot"),
        (Refusal::UnresolvedBinding, "unresolved_binding"),
        (Refusal::CleansedOrSafe, "cleansed_or_safe"),
        (Refusal::UnmodeledRole, "unmodeled_role"),
    ];
    for (refusal, name) in all {
        assert_eq!(refusal.name(), name);
        let census = census_of(&run, &[audit_child(&run, 0, Decision::Refused(refusal))]);
        assert_eq!(census.count("children.refused"), 1, "{name}");
        assert_eq!(census.count(&format!("children.refused.{name}")), 1);
        assert_eq!(census.count(&format!("parents.old_only.reason.{name}")), 1);
        for (_, other) in all.iter().filter(|(_, n)| *n != name) {
            assert_eq!(census.count(&format!("children.refused.{other}")), 0);
            assert_eq!(census.count(&format!("parents.old_only.reason.{other}")), 0);
        }
    }
}

#[test]
fn same_slot_children_merge_distinct_rows_once_and_proved_outranks_the_rest() {
    let (run, _) = audit_run(AUDIT, 1, 0, false);
    let proved = |row: &'static prism::rule_registry::RuleInfo| {
        audit_child(&run, 0, Decision::proved(&[(row, false)]))
    };
    // Two distinct rows on one (parent, operand, slot) are one child holding both rows; a
    // repeat of the first row adds nothing.
    let census = census_of(
        &run,
        &[
            proved(&CONFIGURED_SINK),
            proved(&FORMAT_WRAPPER),
            proved(&CONFIGURED_SINK),
        ],
    );
    assert_eq!(census.count("children.total"), 1);
    assert_eq!(census.count("publication.contributions"), 2);
    assert_eq!(census.count("publication.ids"), 2);
    assert_eq!(census.count("publication.collapses"), 0);
    assert_eq!(census.rules("a.js", 2).len(), 2);
    // Control: one row repeated stays one row.
    let census = census_of(&run, &[proved(&CONFIGURED_SINK), proved(&CONFIGURED_SINK)]);
    assert_eq!(census.count("publication.contributions"), 1);
    // Proved wins over pending and refused whichever side arrives first.
    for decision in [Decision::Pending, Decision::Refused(Refusal::WrongSlot)] {
        for proved_first in [true, false] {
            let p = proved(&CONFIGURED_SINK);
            let other = audit_child(&run, 0, decision.clone());
            let children = if proved_first { [p, other] } else { [other, p] };
            let census = census_of(&run, &children);
            assert_eq!(census.count("children.total"), 1, "{decision:?}");
            assert_eq!(census.count("children.proved"), 1);
            assert_eq!(census.count("children.pending"), 0);
            assert_eq!(census.count("children.refused"), 0);
            assert_eq!(census.count("parents.common"), 1);
        }
    }
    // Control: pending outranks refused, so the unproved parent is named pending.
    let census = census_of(
        &run,
        &[
            audit_child(&run, 0, Decision::Refused(Refusal::WrongSlot)),
            audit_child(&run, 0, Decision::Pending),
        ],
    );
    assert_eq!(census.count("children.pending"), 1);
    assert_eq!(census.count("parents.old_only.reason.pending"), 1);
}

fn visit_at(line: usize) -> Visit {
    Visit {
        round: 0,
        file: "a.js".into(),
        line,
        family: Family::Configured,
        tag: Tag::Name("=audit".into()),
        detector: Some((4, 9)),
        path: None,
        operand: None,
        guard: Vec::new(),
    }
}

#[test]
fn visits_and_children_on_unadmitted_lines_are_a_separate_population() {
    let observation = Observation {
        rounds: vec![Vec::new()],
        visits: vec![visit_at(2), visit_at(9)],
    };
    let files = BTreeMap::new();
    let stray = Child {
        parent: Parent {
            file: "a.js".into(),
            line: 9,
            family: DetectorFamily::Configured,
            tag: Tag::Name("=audit".into()),
            span: (4, 9),
        },
        operand: Some((10, 11)),
        slot: Some(0),
        decision: Decision::Pending,
        edge: None,
    };
    let admitted_child = Child {
        parent: Parent {
            line: 2,
            ..stray.parent.clone()
        },
        ..stray.clone()
    };
    let census = join(
        &[sink_admission(2)],
        &observation,
        &[stray.clone(), admitted_child],
        &files,
    );
    assert_eq!(census.count("visits.raw"), 1);
    assert_eq!(census.count("parents.located"), 1);
    assert_eq!(census.count("unadmitted.visits"), 1);
    assert_eq!(census.count("unadmitted.keys.configured"), 1);
    assert_eq!(
        census.location("unadmitted.keys.configured"),
        Some("a.js:9")
    );
    assert_eq!(census.count("children.unadmitted"), 1);
    assert_eq!(census.count("children.total"), 1);
    assert_eq!(census.count("children.pending"), 1);
    // Control: once line 9 is admitted nothing is unadmitted and both children count.
    let census = join(
        &[sink_admission(2), sink_admission(9)],
        &observation,
        &[stray],
        &files,
    );
    assert_eq!(census.count("unadmitted.visits"), 0);
    assert_eq!(census.count("children.unadmitted"), 0);
    assert_eq!(census.count("visits.raw"), 2);
}

const MULTI_RD: &str = "function f(x, flag) {\n  if (flag) { x = 1; }\n  audit(x);\n}\n";

fn two_definition_run() -> Run {
    observe(
        &[("a.js", MULTI_RD, Language::JavaScript)],
        &config("a.js", 1, &["=audit"]),
        |files| {
            let parsed = &files["a.js"];
            let use_at = ("audit(x)", 1);
            vec![
                x_path(parsed, ("function f(x", 1), use_at, true),
                x_path(parsed, ("{ x = 1", 1), use_at, true),
            ]
        },
    )
}

fn unresolved_child(run: &Run, edge: Option<(usize, usize, usize)>) -> Child {
    let visit = run
        .observation
        .visits
        .iter()
        .find(|v| v.operand.is_some())
        .expect("a located visit");
    Child {
        parent: parent_of(visit),
        operand: visit.operand,
        slot: Some(0),
        decision: Decision::Refused(Refusal::UnresolvedBinding),
        edge,
    }
}

#[test]
fn a_child_whose_edge_cannot_be_looked_up_is_in_no_multi_rd_bucket() {
    let run = two_definition_run();
    let census = census_of(&run, &[unresolved_child(&run, Some((0, 0, 0)))]);
    assert_eq!(census.count("multi_rd.children"), 1, "control");
    for edge in [None, Some((7, 0, 0)), Some((0, 9, 0)), Some((0, 0, 9))] {
        let census = census_of(&run, &[unresolved_child(&run, edge)]);
        assert_eq!(census.count("multi_rd.children"), 0, "{edge:?}");
        assert_eq!(census.count("multi_rd.unknown"), 0, "{edge:?}");
        assert_eq!(census.count("multi_rd.keys"), 0, "{edge:?}");
    }
}

#[test]
fn a_destination_file_the_census_cannot_see_is_unknown_not_a_bucket() {
    let run = two_definition_run();
    let children = [unresolved_child(&run, Some((0, 0, 0)))];
    let blind = join(&run.admitted, &run.observation, &children, &BTreeMap::new());
    assert_eq!(blind.count("multi_rd.unknown"), 1);
    assert_eq!(blind.count("multi_rd.children"), 0);
    let census = census_of(&run, &children);
    assert_eq!(census.count("multi_rd.unknown"), 0);
    assert_eq!(census.count("multi_rd.children"), 1);
}

#[test]
fn a_destination_that_misses_the_sole_read_is_unknown_not_a_bucket() {
    let make = |on_read: bool| {
        observe(
            &[("a.js", MULTI_RD, Language::JavaScript)],
            &config("a.js", 1, &["=audit"]),
            |files| {
                let parsed = &files["a.js"];
                let mut path = x_path(parsed, ("function f(x", 1), ("audit(x)", 1), true);
                if !on_read {
                    // Same line and name, but the span sits on `audit`, not on the read of `x`.
                    path.edges[0].to = loc(
                        parsed,
                        "x",
                        at(parsed, "audit(x)", "audit"),
                        VarAccessKind::Use,
                        1,
                        true,
                    )
                    .into();
                }
                vec![path]
            },
        )
    };
    for (on_read, unknown) in [(false, 1), (true, 0)] {
        let run = make(on_read);
        let census = census_of(&run, &[unresolved_child(&run, Some((0, 0, 0)))]);
        assert_eq!(census.count("multi_rd.unknown"), unknown, "{on_read}");
        assert_eq!(census.count("multi_rd.children"), 0, "{on_read}");
    }
}

#[test]
fn the_census_report_lists_unmatched_groups_and_multi_rd_keys_only_when_present() {
    let starts = |census: &crate::algorithms::taint::sink_rules::census::Census, prefix: &str| {
        census.render().lines().any(|line| line.starts_with(prefix))
    };
    // Unmatched groups: two unlocated visits.
    let unmatched = join(&[sink_admission(2)], &synthetic(2), &[], &BTreeMap::new());
    assert!(
        unmatched
            .render()
            .contains("unmatched\ta.js:2\tconfigured\tName(\"=audit\")\t2\n"),
        "{}",
        unmatched.render()
    );
    assert!(!starts(&unmatched, "multi_rd_key"));
    // Multi-definition keys.
    let run = two_definition_run();
    let multi = census_of(&run, &[unresolved_child(&run, Some((0, 0, 0)))]);
    assert!(starts(&multi, "multi_rd_key\ta.js:3"), "{}", multi.render());
    assert!(!starts(&multi, "unmatched\t"));
    // The accessors expose the same numbers the report prints.
    assert_eq!(multi.counts().get("multi_rd.keys"), Some(&1));
    assert_eq!(
        multi.counts().get("multi_rd.keys"),
        Some(&multi.count("multi_rd.keys"))
    );
    assert_eq!(
        multi
            .locations()
            .get("multi_rd.children")
            .map(String::as_str),
        multi.location("multi_rd.children")
    );
    assert!(multi.location("multi_rd.children").is_some());
    assert!(multi.counts().get("no.such.key").is_none());
}

#[test]
fn every_family_names_its_census_key() {
    let names = [
        (Family::Flat, "flat"),
        (Family::Configured, "configured"),
        (Family::Wrapper, "wrapper"),
        (Family::Structured, "structured"),
        (Family::JsYaml, "js_yaml"),
        (Family::FlaskPath, "flask_path"),
        (Family::FlaskInline, "flask_inline"),
        (Family::GoPrimary, "go_primary"),
        (Family::GoPerPath, "go_per_path"),
        (Family::GoSecondary, "go_secondary"),
    ];
    for (family, name) in names {
        assert_eq!(family.name(), name);
    }
    // And the census files a visit under that name.
    let run = observe(
        &[("main.go", GO_OPEN, Language::Go)],
        &config("main.go", 4, &[]),
        |_| Vec::new(),
    );
    let census = census_of(&run, &[]);
    assert_eq!(census.count("visits.raw.go_primary"), 1);
    assert_eq!(census.count("visits.raw.flat"), 0);
}

#[test]
fn a_legacy_substring_hit_is_tagged_with_the_pattern_that_matched() {
    let src = "void f(char *x) {\n  system(x);\n}\n";
    let run = observe(
        &[("a.c", src, Language::C)],
        &config("a.c", 1, &[]),
        |files| {
            vec![x_path(
                &files["a.c"],
                ("void f(char *x)", 1),
                ("system(x)", 1),
                true,
            )]
        },
    );
    let flat = visits_of(&run, Family::Flat);
    assert_eq!(flat.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(flat[0].tag, Tag::Flat("legacy:system".into()));
    // Control: a rule-named flat hit carries the rule, not the legacy spelling.
    let js = "function f(x) {\n  eval(x);\n}\n";
    let run = observe(
        &[("a.js", js, Language::JavaScript)],
        &config("a.js", 1, &[]),
        |files| {
            vec![x_path(
                &files["a.js"],
                ("function f(x)", 1),
                ("eval(x)", 1),
                true,
            )]
        },
    );
    let flat = visits_of(&run, Family::Flat);
    assert!(
        matches!(&flat[0].tag, Tag::Flat(rule) if !rule.starts_with("legacy:")),
        "{:?}",
        flat[0].tag
    );
}

#[test]
fn a_pattern_outside_the_languages_tables_is_unlisted() {
    let pattern = &JS_CWE22_SINKS[0];
    let c = ParsedFile::parse("a.c", "", Language::C).unwrap();
    assert_eq!(
        entry_tag(&c, pattern),
        Tag::Entry {
            language: "C".into(),
            table: "unlisted",
            ordinal: usize::MAX
        }
    );
    let js = ParsedFile::parse("a.js", "", Language::JavaScript).unwrap();
    assert_eq!(
        entry_tag(&js, pattern),
        Tag::Entry {
            language: "JavaScript".into(),
            table: "JS_CWE22_SINKS",
            ordinal: 0
        }
    );
}

const JSX_HTML: &str =
    "function f(x, y) {\n  return <div dangerouslySetInnerHTML={{ __html: x }} />;\n}\n";

fn span_text<'a>(parsed: &'a ParsedFile, span: Option<(usize, usize)>) -> &'a str {
    let (a, b) = span.expect("a located detector");
    &parsed.source[a..b]
}

#[test]
fn a_tainted_html_attribute_selects_its_name_and_an_untainted_one_does_not() {
    let observe_jsx = |source: &str, path: fn(&ParsedFile) -> FlowPath| {
        observe(
            &[("a.jsx", source, Language::JavaScript)],
            &config("a.jsx", 1, &[]),
            |files| vec![path(&files["a.jsx"])],
        )
    };
    let run = observe_jsx(JSX_HTML, |p| {
        x_path(p, ("function f(x", 1), ("__html: x", 2), true)
    });
    let structured = visits_of(&run, Family::Structured);
    assert_eq!(structured.len(), 1, "{:?}", run.observation.visits);
    entry_in(
        &structured[0].tag,
        "JavaScript",
        "JS_CWE79_SINKS",
        "dangerouslySetInnerHTML",
        &[crate::algorithms::taint::js_ts::sink_tables::JS_CWE79_SINKS],
    );
    assert_eq!(
        span_text(&run.files["a.jsx"], structured[0].detector),
        "dangerouslySetInnerHTML"
    );
    // Control: the path reaches `x` on the attribute's line, but the attribute holds `y`.
    let other =
        "function f(x, y) {\n  return <div dangerouslySetInnerHTML={{ __html: y }} x={x} />;\n}\n";
    let run = observe_jsx(other, |p| {
        x_path(p, ("function f(x", 1), ("x={x}", 2), true)
    });
    assert!(
        visits_of(&run, Family::Structured).is_empty(),
        "{:?}",
        run.observation.visits
    );
}

#[test]
fn a_pathless_html_attribute_probe_selects_only_a_literal_html_payload() {
    let probe = |source: &str| {
        let parsed = ParsedFile::parse("a.jsx", source, Language::JavaScript).unwrap();
        let observer = Observer::enable();
        begin_site();
        let outcome = JsSinkIndex::new(&parsed).outcome(2, None);
        let selected = take_selected();
        flask_inline(&parsed, 2, selected);
        let visits = observer.finish().visits;
        (
            parsed,
            matches!(outcome, SinkMatchOutcome::Match(_)),
            visits,
        )
    };
    let (parsed, matched, visits) = probe(JSX_HTML);
    assert!(matched);
    assert_eq!(visits.len(), 1);
    assert_eq!(
        span_text(&parsed, visits[0].detector),
        "dangerouslySetInnerHTML"
    );
    assert_eq!(
        visits[0].tag,
        entry_tag(
            &parsed,
            &crate::algorithms::taint::js_ts::sink_tables::JS_CWE79_SINKS
                [crate::algorithms::taint::js_ts::sink_tables::JS_CWE79_SINKS
                    .iter()
                    .position(|p| p.call_path == "dangerouslySetInnerHTML")
                    .unwrap()]
        )
    );
    // Control: an attribute that carries no `__html` payload is no sink and selects nothing.
    let plain = "function f(x) {\n  return <div dangerouslySetInnerHTML={x} />;\n}\n";
    let (_, matched, visits) = probe(plain);
    assert!(!matched);
    assert!(visits.is_empty());
}

#[test]
fn a_render_template_context_is_selected_by_taint_and_by_nothing_else() {
    let template = |kwarg: &str| {
        format!(
            "from flask import render_template_string\ndef f(x):\n    return render_template_string(\"<p>{{{{ y|safe }}}}</p>\", {kwarg}=x)\n"
        )
    };
    let flask_path = |kwarg: &str| {
        let source = template(kwarg);
        observe(
            &[("a.py", &source, Language::Python)],
            &config("a.py", 2, &[]),
            |files| {
                let tail = format!("{kwarg}=x)");
                vec![x_path(&files["a.py"], ("def f(x)", 2), (&tail, 2), true)]
            },
        )
    };
    // `y` is the unsafe template variable and the path taints its value.
    let run = flask_path("y");
    let selected = visits_of(&run, Family::FlaskPath);
    assert_eq!(selected.len(), 1, "{:?}", run.observation.visits);
    assert_eq!(
        span_text(&run.files["a.py"], selected[0].detector),
        "render_template_string"
    );
    // Control: the tainted keyword is not an unsafe variable of the template.
    let run = flask_path("z");
    assert!(
        visits_of(&run, Family::FlaskPath).is_empty(),
        "{:?}",
        run.observation.visits
    );
}

#[test]
fn a_pathless_render_probe_selects_only_a_template_that_turns_escaping_off() {
    let probe = |template: &str| {
        let source = format!(
            "from flask import render_template_string\ndef f():\n    return render_template_string(\"{template}\")\n"
        );
        let parsed = ParsedFile::parse("a.py", &source, Language::Python).unwrap();
        let observer = Observer::enable();
        begin_site();
        let outcome = PythonSinkIndex::new(&parsed).outcome(3, None);
        let selected = take_selected();
        flask_inline(&parsed, 3, selected);
        let visits = observer.finish().visits;
        (
            parsed,
            matches!(outcome, SinkMatchOutcome::Match(_)),
            visits,
        )
    };
    let (parsed, matched, visits) = probe("{{ y|safe }}");
    assert!(matched);
    assert_eq!(visits.len(), 1);
    assert_eq!(
        span_text(&parsed, visits[0].detector),
        "render_template_string"
    );
    // Control: an escaped template selects nothing.
    let (_, matched, visits) = probe("{{ y }}");
    assert!(!matched);
    assert!(visits.is_empty());
}
