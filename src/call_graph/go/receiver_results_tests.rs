use crate::call_graph::CallGraph;
use crate::resolution::ResolutionConfidence;
use std::path::Path;

fn results_table(fixture: &str, status: &str, expected_count: usize) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(fixture);
    let repo = crate::repo_loader::load_repo(&root).unwrap();
    let graph =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
    let table = std::fs::read_to_string(root.join("EXPECTED.tsv")).unwrap();
    let mut failures = Vec::new();
    let mut count = 0;
    for line in table.lines().skip(1) {
        let row: Vec<_> = line.split('\t').collect();
        let (case, mark, site, exact, other, drop) = match row.as_slice() {
            [case, "RED", site, oracle, _, _, _] => (*case, "RED", *site, *oracle, "—", "—"),
            [case, mark, site, _, exact, other, drop] | [case, mark, site, exact, other, drop] => {
                (*case, *mark, *site, *exact, *other, *drop)
            }
            _ => panic!("malformed row: {line}"),
        };
        if mark != status {
            continue;
        }
        count += 1;
        let (file, location) = site.split_once(':').unwrap();
        let (line, callee) = location.split_once(' ').unwrap();
        let line = line.parse::<usize>().unwrap();
        let (qualifier, method) = callee
            .rsplit_once('.')
            .map_or((None, callee), |(qualifier, method)| {
                (Some(qualifier), method)
            });
        let mut sites = graph.calls.values().flatten().filter(|site| {
            site.caller.file == file
                && site.line == line
                && site.callee_name == method
                && qualifier.is_none_or(|qualifier| site.qualifier.as_deref() == Some(qualifier))
        });
        let site = sites
            .next()
            .unwrap_or_else(|| panic!("missing site {case}"));
        assert!(sites.next().is_none(), "duplicate site {case}");
        let outcome = graph.resolve_call_site_full(site);
        let mut exact_targets = Vec::new();
        let mut other_targets = Vec::new();
        for r in outcome.resolved {
            let target = format!(
                "{}:{}:{}",
                r.target.file, r.target.start_line, r.target.name
            );
            match r.confidence {
                ResolutionConfidence::Exact => exact_targets.push(target),
                ResolutionConfidence::NameOnly => {
                    other_targets.push(format!("{target} [name_only]"))
                }
            }
        }
        let show = |mut targets: Vec<String>| {
            targets.sort();
            if targets.is_empty() {
                "—".to_string()
            } else {
                targets.join(", ")
            }
        };
        let actual = (
            show(exact_targets),
            show(other_targets),
            outcome
                .drop
                .map_or("—".to_string(), |reason| format!("{reason:?}")),
        );
        if (actual.0.as_str(), actual.1.as_str(), actual.2.as_str()) != (exact, other, drop) {
            failures.push(format!(
                "{case}: expected {exact} / {other} / {drop}, got {actual:?}"
            ));
        }
    }
    assert_eq!(count, expected_count);
    assert!(
        failures.is_empty(),
        "{} of {count} {status} rows differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn receiver_results_red() {
    results_table("go_receiver_results", "RED", 22);
}

#[test]
fn receiver_results_stay() {
    results_table("go_receiver_results", "STAY", 15);
}

#[test]
fn receiver_results_review() {
    results_table("go_receiver_results_r1", "RED", 9);
    results_table("go_receiver_results_r1", "STAY", 1);
}

#[test]
fn receiver_results_cgo_red() {
    results_table("go_receiver_results_r2", "RED", 4);
}

#[test]
fn receiver_results_cgo_stay() {
    results_table("go_receiver_results_r2", "STAY", 3);
}

/// Known limit (#1220): every file of the library needs cgo, so the builds of the caller that lack
/// it do not compile. Beside it, the same call on a value with a written type.
#[test]
fn receiver_results_known_limit_cgo_only_library() {
    results_table("go_receiver_results_r2", "LIMIT", 2);
}

#[test]
fn method_receiver_results_table() {
    results_table("go_method_results", "RED", 41);
    results_table("go_method_results", "STAY", 13);
    results_table("go_method_results", "LIMIT", 1);
}
