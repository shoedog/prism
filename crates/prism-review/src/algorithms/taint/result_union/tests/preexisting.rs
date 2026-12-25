//! #622: `taint_sink_preexisting` is a grade of `taint_sink`, not a second finding of the line.
use super::*;

/// Baseline findings at `original.py` with `baseline` at line 9; the expanded run reports
/// `expanded` there and shows the first of `routes`, or else an unchanged one of the same file.
fn fixture(baseline: &str, expanded: &str, mut routes: Vec<LicensedSource>) -> Fixture {
    let mut f = Fixture::new();
    for (category, line) in [("taint_sink", 3), (baseline, 9), ("taint_sink", 12)] {
        let at = ("original.py", line);
        f.baseline.findings.push(finding(category, at.0, at.1));
        f.baseline.evidence.push(Some(path(at, at, EXACT)));
    }
    let same_file = path(("original.py", 2), ("original.py", 9), EXACT);
    routes.push(license("original.py", 2, same_file));
    let shown = Some(routes[0].evidence.clone());
    let index = f.sink("original.py", 9, shown, routes);
    f.expanded.findings[index].category = Some(expanded.into());
    f
}

/// A source at `other.py:5` whose route passes through `via`.
fn route(via: &str) -> LicensedSource {
    let evidence = path((via, 4), ("original.py", 9), WEAK);
    license("other.py", 5, evidence)
}

fn summary(result: &SliceResult) -> Vec<(String, usize)> {
    let findings = result.findings.iter();
    findings
        .map(|x| (x.category.clone().unwrap(), x.line))
        .collect()
}

fn union(baseline: &str, expanded: &str) -> (Vec<(String, usize)>, SliceResult) {
    let f = fixture(baseline, expanded, vec![route("ctx.py")]);
    let result = f.run().unwrap().result;
    (summary(&result), result)
}

fn rows(expected: &[(&str, usize)]) -> Vec<(String, usize)> {
    expected.iter().map(|(c, l)| (c.to_string(), *l)).collect()
}

const OLD: &str = "taint_sink_preexisting";

#[test]
fn the_same_sink_is_reported_once_whatever_its_grade() {
    let baseline = rows(&[("taint_sink", 3), (OLD, 9), ("taint_sink", 12)]);
    assert_eq!(union(OLD, OLD).0, baseline);
    let baseline = rows(&[("taint_sink", 3), ("taint_sink", 9), ("taint_sink", 12)]);
    assert_eq!(union("taint_sink", OLD).0, baseline);
}

#[test]
fn a_route_through_context_replaces_the_preexisting_finding() {
    let (summary, result) = union(OLD, "taint_sink");
    assert_eq!(
        summary,
        rows(&[("taint_sink", 3), ("taint_sink", 12), ("taint_sink", 9)])
    );
    // Evidence stays aligned with the findings.
    let line = |e: &Option<EvidencePath>| describe::locations(e.as_ref().unwrap())[1].1;
    assert_eq!(
        result.evidence.iter().map(line).collect::<Vec<_>>(),
        [3, 12, 9]
    );
    let told = &result.findings[2];
    assert_eq!(told.related_files, ["other.py", "ctx.py"]);
    assert!(told
        .description
        .ends_with("(witness passes through taint context: ctx.py)"));
}

/// Review round 2: the expanded run's word is enough. One witness per pair of lines is recorded,
/// so the route that counts may be a different one from the route that is shown.
#[test]
fn a_diff_dependent_finding_replaces_whatever_route_it_shows() {
    let replaced = rows(&[("taint_sink", 3), ("taint_sink", 12), ("taint_sink", 9)]);
    for routes in [vec![], vec![route("other.py")]] {
        let f = fixture(OLD, "taint_sink", routes);
        let result = f.run().unwrap().result;
        assert_eq!(summary(&result), replaced);
        assert!(!result.findings[2].description.contains("witness"));
    }
}

#[test]
fn a_replacement_below_the_confidence_floor_is_not_made() {
    let f = fixture(OLD, "taint_sink", vec![route("ctx.py")]);
    let exact_only = |_: &SliceFinding, evidence: Option<&EvidencePath>| {
        evidence.is_some_and(|e| e.hops.iter().all(EvidenceHop::is_exact))
    };
    let result = union_results(UnionInput {
        baseline: &f.baseline,
        expanded: &f.expanded,
        attribution: &f.attribution,
        original_files: &f.originals,
        context_files: &f.context,
        admits: &exact_only,
    })
    .unwrap()
    .result;
    let kept = rows(&[("taint_sink", 3), (OLD, 9), ("taint_sink", 12)]);
    assert_eq!(summary(&result), kept);
}

#[test]
fn a_new_preexisting_sink_in_a_context_file_is_added() {
    let mut f = Fixture::new();
    let evidence = path(("original.py", 2), ("ctx.py", 4), WEAK);
    let licenses = vec![license("original.py", 2, evidence.clone())];
    let index = f.sink("ctx.py", 4, Some(evidence), licenses);
    f.expanded.findings[index].category = Some(OLD.into());
    let result = f.run().unwrap().result;
    assert_eq!(result.findings.len(), 1);
    assert_eq!(result.findings[0].category.as_deref(), Some(OLD));
}

#[test]
fn go_multi_return_context_preserves_main_sink_and_source() {
    let mut possible = route("ctx.py");
    possible
        .evidence
        .go_return_notes
        .push("interface return".into());
    additive_context_preserves_main_sink_and_source(possible);
}

#[test]
fn constructor_context_preserves_main_sink_and_source() {
    let mut possible = route("ctx.py");
    possible.evidence.constructor = true;
    additive_context_preserves_main_sink_and_source(possible);
}

fn additive_context_preserves_main_sink_and_source(possible: LicensedSource) {
    // An expanded Go witness cannot upgrade a pre-existing main finding.
    let f = fixture(OLD, "taint_sink", vec![possible.clone()]);
    let result = f.run().unwrap().result;
    assert_eq!(bytes(&result.findings), bytes(&f.baseline.findings));

    // A baseline Go witness cannot claim a sink main gets from the expanded run.
    let mut f = fixture(OLD, "taint_sink", vec![route("ctx.py")]);
    f.baseline.evidence[1] = Some(possible.evidence.clone());
    let normal = route("ctx.py");
    f.attribution.sinks[0].licensed.push(possible.clone());
    f.sink(
        "zctx.py",
        17,
        Some(possible.evidence.clone()),
        vec![possible],
    );
    f.source("other.py", 5, Some(normal.evidence.clone()));
    let result = f.run().unwrap().result;
    assert_eq!(
        summary(&result),
        rows(&[
            ("taint_sink", 3),
            ("taint_sink", 12),
            ("taint_sink", 9),
            ("taint_sink", 17),
            ("taint_source", 5),
        ])
    );
    let source = result.findings.last().unwrap();
    assert_eq!(source.related_files, ["original.py"]);
    assert_eq!(
        witness(result.evidence.last().unwrap()),
        witness(&Some(normal.evidence))
    );
}
