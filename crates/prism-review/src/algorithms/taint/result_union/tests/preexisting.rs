//! #622: `taint_sink_preexisting` is a grade of `taint_sink`, not a second finding of the line.
use super::*;

/// Baseline findings at `original.py` with `baseline` at line 9; the expanded run reports
/// `expanded` there. It shows the unchanged source at line 2 of the same file and licenses
/// `routes` too.
fn fixture(baseline: &str, expanded: &str, routes: Vec<LicensedSource>) -> Fixture {
    let mut f = Fixture::new();
    for (category, line) in [("taint_sink", 3), (baseline, 9), ("taint_sink", 12)] {
        let at = ("original.py", line);
        f.baseline.findings.push(finding(category, at.0, at.1));
        f.baseline.evidence.push(Some(path(at, at, EXACT)));
    }
    let shown = path(("original.py", 2), ("original.py", 9), EXACT);
    let mut licenses = vec![license("original.py", 2, shown.clone())];
    licenses.extend(routes);
    let index = f.sink("original.py", 9, Some(shown), licenses);
    f.expanded.findings[index].category = Some(expanded.into());
    f
}

/// A source at `other.py:5` whose route passes through `via`.
fn route(via: &str, touched: bool) -> LicensedSource {
    let evidence = path((via, 4), ("original.py", 9), WEAK);
    LicensedSource {
        touched,
        ..license("other.py", 5, evidence)
    }
}

fn summary(result: &SliceResult) -> Vec<(String, usize)> {
    let findings = result.findings.iter();
    findings
        .map(|x| (x.category.clone().unwrap(), x.line))
        .collect()
}

fn union(baseline: &str, expanded: &str) -> (Vec<(String, usize)>, SliceResult) {
    let f = fixture(baseline, expanded, vec![route("ctx.py", true)]);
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
    // It tells the route that counts, not the one the expanded run shows.
    let told = &result.findings[2];
    assert_eq!(
        told.description,
        "tainted value from other.py:5 reaches sink at line 9 (witness passes through taint context: ctx.py)"
    );
    assert_eq!(told.related_files, ["other.py", "ctx.py"]);
    let nodes = &told.diagrams[0].nodes;
    assert_eq!(nodes[0].label, "other.py:5\ntext of other.py:5");
    assert_eq!(nodes[1].label, "original.py:9\ntext of original.py:9");
}

/// Review round 2: the expanded run's word is enough. One witness per pair of lines is recorded,
/// so the route that counts may be a different one from the route that is shown.
#[test]
fn a_diff_dependent_finding_replaces_whatever_route_it_shows() {
    let replaced = rows(&[("taint_sink", 3), ("taint_sink", 12), ("taint_sink", 9)]);
    for routes in [vec![], vec![route("other.py", true)]] {
        let f = fixture(OLD, "taint_sink", routes);
        let result = f.run().unwrap().result;
        assert_eq!(summary(&result), replaced);
        assert!(!result.findings[2].description.contains("witness"));
    }
}

#[test]
fn a_replacement_below_the_confidence_floor_is_not_made() {
    let f = fixture(OLD, "taint_sink", vec![route("ctx.py", true)]);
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
