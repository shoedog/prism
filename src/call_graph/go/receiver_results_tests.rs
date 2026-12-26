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
    results_table("go_method_results_r2", "RED", 16);
}

#[test]
fn method_receiver_results_terminal_controls() {
    results_table("go_method_results_r2", "STAY", 20);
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

#[test]
fn assertion_receiver_declarations_match_the_fixture() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_assertion_locals");
    let repo = crate::repo_loader::load_repo(&root).unwrap();
    let graph =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
    let mut differences = Vec::new();
    let table = include_str!("../../../tests/fixtures/go_assertion_locals/EXPECTED.tsv");
    for row in table.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let [case, site, _, _, wanted] = fields.as_slice() else {
            panic!("malformed row: {row}");
        };
        let (file, location) = site.split_once(':').unwrap();
        let (line, method) = location.split_once(' ').unwrap();
        let line = line.parse::<usize>().unwrap();
        let mut sites = graph.calls.values().flatten().filter(|site| {
            site.caller.file == file && site.line == line && site.callee_name == method
        });
        let site = sites
            .next()
            .unwrap_or_else(|| panic!("missing site: {row}"));
        assert!(sites.next().is_none(), "duplicate site: {row}");
        let expected: Vec<_> = wanted.split(", ").filter(|target| *target != "—").collect();
        let mut actual: Vec<_> = graph
            .resolve_call_site_full(site)
            .resolved
            .into_iter()
            .filter(|edge| edge.confidence == ResolutionConfidence::Exact)
            .map(|edge| {
                let target = edge.target;
                format!("{}:{}:{}", target.file, target.start_line, target.name)
            })
            .collect();
        actual.sort();
        if actual != expected {
            differences.push(format!(
                "{case} ({method}): got {actual:?}, expected {expected:?}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn assertion_receiver_in_partly_read_package_matches_written_type() {
    use crate::api::{build_context, load_review_inputs, ReviewOptions};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_assertion_locals");
    let mut options = ReviewOptions::new(&root);
    options.no_cache = true;
    let diff = r#"{"files":[
        {"file_path":"main.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"foreign/types.go","modify_type":"Modified","diff_lines":[]}
    ]}"#;
    let inputs = load_review_inputs(&options, diff).unwrap();
    let context = build_context(&inputs, &options).unwrap();
    let graph = &context.ctx.cpg.call_graph;
    assert!(graph
        .go_import_facts
        .index
        .package_files("foreign/types.go")
        .any(|entry| entry.base == "sibling.go" && entry.outside.is_some()));
    let targets: Vec<_> = graph
        .calls
        .values()
        .flatten()
        .filter(|site| site.caller.name == "typesAndChain" && site.callee_name == "Incomplete")
        .collect();
    let [asserted_site, written_site] = targets.as_slice() else {
        panic!("expected two partial package controls");
    };
    let binding = graph.resolve_call_site_binding(asserted_site);
    let asserted = graph.resolve_call_site_full(asserted_site);
    let written = graph.resolve_call_site_full(written_site);
    let [asserted_edge] = asserted.resolved.as_slice() else {
        panic!("expected the asserted body: {:?}", asserted.resolved);
    };
    let [written_edge] = written.resolved.as_slice() else {
        panic!("expected the written body: {:?}", written.resolved);
    };
    assert_eq!(asserted_edge.target, written_edge.target);
    assert_eq!(asserted_edge.confidence, ResolutionConfidence::Exact);
    assert_eq!(written_edge.confidence, ResolutionConfidence::Exact);
    assert!(matches!(binding.resolved.as_slice(), [edge]
        if edge.target == asserted_edge.target && edge.confidence == ResolutionConfidence::Exact));
    assert_eq!(asserted.drop, written.drop);
}

#[test]
fn assertion_receivers_partial_rebuild_matches_cold() {
    use crate::api::{build_context, load_review_inputs, ReviewOptions};
    use crate::cpg_cache::{self, CacheResult};
    use std::{collections::BTreeSet, fs};

    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let declarations = "package p\ntype Old struct{}\nfunc (Old) Mark() {}\n\
        type New struct{}\nfunc (New) Mark() {}\ntype Alias = Old\n";
    let defs = repo.path().join("defs.go");
    fs::write(&defs, declarations).unwrap();
    fs::write(
        repo.path().join("calls.go"),
        "package p\nvar global, _ = any(Old{}).(Alias)\n\
         func useGlobal() { global.Mark() }\n\
         func useLocal(v any) { local, _ := v.(Alias); local.Mark() }\n",
    )
    .unwrap();
    let diff = r#"{"files":[
        {"file_path":"defs.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"calls.go","modify_type":"Modified","diff_lines":[]}
    ]}"#;
    let mut cached = ReviewOptions::new(repo.path());
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(repo.path());
    cold.no_cache = true;

    let calls = |graph: &CallGraph| {
        let mut sites: Vec<_> = graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == "calls.go" && site.callee_name == "Mark")
            .collect();
        sites.sort_by_key(|site| site.line);
        sites
            .into_iter()
            .map(|site| {
                let outcome = graph.resolve_call_site_full(site);
                let targets: Vec<_> = outcome
                    .resolved
                    .into_iter()
                    .map(|edge| (edge.target.clone(), edge.confidence))
                    .collect();
                (targets, outcome.drop)
            })
            .collect::<Vec<_>>()
    };
    let initial = load_review_inputs(&cached, diff).unwrap();
    let seed = build_context(&initial, &cached).unwrap();
    let seed_calls = calls(&seed.ctx.cpg.call_graph);
    assert_eq!(seed_calls.len(), 2);
    for (targets, _) in &seed_calls {
        assert!(
            matches!(targets.as_slice(), [(target, ResolutionConfidence::Exact)] if target.start_line == 3)
        );
    }
    drop(seed);
    fs::write(&defs, declarations.replace("Alias = Old", "Alias = New")).unwrap();

    let updated = load_review_inputs(&cached, diff).unwrap();
    let hashes = cpg_cache::compute_file_hashes(&updated.sources);
    let key = cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
    assert!(matches!(
        cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
        CacheResult::PartialHit { changed_files, .. }
            if changed_files == BTreeSet::from(["defs.go".to_string()])
    ));
    let rebuilt = build_context(&updated, &cached).unwrap();
    let fresh = build_context(&updated, &cold).unwrap();
    let cold_calls = calls(&fresh.ctx.cpg.call_graph);
    assert_eq!(cold_calls.len(), 2);
    for (targets, _) in &cold_calls {
        assert!(
            matches!(targets.as_slice(), [(target, ResolutionConfidence::Exact)] if target.start_line == 5)
        );
    }
    assert_eq!(calls(&rebuilt.ctx.cpg.call_graph), cold_calls);
}

#[test]
fn assertion_locals_require_a_readable_operand_method_set() {
    use std::collections::{BTreeMap, BTreeSet};

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/go_assertion_locals");
    let repo = crate::repo_loader::load_repo(&root).unwrap();
    let graph =
        CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
    let source = include_str!("../../../tests/fixtures/go_assertion_locals/operand.go");
    let lines: Vec<_> = source.lines().collect();
    let mut calls = BTreeMap::new();
    for site in graph.calls.values().flatten() {
        if site.caller.file != "operand.go"
            || !matches!(
                site.callee_name.as_str(),
                "TargetOnly" | "SingleOnly" | "NamedOnly" | "SignatureOnly" | "Close"
            )
        {
            continue;
        }
        let (_, mark) = lines[site.line - 1].split_once("// ").unwrap();
        let hits = graph.resolve_call_site_full(site).resolved;
        let target_lines: BTreeSet<_> = hits
            .iter()
            .map(|hit| {
                (
                    hit.target.start_line,
                    hit.confidence == ResolutionConfidence::Exact,
                )
            })
            .collect();
        assert!(calls.insert(mark, target_lines).is_none());
    }
    let target = |name: &str| lines.iter().position(|line| line.contains(name)).unwrap() + 1;
    let allowed = BTreeSet::from([(target("func (*OperandAllowed) TargetOnly"), true)]);
    let whole = BTreeSet::from([
        (target("func (*OperandAllowed) TargetOnly"), true),
        (target("func (OperandDecoy) TargetOnly"), true),
    ]);
    let none = BTreeSet::new();
    let named = BTreeSet::from([(target("func (OperandDefinedStruct) NamedOnly"), true)]);
    let single = target("func (OperandDecoy) SingleOnly");
    let single_exact = BTreeSet::from([(single, true)]);
    let single_name_only = BTreeSet::from([(single, false)]);
    let close_name_only = BTreeSet::from([(target("func (OperandDecoy) Close"), false)]);
    let signature_limit =
        BTreeSet::from([(target("func (OperandSignature) SignatureOnly"), false)]);
    let mut differences = Vec::new();
    for (case, direct_want, local_want) in [
        ("parameter", &allowed, &allowed),
        ("field", &allowed, &allowed),
        ("own-field", &allowed, &allowed),
        ("own-pointer-field", &allowed, &allowed),
        ("own-embedded-field", &allowed, &allowed),
        ("captured-receiver", &allowed, &allowed),
        ("shadowed-receiver", &whole, &none),
        ("generic-receiver", &whole, &none),
        ("own-rewritten", &allowed, &whole),
        ("range-field", &allowed, &allowed),
        ("range-array-param", &allowed, &allowed),
        ("range-map-param", &allowed, &allowed),
        ("range-local", &allowed, &allowed),
        ("range-key", &whole, &none),
        ("local", &allowed, &allowed),
        ("result", &whole, &none),
        ("any", &whole, &whole),
        ("embedded", &allowed, &allowed),
        ("pointer", &allowed, &allowed),
        ("write-before", &allowed, &whole),
        ("write-after", &allowed, &whole),
        ("closure", &allowed, &whole),
        ("address", &allowed, &whole),
        ("read-closure", &allowed, &allowed),
        ("shadow", &allowed, &allowed),
        ("redeclare", &allowed, &whole),
        ("chain", &allowed, &allowed),
        ("imported-embed", &allowed, &allowed),
        ("unread-embed", &whole, &none),
        ("name-only", &single_exact, &single_name_only),
        ("defined", &named, &named),
        ("signature-limit", &BTreeSet::new(), &signature_limit),
    ] {
        for (form, want) in [("direct", direct_want), ("local", local_want)] {
            let key = format!("{form}: {case}");
            let got = calls.remove(key.as_str()).unwrap_or_default();
            if &got != want {
                differences.push(format!("{key}: expected {want:?}, got {got:?}"));
            }
        }
    }
    for key in ["local: external-target", "local: external-field"] {
        if calls.remove(key).as_ref() != Some(&close_name_only) {
            differences.push(format!("{key}: expected {close_name_only:?}"));
        }
    }
    assert!(calls.is_empty(), "{calls:?}");
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn assertion_locals_review_programs() {
    assertion_review_table(
        ".review",
        include_str!("../../../tests/fixtures/go_assertion_locals/.review/EXPECTED.tsv"),
    );
}

#[test]
fn assertion_locals_round_two_review_programs() {
    assertion_review_table(
        ".review-r2",
        include_str!("../../../tests/fixtures/go_assertion_locals/.review-r2/EXPECTED.tsv"),
    );
}

fn assertion_review_table(directory: &str, table: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/go_assertion_locals")
        .join(directory);
    let mut differences = Vec::new();
    let mut graphs = std::collections::BTreeMap::new();
    for row in table.lines().skip(1) {
        let fields: Vec<_> = row.split('\t').collect();
        let [program, case, site, _, _, wanted] = fields.as_slice() else {
            panic!("malformed row: {row}");
        };
        let graph = graphs.entry(*program).or_insert_with(|| {
            let repo = crate::repo_loader::load_repo(&root.join(program)).unwrap();
            CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
        });
        let (file, location) = site.split_once(':').unwrap();
        let (line, method) = location.split_once(' ').unwrap();
        let line = line.parse::<usize>().unwrap();
        let mut sites = graph.calls.values().flatten().filter(|site| {
            site.caller.file == file && site.line == line && site.callee_name == method
        });
        let site = sites
            .next()
            .unwrap_or_else(|| panic!("missing site: {row}"));
        assert!(sites.next().is_none(), "duplicate site: {row}");
        let mut actual: Vec<_> = graph
            .resolve_call_site_full(site)
            .resolved
            .into_iter()
            .map(|edge| {
                let target = edge.target;
                let confidence = match edge.confidence {
                    ResolutionConfidence::Exact => "exact",
                    ResolutionConfidence::NameOnly => "name_only",
                };
                format!(
                    "{}:{}:{} [{confidence}]",
                    target.file, target.start_line, target.name
                )
            })
            .collect();
        actual.sort();
        let expected: Vec<_> = wanted.split(", ").filter(|target| *target != "—").collect();
        if actual != expected {
            differences.push(format!(
                "{program}/{case}:{line}: got {actual:?}, expected {expected:?}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n"));
}

#[test]
fn assertion_locals_range_with_var_recovery_disabled() {
    use crate::resolution::ReceiverRecoveryConfig;

    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/go_assertion_locals/.review/fallback");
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
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.name == "rangeDirect" && site.callee_name == "M")
        .unwrap();
    let outcome = graph.resolve_call_site_full(site);
    let [edge] = outcome.resolved.as_slice() else {
        panic!(
            "expected the sole interface supplier: {:?}",
            outcome.resolved
        );
    };
    // Go runs Marker.M through the anonymous carrier, and main binds that same body.
    assert_eq!(
        (
            edge.target.file.as_str(),
            edge.target.start_line,
            edge.target.name.as_str(),
            edge.confidence,
        ),
        ("main.go", 7, "M", ResolutionConfidence::Exact),
    );
}

#[test]
fn assertion_receiver_partial_carrier_and_interface_edits_match_cold() {
    use crate::api::{build_context, load_review_inputs, ReviewOptions};
    use crate::cpg_cache::{self, CacheResult};
    use std::{collections::BTreeSet, fs};

    let repo = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let root = repo.path();
    fs::create_dir(root.join("foreign")).unwrap();
    fs::write(
        root.join("go.mod"),
        "module example.org/assertions\n\ngo 1.23\n",
    )
    .unwrap();
    fs::write(
        root.join("bodies.go"),
        "package p\ntype A struct{}\nfunc (A) Mark() {}\nfunc (A) NeedA() {}\n         type B struct{}\nfunc (B) Mark() {}\nfunc (B) NeedB() {}\n         type Old struct{ A }\ntype New struct{ B }\n",
    ).unwrap();
    let carrier = root.join("carrier.go");
    let bodies = root.join("bodies.go");
    let remote = root.join("foreign/types.go");
    fs::write(&carrier, "package p\ntype Carrier Old\n").unwrap();
    fs::write(
        &remote,
        "package foreign\ntype Remote interface{ NeedA() }\n",
    )
    .unwrap();
    fs::write(
        root.join("calls.go"),
        "package p\nimport \"example.org/assertions/foreign\"\n         type Need interface{ foreign.Remote }\ntype Want interface{ Mark() }\n         func Concrete(v any) { x, _ := v.(Carrier); x.Mark() }\n         func Dispatch(v Need) { x, _ := v.(Want); x.Mark() }\n",
    ).unwrap();

    let diff = r#"{"files":[
        {"file_path":"carrier.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"foreign/types.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"calls.go","modify_type":"Modified","diff_lines":[]},
        {"file_path":"bodies.go","modify_type":"Modified","diff_lines":[]}
    ]}"#;
    let mut cached = ReviewOptions::new(root);
    cached.cache_dir = Some(cache.path().into());
    let mut cold = ReviewOptions::new(root);
    cold.no_cache = true;
    let calls = |graph: &CallGraph| {
        graph
            .calls
            .values()
            .flatten()
            .filter(|site| site.caller.file == "calls.go" && site.callee_name == "Mark")
            .map(|site| {
                let outcome = graph.resolve_call_site_full(site);
                let targets = outcome
                    .resolved
                    .into_iter()
                    .map(|edge| (edge.target.start_line, edge.confidence))
                    .collect::<Vec<_>>();
                (site.caller.name.clone(), targets, outcome.drop)
            })
            .collect::<Vec<_>>()
    };
    let verify = |graph: &CallGraph, concrete_line, dispatch_line| {
        assert_eq!(
            calls(graph),
            vec![
                (
                    "Concrete".to_owned(),
                    vec![(concrete_line, ResolutionConfidence::Exact)],
                    None
                ),
                (
                    "Dispatch".to_owned(),
                    vec![(dispatch_line, ResolutionConfidence::Exact)],
                    None
                ),
            ]
        );
    };

    let initial = load_review_inputs(&cached, diff).unwrap();
    let seed = build_context(&initial, &cached).unwrap();
    verify(&seed.ctx.cpg.call_graph, 3, 3);
    drop(seed);
    for (file, source, changed, dispatch_line) in [
        (&carrier, "package p\ntype Carrier New\n", "carrier.go", 3),
        (
            &remote,
            "package foreign\ntype Remote interface{ NeedB() }\n",
            "foreign/types.go",
            6,
        ),
        (
            &bodies,
            "package p
type A struct{}
func (A) Mark() {}
func (A) NeedA() {}
func (A) NeedB() {}
            type B struct{}
func (B) Mark() {}
func (B) NeedB() int { return 0 }
            type Old struct{ A }
type New struct{ B }
",
            "bodies.go",
            3,
        ),
    ] {
        fs::write(file, source).unwrap();
        let updated = load_review_inputs(&cached, diff).unwrap();
        let hashes = cpg_cache::compute_file_hashes(&updated.sources);
        let key =
            cpg_cache::compute_topology_key(&hashes, &updated.scope_graph_inputs.manifest_hashes);
        assert!(matches!(
            cpg_cache::load_cache_with_topology(&hashes, &key, false, cache.path()),
            CacheResult::PartialHit { changed_files, .. }
                if changed_files == BTreeSet::from([changed.to_owned()])
        ));
        let rebuilt = build_context(&updated, &cached).unwrap();
        let fresh = build_context(&updated, &cold).unwrap();
        let concrete_line = if changed == "bodies.go" { 7 } else { 6 };
        verify(&fresh.ctx.cpg.call_graph, concrete_line, dispatch_line);
        assert_eq!(
            calls(&rebuilt.ctx.cpg.call_graph),
            calls(&fresh.ctx.cpg.call_graph)
        );
    }
}
