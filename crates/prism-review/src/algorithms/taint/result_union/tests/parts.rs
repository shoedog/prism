//! Ordinary walks, Go interface returns, the final stage: a later part takes nothing from an earlier
//! one, whichever of the two runs has it (#1259).
use super::*;

fn of(part: usize, mut evidence: EvidencePath) -> EvidencePath {
    match part {
        0 => {}
        1 => evidence.go_return_notes = vec!["by `A.M`".to_string()],
        _ => evidence.constructor = true,
    }
    evidence
}

/// The part of the sink at `original.py:9` and of its source, with the related files of the source.
fn union(baseline: usize, expanded: usize) -> (usize, usize, Vec<String>) {
    let mut f = Fixture::new();
    let here = path(("original.py", 2), ("original.py", 9), WEAK);
    let there = path(("original.py", 2), ("ctx.py", 4), WEAK);
    for (category, line) in [("taint_sink", 9), ("taint_source", 2)] {
        let found = finding(category, "original.py", line);
        f.baseline.findings.push(found);
        let evidence = of(baseline, here.clone());
        f.baseline.evidence.push(Some(evidence));
    }
    let through = path(("ctx.py", 4), ("original.py", 9), WEAK);
    let shown = of(expanded, through);
    let licenses = vec![license("original.py", 2, shown.clone())];
    f.sink("original.py", 9, Some(shown), licenses);
    let shown = of(expanded, there);
    let licenses = vec![license("original.py", 2, shown.clone())];
    f.sink("ctx.py", 4, Some(shown.clone()), licenses);
    f.source("original.py", 2, Some(shown));
    let result = f.run().unwrap().result;
    let at = |category: &str, line| {
        let mut found = result.findings.iter().enumerate().filter(|(_, x)| {
            (x.category.as_deref(), x.file.as_str(), x.line)
                == (Some(category), "original.py", line)
        });
        let (index, finding) = found.next().unwrap();
        assert!(found.next().is_none(), "one finding for a line");
        let part = part(result.evidence[index].as_ref().unwrap());
        (part, finding.related_files.clone())
    };
    let (source, related) = at("taint_source", 2);
    (at("taint_sink", 9).0, source, related)
}

#[test]
fn an_earlier_part_keeps_or_takes_the_line() {
    for baseline in 0..PARTS {
        for expanded in 0..PARTS {
            let (sink, source, related) = union(baseline, expanded);
            let first = baseline.min(expanded);
            assert_eq!((sink, source), (first, first), "{baseline} {expanded}");
            let of_expanded = expanded < baseline;
            assert_eq!(related == ["ctx.py"], of_expanded, "{baseline} {expanded}");
        }
    }
}

/// Two sinks of the expanded run name one source: the earlier part gives its evidence and files.
#[test]
fn a_source_is_shown_by_the_earlier_part() {
    for order in [[1, 2], [2, 1], [0, 2], [2, 0]] {
        let mut f = Fixture::new();
        for part in order {
            let file = if part == 2 { "zctx.py" } else { "ctx.py" };
            let evidence = of(part, path(("original.py", 2), (file, 4), WEAK));
            let licenses = vec![license("original.py", 2, evidence.clone())];
            f.sink(file, 4, Some(evidence), licenses);
        }
        let any = of(2, path(("original.py", 2), ("zctx.py", 4), WEAK));
        f.source("original.py", 2, Some(any));
        let result = f.run().unwrap().result;
        let at = |x: &SliceFinding| x.category.as_deref() == Some("taint_source");
        let index = result.findings.iter().position(at).unwrap();
        assert_ne!(part(result.evidence[index].as_ref().unwrap()), 2);
        assert_eq!(
            result.findings[index].related_files,
            ["ctx.py"],
            "{order:?}"
        );
    }
}
