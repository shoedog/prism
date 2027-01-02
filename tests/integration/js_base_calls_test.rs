//! TypeScript instance `this.m()`. See `js_field_class_test` for the fixture format.

use super::js_field_class_test::failures;
use petgraph::visit::EdgeRef;
use prism::api::{build_context, load_review_inputs, ReviewOptions};
use prism::ast::ParsedFile;
use prism::call_graph::CallGraph;
use prism::cpg::{CodePropertyGraph, CpgContext, CpgEdge, CpgNode};
use prism::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult, SaveOutcome};
use prism::diff::{DiffInfo, DiffInput, ModifyType};
use prism::languages::Language;
use prism::navigation::queries::{
    call_stats, callees, callees_with_confidence, callers, ego_graph,
};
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

/// Constructor proofs in programs that also exercise instance methods.
#[test]
fn js_super_constructor_controls() {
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
            "js-super-type-import",
            "js-super-prototype-barrel",
            "js-super-merged-namespace",
            "js-super-js-collision",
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

#[test]
fn js_super_constructor_walk_enters_the_base() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("base.ts"),
        "export class Base {
  constructor(private text: string) {
    exec(text);
  }
}
",
    )
    .unwrap();
    let at = |file: &str, line| {
        [SeedSpec::Loc {
            file: file.into(),
            line,
        }]
    };
    for (args, reaches) in [
        ("input.word", true),
        ("input.word, ...tail", true),
        ("...tail, input.word", false),
    ] {
        std::fs::write(
            dir.path().join("use.ts"),
            format!(
                "import {{ Base }} from './base';
export class Job extends Base {{
  constructor(input: {{ word: string }}, tail: string[]) {{
    super({args});
  }}
}}
"
            ),
        )
        .unwrap();
        let repo = Arc::new(load_repo(dir.path()).unwrap());
        let index = Arc::new(NavigationIndex::build(&repo));
        let session = NavigationSession { index, repo };
        let edge = callees(&session, None, None, Some("use.ts:3"), 1).unwrap();
        assert_eq!(edge.items.len(), 1, "{args}");
        assert_eq!(edge.items[0].location.file, "base.ts", "{args}");
        let found = taint_reaches(&session, &at("use.ts", 4), Some(&at("base.ts", 3))).unwrap();
        assert_eq!(
            found.reasoning.unwrap().reachability == Some(Reachability::Reached),
            reaches,
            "{args}"
        );
    }
}

#[test]
fn js_super_constructor_does_not_forward_an_ordinary_return_value() {
    let files = parse(&BTreeMap::from([(
        "use.js".into(),
        "class Base {\n  constructor(x) {\n    return x;\n  }\n}\n\
         class Assigned extends Base {\n  constructor(x) {\n    const self = super(x);\n    consume(self);\n  }\n}\n\
         class Nested extends Base {\n  constructor(x) {\n    consume(super(x));\n  }\n}\n\
         function consume(value) { sink(value); }\n"
            .into(),
    )]));
    let graph = CodePropertyGraph::build(&files);
    assert_eq!(
        graph
            .call_graph
            .resolve_callers("constructor", "use.js")
            .len(),
        2
    );
    assert!(!graph
        .graph
        .edge_weights()
        .any(|edge| matches!(edge, CpgEdge::ReturnFlow { .. })));
    assert!(!graph.graph.node_weights().any(|node| matches!(
        node,
        CpgNode::ReturnValue {
            function_start_line: 13,
            ..
        }
    )));
}

#[test]
fn js_super_callers_follow_constructor_identity_across_cached_updates() {
    let dir = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let write = |file, text: &str| std::fs::write(dir.path().join(file), text).unwrap();
    write(
        "use.ts",
        "import { Base } from './index';\n\
         class Job extends Base {\n  constructor() { super(); }\n}\n\
         class Local {\n  constructor() {}\n  super() {}\n}\n\
         class LocalJob extends Local {\n  constructor() { super(); }\n}\n\
         class Unrelated {\n  constructor() {}\n}\nfunction constructor() {}\n",
    );
    let provider = "export class Base {\n  constructor() {}\n}\n";
    write("a.ts", provider);
    write("b.ts", provider);
    // Keep both module probes in the topology across the re-export retarget.
    write(
        "index.ts",
        "export { Base } from './a';\nexport { Base as Other } from './b';",
    );

    let check = |session: &NavigationSession, target: Option<&str>| {
        let graph = session.index.call_graph();
        assert_eq!(
            call_stats(graph)["kind_exact"]["super_call"].as_u64(),
            Some(1 + u64::from(target.is_some()))
        );
        assert_eq!(graph.callers["super"].len(), 2);
        assert!(!graph.callers.contains_key("constructor"));
        assert!(graph.resolve_callers("super", "use.ts").is_empty());
        let local = graph.resolve_callers("constructor", "use.ts");
        assert_eq!(local.iter().map(|s| s.line).collect::<Vec<_>>(), [10]);
        for file in ["a.ts", "b.ts"] {
            let count = usize::from(target == Some(file));
            let sites = graph.resolve_callers("constructor", file);
            assert_eq!(sites.len(), count);
            assert_eq!(
                graph.callers_of_in_file("constructor", 1, Some(file)).len(),
                count
            );
            if session.repo.files.contains_key(file) {
                let loc = format!("{file}:2");
                assert_eq!(
                    callers(session, None, None, Some(&loc), 1)
                        .unwrap()
                        .items
                        .len(),
                    count
                );
            }
        }
        for (line, count) in [(6, 1), (7, 0), (13, 0), (15, 0)] {
            let loc = format!("use.ts:{line}");
            assert_eq!(
                callers(session, None, None, Some(&loc), 1)
                    .unwrap()
                    .items
                    .len(),
                count
            );
        }
        let ego = ego_graph(session, None, None, Some("use.ts:3"), 1, &["Call"]).unwrap();
        assert_eq!(
            ego.graph.unwrap().edges.len(),
            usize::from(target.is_some())
        );
        let out = callees_with_confidence(session, None, None, Some("use.ts:3"), 1, true).unwrap();
        assert_eq!(
            out.items
                .iter()
                .map(|item| item.location.file.as_str())
                .collect::<Vec<_>>(),
            target.into_iter().collect::<Vec<_>>()
        );
    };
    let load = || Arc::new(load_repo(dir.path()).unwrap());
    let repo = load();
    let index = Arc::new(NavigationIndex::build_cached_under(&repo, cache.path()));
    let mut current = NavigationSession { repo, index };
    check(&current, Some("a.ts"));
    let graph = current.index.call_graph();
    let mut removed = graph.clone();
    removed.remove_files(&BTreeSet::from(["a.ts".into()]));
    let mut merged = graph.clone();
    merged.merge(CallGraph::build_direct_subset(
        &current.repo.files,
        &BTreeSet::from(["b.ts".into()]),
    ));
    for graph in [&removed, &merged] {
        assert_eq!(graph.callers["super"].len(), 2);
        assert!(!graph.callers.contains_key("constructor"));
        for file in ["a.ts", "b.ts", "use.ts"] {
            assert!(graph.resolve_callers("constructor", file).is_empty());
            assert!(graph.resolve_callers("super", file).is_empty());
        }
    }

    for (changed, edit, before, after, expected_cache) in [
        (
            "index.ts",
            Some("export { Base as Other } from './a';\nexport { Base } from './b';"),
            Some("a.ts"),
            Some("b.ts"),
            "partial_hit",
        ),
        ("b.ts", None, Some("b.ts"), None, "miss"),
        ("b.ts", Some(provider), None, Some("b.ts"), "miss"),
    ] {
        let (cached, outcome) =
            NavigationIndex::build_cached_under_observed(&current.repo, cache.path());
        assert_eq!(outcome, "hit");
        let cached = NavigationSession {
            index: Arc::new(cached),
            repo: current.repo.clone(),
        };
        check(&cached, before);
        if let Some(text) = edit {
            write(changed, text);
        } else {
            std::fs::remove_file(dir.path().join(changed)).unwrap();
        }
        let repo = load();
        let index = NavigationIndex::build_incremental_from_previous(
            &cached.index,
            &repo,
            &BTreeSet::from([changed.into()]),
        );
        current = NavigationSession {
            repo,
            index: Arc::new(index),
        };
        check(&current, after);
        let (rebuilt, outcome) =
            NavigationIndex::build_cached_under_observed(&current.repo, cache.path());
        assert_eq!(outcome, expected_cache);
        check(
            &NavigationSession {
                index: Arc::new(rebuilt),
                repo: current.repo.clone(),
            },
            after,
        );
    }
}

#[test]
fn js_super_review_scope_keeps_the_base_and_barrel() {
    let mut sources = BTreeMap::from([
        ("base.ts".into(), "export class Base {\n constructor() {}\n}".into()),
        ("index.ts".into(), "export { Base } from './base';".into()),
        ("job.ts".into(), "import { Base } from './index';\nclass Job extends Base {\n constructor() { super(); }\n}".into()),
    ]);
    for i in 0..4 {
        sources.insert(format!("unrelated{i}.py"), "pass".into());
    }
    let files = parse(&sources);
    for file in ["base.ts", "job.ts"] {
        let diff = DiffInput {
            files: vec![DiffInfo {
                file_path: file.into(),
                modify_type: ModifyType::Modified,
                diff_lines: BTreeSet::from([2]),
            }],
        };
        let ctx = CpgContext::build_scoped(&files, &diff, None);
        assert!(ctx.scope.is_some(), "{file}");
        assert_eq!(
            ctx.cpg
                .call_graph
                .resolve_callers("constructor", "base.ts")
                .len(),
            1,
            "{file}"
        );
    }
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
