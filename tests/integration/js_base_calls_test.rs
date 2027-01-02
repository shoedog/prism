//! TypeScript instance `this.m()`. See `js_field_class_test` for the fixture format.

use super::js_field_class_test::failures;
use petgraph::visit::EdgeRef;
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::ast::ParsedFile;
use prism::call_graph::CallGraph;
use prism::cpg::{CodePropertyGraph, CpgEdge, CpgNode};
use prism::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult, SaveOutcome};
use prism::languages::Language;
use prism::navigation::types::Reachability;
use prism::navigation::{NavigationIndex, NavigationSession};
use prism::reasoning::seeds::SeedSpec;
use prism::reasoning::taint_reaches::taint_reaches;
use prism::repo_loader::load_repo;
use prism::resolution::{ResolutionConfidence, ResolutionKind};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const PROGRAMS: &str = include_str!("../fixtures/js_base_calls.txt");

const CONTROLS: &str = include_str!("../fixtures/js_base_call_controls.txt");

fn check(programs: &'static str, names: &[&str]) {
    check_through(programs, names, ResolutionConfidence::Exact);
}

fn check_through(programs: &'static str, names: &[&str], confidence: ResolutionConfidence) {
    let failures: Vec<_> = names
        .iter()
        .flat_map(|n| failures(programs, n, confidence))
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn every_program_is_checked() {
    let source = include_str!("js_base_calls_test.rs");
    let missing: Vec<_> = PROGRAMS
        .lines()
        .chain(CONTROLS.lines())
        .filter_map(|l| l.strip_prefix("=== "))
        .filter(|name| !source.contains(&format!("\"{name}\"")))
        .collect();
    assert!(missing.is_empty(), "{missing:?}");
}

/// Every way from `extends` to one class, and the steps above it.
#[test]
fn one_class_above_binds_the_call() {
    check(
        PROGRAMS,
        &[
            "w-relative",
            "w-caller-name-in-base-file",
            "w-js-competitor",
            "w-js-competitor-removed",
            "w-default",
            "w-default-name",
            "w-renamed",
            "w-barrel",
            "w-star",
            "w-alias",
            "w-generic",
            "w-same-file",
            "w-abstract-base",
            "w-abstract-job",
            "w-same-name",
            "w-two-steps",
            "w-two-steps-same-file",
            "w-class-expression",
        ],
    );
}

/// Controls: `extends` does not lead to one class that the source shows.
#[test]
fn no_certain_target_without_one_class() {
    check(
        PROGRAMS,
        &[
            "n-namespace-import",
            "n-mixin",
            "n-condition",
            "n-reassigned",
            "n-written-class",
            "n-package",
            "n-package-above",
            "n-two-stars",
            "n-require",
            "n-cycle",
            "n-shadowed",
        ],
    );
}

/// The nearest class that declares the name decides, also when it gives no answer.
#[test]
fn the_nearest_declaration_is_the_member() {
    check(
        PROGRAMS,
        &[
            "m-nearest",
            "m-own-wins",
            "m-shared-arrow-span",
            "m-constructor-property",
            "m-own-in-abstract-class",
            "m-own-field-hides",
            "m-own-parameter-property-hides",
            "m-own-signature-hides",
            "m-arrow-in-base",
            "m-arrow-written",
            "m-field-in-base",
            "m-accessor-in-base",
            "m-auto-accessor-in-base",
            "m-abstract-in-base",
            "m-static-in-base",
            "m-overloads",
            "m-computed",
            "m-decorated",
            "m-base-decorated",
            "m-job-decorated",
            "m-merged-interface",
            "m-job-merged-interface",
            "m-overridden-below",
            "m-written-in-job",
            "m-private-name",
            "m-mock",
        ],
    );
}

/// Arrow functions keep the surrounding receiver. Other receiver contexts have no new proof.
#[test]
fn this_is_the_class_around_the_call() {
    check(
        CONTROLS,
        &[
            "t-arrow",
            "t-named-arrow",
            "t-function",
            "t-object-method",
            "t-this-parameter",
            "t-accessor",
            "t-nested-class",
        ],
    );
}

#[test]
fn static_calls_keep_main_answers() {
    check_through(
        CONTROLS,
        &[
            "t-static",
            "t-static-overloads",
            "t-static-instance-member",
            "t-static-written",
            "t-static-own-field",
            "t-static-block",
            "t-static-namespace",
            "t-static-js-competitor",
            "t-static-js-competitor-removed",
        ],
        ResolutionConfidence::NameOnly,
    );
}

/// Keep the instance sites in the mixed programs and check that `super(..)` has no proof.
#[test]
fn only_the_method_call_gets_a_target() {
    check(
        CONTROLS,
        &[
            "mixed-not-written",
            "mixed-written-two-above",
            "mixed-overloads",
            "mixed-signature-only",
            "mixed-parameter-property",
            "mixed-prototype-set",
            "mixed-static-block",
            "mixed-two-on-a-line",
            "mixed-two-abstract-on-a-line",
            "mixed-arrow",
            "mixed-eval",
            "mixed-parse-error",
        ],
    );
}

#[test]
fn plain_javascript() {
    check(CONTROLS, &["j-import", "j-same-file"]);
}

/// Main treats the getter as callable and ignores the two declarations that hide the base method.
#[test]
fn known_wrong_same_file_answers_from_main() {
    check(
        CONTROLS,
        &[
            "main-wrong-getter",
            "main-wrong-field",
            "main-wrong-parameter-property",
        ],
    );
}

const USE: &str = "import { Base } from './base';
export class Job extends Base {
  go(word: string) {
    this.run(word);
  }
}
";
const BASE: &str = "export class Base {
  run(text: string) {
    exec(text);
  }
}
";

#[test]
fn a_walk_enters_the_class_above() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("use.ts"), USE).unwrap();
    std::fs::write(dir.path().join("base.ts"), BASE).unwrap();
    let repo = Arc::new(load_repo(dir.path()).unwrap());
    let index = Arc::new(NavigationIndex::build(&repo));
    let session = NavigationSession { index, repo };
    let at = |file: &str, line| {
        [SeedSpec::Loc {
            file: file.into(),
            line,
        }]
    };
    let found = taint_reaches(&session, &at("use.ts", 3), Some(&at("base.ts", 3))).unwrap();
    assert_eq!(
        found.reasoning.unwrap().reachability,
        Some(Reachability::Reached)
    );
}

fn parse(sources: &BTreeMap<String, String>) -> BTreeMap<String, ParsedFile> {
    sources
        .iter()
        .map(|(file, source)| {
            let parsed =
                ParsedFile::parse(file, source, Language::from_path(file).unwrap()).unwrap();
            (file.clone(), parsed)
        })
        .collect()
}

fn targets(graph: &CallGraph) -> Vec<(&str, &str, usize, ResolutionKind, ResolutionConfidence)> {
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.caller.file.starts_with("use.") && site.callee_name == "run")
        .expect("the caller's this.run() is indexed");
    graph
        .resolve_call_site_full(site)
        .resolved
        .into_iter()
        .map(|callee| {
            (
                callee.target.file.as_str(),
                callee.target.name.as_str(),
                callee.target.start_line,
                callee.kind,
                callee.confidence,
            )
        })
        .collect()
}

fn assert_exact(graph: &CallGraph, expected_file: Option<&str>) {
    let targets = targets(graph);
    let found: Vec<_> = targets
        .into_iter()
        .filter(|target| target.4 == ResolutionConfidence::Exact)
        .collect();
    let expected: Vec<_> = expected_file
        .map(|file| {
            (
                file,
                "run",
                2,
                ResolutionKind::SelfReceiver,
                ResolutionConfidence::Exact,
            )
        })
        .into_iter()
        .collect();
    assert_eq!(found, expected);
}

fn call_edges(graph: &CodePropertyGraph) -> Vec<(&str, usize, ResolutionConfidence)> {
    let caller = graph
        .function_node("use.ts", "go")
        .expect("go is in the CPG");
    let mut found = Vec::new();
    for edge in graph.graph.edges(caller) {
        if let (
            CpgEdge::Call(confidence),
            CpgNode::Function {
                name,
                file,
                start_line,
                ..
            },
        ) = (edge.weight(), graph.node(edge.target()))
        {
            assert_eq!(name, "run");
            found.push((file.as_str(), *start_line, *confidence));
        }
    }
    found.sort_unstable();
    found
}

fn assert_cpg_exact(graph: &CodePropertyGraph, expected_file: Option<&str>) {
    assert_exact(&graph.call_graph, expected_file);
    let found: Vec<_> = call_edges(graph)
        .into_iter()
        .filter(|edge| edge.2 == ResolutionConfidence::Exact)
        .collect();
    let expected: Vec<_> = expected_file
        .map(|file| (file, 2, ResolutionConfidence::Exact))
        .into_iter()
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_cached_update_of_the_class_above_matches_a_full_build() {
    let cache = tempfile::tempdir().unwrap();
    let mut sources: BTreeMap<_, _> = [
        ("use.ts", USE),
        ("base.ts", "export { Base } from './middle';"),
        ("middle.ts", "import { Top } from './top'; export class Base extends Top {\n  run(text: string) {}\n}"),
        ("top.ts", "export class Top {}"),
        ("other.ts", BASE),
    ]
    .into_iter()
    .map(|(path, text)| (path.to_string(), text.to_string()))
    .collect();
    let mut current = CodePropertyGraph::build(&parse(&sources));
    assert_cpg_exact(&current, Some("middle.ts"));
    for (edits, expected) in [
        (
            &[
                (
                    "middle.ts",
                    Some("import { Top } from './top'; export class Base extends Top {}"),
                ),
                (
                    "top.ts",
                    Some("export class Top {\n  run(text: string) {}\n}"),
                ),
            ][..],
            Some("top.ts"),
        ),
        (
            &[("base.ts", Some("export { Base } from './other';"))][..],
            Some("other.ts"),
        ),
        (&[("other.ts", None)][..], None),
        (&[("other.ts", Some(BASE))][..], Some("other.ts")),
    ] {
        let hashes = compute_file_hashes(&sources);
        assert_eq!(
            save_cache(&current, &hashes, false, cache.path()).unwrap(),
            SaveOutcome::Saved
        );
        let CacheResult::Hit(cached) = load_cache(&hashes, false, cache.path()) else {
            panic!("the previous epoch must load from disk");
        };
        assert_eq!(targets(&cached.call_graph), targets(&current.call_graph));
        assert_eq!(call_edges(&cached), call_edges(&current));

        let mut changed = BTreeSet::new();
        for &(path, replacement) in edits {
            changed.insert(path.to_string());
            if let Some(text) = replacement {
                sources.insert(path.to_string(), text.to_string());
            } else {
                sources.remove(path).unwrap();
            }
        }
        let files = parse(&sources);
        let new_hashes = compute_file_hashes(&sources);
        let (call_graph, dfg) = match load_cache(&new_hashes, false, cache.path()) {
            CacheResult::PartialHit {
                cached_call_graph,
                cached_dfg,
                changed_files,
            } => {
                assert_eq!(
                    hashes.keys().collect::<Vec<_>>(),
                    new_hashes.keys().collect::<Vec<_>>()
                );
                assert_eq!(changed_files, changed);
                (cached_call_graph, cached_dfg)
            }
            CacheResult::Miss => {
                // The disk cache rejects a file-set change. Exercise the incremental builder
                // explicitly with the previous epoch's graph for deletion and restoration.
                assert_ne!(
                    hashes.keys().collect::<Vec<_>>(),
                    new_hashes.keys().collect::<Vec<_>>()
                );
                (cached.call_graph, cached.dfg)
            }
            CacheResult::Hit(_) => panic!("an edited epoch cannot be a full hit"),
        };
        current = CodePropertyGraph::build_incremental(call_graph, dfg, &changed, &files, None);
        let full = CodePropertyGraph::build(&files);
        assert_eq!(
            targets(&current.call_graph),
            targets(&full.call_graph),
            "{edits:?}"
        );
        assert_eq!(call_edges(&current), call_edges(&full), "{edits:?}");
        assert_cpg_exact(&current, expected);
    }
}

#[test]
fn review_resolves_only_a_loaded_base() {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in [("use.ts", USE), ("base.ts", BASE)] {
        std::fs::write(dir.path().join(path), text).unwrap();
    }
    let mut options = ReviewOptions::new(dir.path());
    options.no_cache = true;
    let caller =
        serde_json::json!({"file_path": "use.ts", "modify_type": "Modified", "diff_lines": [4]});
    let base =
        serde_json::json!({"file_path": "base.ts", "modify_type": "Modified", "diff_lines": [2]});
    for (diff, expected) in [
        (serde_json::json!({"files": [caller.clone()]}), None),
        (
            serde_json::json!({"files": [caller, base]}),
            Some("base.ts"),
        ),
    ] {
        let inputs = load_review_inputs(&options, &diff.to_string()).unwrap();
        assert_eq!(inputs.files.contains_key("base.ts"), expected.is_some());
        let graph = build_context(&inputs, &options).unwrap();
        assert_cpg_exact(&graph.ctx.cpg, expected);
    }
}

#[test]
fn instance_calls_resolve_in_all_typescript_source_extensions() {
    for ext in ["ts", "tsx"] {
        let dir = tempfile::tempdir().unwrap();
        let base = format!("base.{ext}");
        let caller = format!("use.{ext}");
        let source = USE.replace("./base", &format!("./{base}"));
        for (path, text) in [(&caller, source.as_str()), (&base, BASE)] {
            std::fs::write(dir.path().join(path), text).unwrap();
        }
        let repo = load_repo(dir.path()).unwrap();
        assert!(
            repo.files.contains_key(&caller) && repo.files.contains_key(&base),
            "{ext}"
        );
        let graph =
            CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
        assert_exact(&graph, Some(&base));
    }
}
