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

#[test]
fn method_receiver_results_review_fold() {
    results_table("go_method_results_r1", "RED", 15);
    results_table("go_method_results_r1", "STAY", 19);
}

#[test]
fn method_receiver_results_terminal_red() {
    results_table("go_method_results_r2", "RED", 15);
}

#[test]
fn method_receiver_results_terminal_controls() {
    results_table("go_method_results_r2", "STAY", 21);
}

#[test]
fn method_receiver_results_promotion_path_coverage() {
    results_table("go_method_results_r2", "PATHS", 2);
}

#[test]
fn method_receiver_results_refusals() {
    results_table("go_method_results_r2", "REFUSE", 7);
}

#[test]
fn method_receiver_results_var_recovery_disabled() {
    use crate::resolution::ReceiverRecoveryConfig;

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_method_results_r2");
    let repo = crate::repo_loader::load_repo(&root).unwrap();
    let config = ReceiverRecoveryConfig {
        var_local: false,
        ..ReceiverRecoveryConfig::default()
    };
    let graph = CallGraph::build_with_receiver_config_and_scope_graph_inputs(
        &repo.files,
        &config,
        repo.scope_graph_inputs.as_ref(),
    );
    for name in ["fromGlobal", "fromVar"] {
        let site = graph
            .calls
            .values()
            .flatten()
            .find(|site| {
                site.caller.file == "partial/known_import.go"
                    && site.caller.name == name
                    && site.callee_name == "mark"
            })
            .unwrap();
        assert!(
            graph.resolve_call_site_full(site).resolved.is_empty(),
            "{name} recovered a var receiver with var recovery disabled"
        );
    }
}

#[test]
fn method_receiver_results_partly_read_package() {
    use crate::api::{build_context, load_review_inputs, ReviewOptions};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_method_results_r2");
    let file = "partial/use.go";
    let repo = crate::repo_loader::load_repo(&root).unwrap();
    let full =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());

    let mut opts = ReviewOptions::new(&root);
    opts.no_cache = true;
    let diff =
        r#"{"files":[{"file_path":"partial/use.go","modify_type":"Modified","diff_lines":[]}]}"#;
    let inputs = load_review_inputs(&opts, diff).unwrap();
    let review = build_context(&inputs, &opts).unwrap();
    let partial = &review.ctx.cpg.call_graph;
    assert!(partial
        .go_import_facts
        .index
        .package_files(file)
        .any(|entry| entry.base == "sibling.go" && entry.outside.is_some()));

    for (graph, expected) in [(&full, Some((file, 12))), (partial, None)] {
        let site = graph
            .calls
            .values()
            .flatten()
            .find(|site| {
                site.caller.file == file
                    && site.caller.name == "fromField"
                    && site.callee_name == "mark"
            })
            .unwrap();
        let outcome = graph.resolve_call_site_full(site);
        let exact: Vec<_> = outcome
            .resolved
            .iter()
            .filter(|edge| edge.confidence == ResolutionConfidence::Exact)
            .map(|edge| (edge.target.file.as_str(), edge.target.start_line))
            .collect();
        assert_eq!(exact, expected.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn method_receiver_results_review_cache_parity() {
    use crate::api::{build_context, load_review_inputs, ReviewOptions};
    use crate::cpg_cache::{self, CacheResult};
    use std::{collections::BTreeSet, fs};

    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let write = |file: &str, source: &str| fs::write(repo.path().join(file), source).unwrap();
    write("go.mod", "module example.test/parity\n\ngo 1.22\n");
    let caller = "package p\nimport \"fmt\"\nvar _ = fmt.Sprint\n\
        func use(a Maker) { a.Build().Next().Mark() }\n\
        func local(a Maker) { x := a.Build(); x.Next().Mark() }\n\
        func function() { _, x := Make(); x.Mark() }\n\
        func constructor() { x := NewOld(); x.Mark() }\n";
    let types = "package p\ntype Old struct{}\nfunc (Old) Mark() {}\n\
        type New struct{}\nfunc (New) Mark() {}\n\
        type Maker struct{}\nfunc (Maker) Build() Old { return Old{} }\n\
        func Make() (int, Old) { return 0, Old{} }\n\
        func NewOld() Old { return Old{} }\n";
    let middle = "package p\nfunc (Old) Next() Old { return Old{} }\n\
        func (New) Next() New { return New{} }\n";
    let note = "package p\n";
    let diff: String = ["use.go", "types.go", "middle.go", "note.go"]
        .into_iter()
        .map(|file| format!("diff --git a/{file} b/{file}\n--- a/{file}\n+++ b/{file}\n@@ -1 +1 @@\n-old\n+new\n"))
        .collect();
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;

    fn resolve<'a>(graph: &'a CallGraph, caller: &str) -> crate::resolution::ResolutionOutcome<'a> {
        let site = graph
            .calls
            .values()
            .flatten()
            .find(|site| site.caller.name == caller && site.callee_name == "Mark")
            .unwrap();
        graph.resolve_call_site_full(site)
    }
    let mut failures = Vec::new();
    for (case, file, edited, method_line, function_line, constructor_line) in [
        (
            "signature",
            "types.go",
            types.replace("Build() Old { return Old{}", "Build() New { return New{}"),
            Some(5),
            3,
            3,
        ),
        (
            "body",
            "types.go",
            types.replace(
                "Build() Old { return Old{}",
                "Build() Old { _ = 1; return Old{}",
            ),
            Some(3),
            3,
            3,
        ),
        (
            "comment",
            "note.go",
            format!("{note}// unrelated\n"),
            Some(3),
            3,
            3,
        ),
        (
            "caller",
            "use.go",
            caller.replace("x := a.Build();", "x := a.Build(); _ = x;"),
            Some(3),
            3,
            3,
        ),
        (
            "middle",
            "middle.go",
            middle.replace("Next() Old { return Old{}", "Next() New { return New{}"),
            Some(5),
            3,
            3,
        ),
        (
            "remove",
            "middle.go",
            middle.replace("func (Old) Next() Old { return Old{} }", ""),
            None,
            3,
            3,
        ),
        (
            "ambiguous",
            "middle.go",
            format!("{middle}func (Old) Next() New {{ return New{{}} }}\n"),
            None,
            3,
            3,
        ),
        (
            "function signature",
            "types.go",
            types.replace(
                "(int, Old) { return 0, Old{}",
                "(int, New) { return 0, New{}",
            ),
            Some(3),
            5,
            3,
        ),
        (
            "constructor signature",
            "types.go",
            types.replace("NewOld() Old { return Old{}", "NewOld() New { return New{}"),
            Some(3),
            3,
            5,
        ),
    ] {
        for (file, src) in [
            ("use.go", caller),
            ("types.go", types),
            ("middle.go", middle),
            ("note.go", note),
        ] {
            write(file, src);
        }
        let before = load_review_inputs(&cached, &diff).unwrap();
        let seeded = build_context(&before, &cached).unwrap();
        for name in ["use", "local", "function", "constructor"] {
            assert!(
                resolve(&seeded.ctx.cpg.call_graph, name)
                    .resolved
                    .iter()
                    .any(|edge| {
                        edge.confidence == ResolutionConfidence::Exact
                            && edge.target.start_line == 3
                    }),
                "seed edge missing for {name}"
            );
        }
        drop(seeded);
        let mut edits = vec![edited];
        if case == "comment" {
            edits.push(format!("{note}// a second unrelated edit\n"));
        }
        for edited in edits {
            write(file, &edited);
            let after = load_review_inputs(&cached, &diff).unwrap();
            let hashes = cpg_cache::compute_file_hashes(&after.sources);
            let key =
                cpg_cache::compute_topology_key(&hashes, &after.scope_graph_inputs.manifest_hashes);
            assert!(
                matches!(
                    cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
                    CacheResult::PartialHit { changed_files, .. } if changed_files == BTreeSet::from([file.to_string()])
                ),
                "{case} did not exercise a native partial hit"
            );
            let rebuilt = build_context(&after, &cached).unwrap();
            let fresh = build_context(&after, &cold).unwrap();
            for (name, expected) in [
                ("use", method_line),
                ("local", method_line),
                ("function", Some(function_line)),
                ("constructor", Some(constructor_line)),
            ] {
                let actual = resolve(&rebuilt.ctx.cpg.call_graph, name);
                let reference = resolve(&fresh.ctx.cpg.call_graph, name);
                let exact: Vec<_> = reference
                    .resolved
                    .iter()
                    .filter(|edge| edge.confidence == ResolutionConfidence::Exact)
                    .map(|edge| (edge.target.file.as_str(), edge.target.start_line))
                    .collect();
                let wanted: Vec<_> = expected
                    .into_iter()
                    .map(|line| ("types.go", line))
                    .collect();
                assert_eq!(exact, wanted, "{case}, {name} cold");
                if actual.resolved != reference.resolved || actual.drop != reference.drop {
                    failures.push(format!(
                        "{case}, {name}: partial {:?} / {:?}, cold {:?} / {:?}",
                        actual.resolved, actual.drop, reference.resolved, reference.drop,
                    ));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
