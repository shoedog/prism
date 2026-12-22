//! #622: `taint_sink_preexisting` is a grade of `taint_sink`, not a second finding of the line.
use super::*;

/// Baseline and expanded findings at `original.py:9` with the given categories, a context witness
/// on the expanded one, and an unrelated baseline finding on each side of the baseline's.
fn union(baseline: &str, expanded: &str) -> (Vec<(String, usize)>, SliceResult) {
    let mut f = Fixture::new();
    for (category, line) in [("taint_sink", 3), (baseline, 9), ("taint_sink", 12)] {
        let at = ("original.py", line);
        f.baseline.findings.push(finding(category, at.0, at.1));
        f.baseline.evidence.push(Some(path(at, at, EXACT)));
    }
    let evidence = path(("ctx.py", 4), ("original.py", 9), WEAK);
    let licenses = vec![license("original.py", 2, evidence.clone())];
    let index = f.sink("original.py", 9, Some(evidence), licenses);
    f.expanded.findings[index].category = Some(expanded.into());
    let result = f.run().unwrap().result;
    let summary = result
        .findings
        .iter()
        .map(|x| (x.category.clone().unwrap(), x.line))
        .collect();
    (summary, result)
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
    assert!(result.findings[2]
        .description
        .contains("witness passes through taint context"));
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
