use super::js_paths_common::{graph, outcome, write};
use prism::call_graph::CallGraph;
use prism::cpg::CodePropertyGraph;
use prism::cpg_cache::{self, CacheResult};
use prism::repo_loader::{load_repo, LoadedRepo};
use std::collections::BTreeSet;

const APP: &str = "import { f } from './bar';\nexport function run() { return f(); }";
const JS_APP: &str = "import { f } from './bar.js';\nexport function run() { return f(); }";
const IMPL: &str = "export function f() { return 'impl'; }";
const ESM: &str = r#"{"type":"module"}"#;
const NODE_NEXT: &str = r#"{"compilerOptions":{"module":"NodeNext"}}"#;
const CHAIN: &[(&str, &str)] = &[
    ("app.ts", APP),
    ("bar.ts", "export * from './one';"),
    ("one.ts", "export * from './two';"),
    ("two.ts", "export * from './impl';"),
];

fn fixture(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn assert_target(cg: &CallGraph, app: &str, target: Option<(&str, usize)>) {
    let row = outcome(cg, app, "f");
    let targets = row["resolved_targets"].as_array().unwrap();
    match target {
        Some((file, line)) => {
            assert_eq!(targets.len(), 1, "{row}");
            let target = &targets[0];
            assert_eq!(target["function_id"]["file"], file, "{row}");
            assert_eq!(target["function_id"]["name"], "f", "{row}");
            assert_eq!(target["function_id"]["start_line"], line, "{row}");
            assert_eq!(target["confidence"], "exact", "{row}");
            assert_eq!(target["kind"], "import_member", "{row}");
        }
        None => assert!(targets.is_empty(), "{row}"),
    }
}

#[test]
fn clean_named_and_star_chains_can_add_exact_edges() {
    for named in [false, true] {
        for hops in 3..=5 {
            let dir = fixture(&[("app.ts", APP), ("impl.ts", IMPL)]);
            for hop in 0..hops {
                let file = if hop == 0 {
                    "bar.ts".into()
                } else {
                    format!("h{hop}.ts")
                };
                let next = if hop + 1 == hops {
                    "impl".into()
                } else {
                    format!("h{}", hop + 1)
                };
                let exported = if named { "{ f }" } else { "*" };
                write(
                    dir.path(),
                    &file,
                    &format!("export {exported} from './{next}';"),
                );
            }
            let repo = load_repo(dir.path()).unwrap();
            assert_target(&CallGraph::build(&repo.files), "app.ts", None);
            assert_target(
                &graph(dir.path()),
                "app.ts",
                (hops <= 4).then_some(("impl.ts", 1)),
            );
        }
    }
}

#[test]
fn a_default_expression_and_a_live_export_are_distinct_bindings() {
    let dir = fixture(&[
        ("package.json", ESM),
        ("app.js", JS_APP),
        (
            "bar.js",
            "export * from './one.js';\nexport * from './two.js';",
        ),
        ("one.js", "export { default as f } from './side.js';"),
        ("two.js", "export * from './mid.js';"),
        ("mid.js", "export { f } from './impl.js';"),
        ("impl.js", "export const f = () => 'impl';"),
    ]);
    for (export, expected) in [
        ("export default f;", None),
        ("export { f as default };", Some(("impl.js", 1))),
    ] {
        write(
            dir.path(),
            "side.js",
            &format!("import {{ f }} from './impl.js';\n{export}"),
        );
        assert_target(&graph(dir.path()), "app.js", expected);
    }
}

#[test]
fn every_added_hop_needs_one_proven_module() {
    let control = fixture(CHAIN);
    write(control.path(), "impl.ts", IMPL);
    assert_target(&graph(control.path()), "app.ts", Some(("impl.ts", 1)));
    for files in [
        vec![
            ("tsconfig.json", NODE_NEXT),
            (
                "impl/package.json",
                r#"{"main":"real.js","types":"real.ts"}"#,
            ),
            ("impl/index.ts", "export function f() { return 'index'; }"),
            ("impl/real.ts", "export function f() { return 'real'; }"),
        ],
        vec![
            ("two.ts", "export * from './impl.js';"),
            ("impl.js", IMPL),
            ("impl.ts", IMPL),
        ],
        vec![
            ("tsconfig.json", NODE_NEXT),
            ("package.json", ESM),
            ("impl/index.ts", IMPL),
        ],
        vec![
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"moduleSuffixes":[".custom",""]}}"#,
            ),
            ("impl.ts", IMPL),
            ("impl.custom.ts", "export function f() { return 'custom'; }"),
        ],
        vec![("impl.ts", IMPL), ("bar.js", "export * from './one';")],
    ] {
        let dir = fixture(CHAIN);
        for (path, text) in files {
            write(dir.path(), path, text);
        }
        assert_target(&graph(dir.path()), "app.ts", None);
    }
}

#[test]
fn node_next_mode_can_go_outside_its_project_directory() {
    let dir = fixture(&[
        ("package.json", ESM),
        ("app/package.json", r#"{"type":"commonjs"}"#),
        ("app/tsconfig.json", NODE_NEXT),
        ("app/app.ts", &APP.replace("./bar", "../bar.js")),
        ("bar.ts", "export * from './one.js';"),
        ("one.ts", "export * from './two.js';"),
        ("two.ts", "export * from './impl';"),
        ("impl.ts", IMPL),
    ]);
    assert_target(&graph(dir.path()), "app/app.ts", None);
    write(dir.path(), "two.ts", "export * from './impl.js';");
    assert_target(&graph(dir.path()), "app/app.ts", Some(("impl.ts", 1)));
}

#[test]
fn named_type_exports_claim_the_name_before_stars() {
    for (claim, expected) in [
        ("export type * as f from './types';", None),
        ("export interface f { type: string }", None),
        ("export type f = string;", None),
        ("export type { Other as f } from './types';", None),
        (
            "export type * as other from './types';",
            Some(("impl.ts", 1)),
        ),
        ("export type * from './types';", Some(("impl.ts", 1))),
        (
            "export interface other { type: string }",
            Some(("impl.ts", 1)),
        ),
        ("export type other = string;", Some(("impl.ts", 1))),
    ] {
        let dir = fixture(CHAIN);
        write(dir.path(), "impl.ts", IMPL);
        write(dir.path(), "types.ts", "export type Other = string;");
        write(
            dir.path(),
            "two.ts",
            &format!("export * from './impl';\n{claim}"),
        );
        assert_target(&graph(dir.path()), "app.ts", expected);
        write(dir.path(), "app.ts", &APP.replace("./bar", "./two"));
        assert_target(&graph(dir.path()), "app.ts", expected);
    }
}

#[test]
fn a_new_target_requires_every_competing_star_to_be_read() {
    let dir = fixture(&[
        ("package.json", ESM),
        ("app.js", JS_APP),
        ("b.js", "export * from './c.js';"),
        ("c.js", "export * from './impl.js';"),
        ("impl.js", IMPL),
        ("read.js", "export const other = 1;"),
        (
            "node_modules/external-pkg/package.json",
            r#"{"name":"external-pkg","type":"module","exports":"./entry.js"}"#,
        ),
        (
            "node_modules/external-pkg/entry.js",
            "export function f() { return 'external'; }",
        ),
    ]);
    for i in 1..5 {
        write(
            dir.path(),
            &format!("s{i}.js"),
            &format!("export * from './s{}.js';", i + 1),
        );
    }
    write(dir.path(), "s5.js", IMPL);
    for (sibling, expected) in [
        ("external-pkg", None),
        ("./gone.js", None),
        ("./s1.js", None),
        ("./bar.js", None),
        ("./read.js", Some(("impl.js", 1))),
    ] {
        write(
            dir.path(),
            "bar.js",
            &format!("export * from './b.js';\nexport * from '{sibling}';"),
        );
        assert_target(&graph(dir.path()), "app.js", expected);
    }
}

#[test]
fn a_short_answer_survives_a_deeper_alias_claim() {
    let dir = fixture(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"ESNext","moduleResolution":"Bundler","paths":{"@/*":["./*"]}}}"#,
        ),
        ("app.ts", APP),
        ("bar.ts", "export * from './impl';\nexport * from './side';"),
        ("side.ts", "export * from './side1';"),
        ("side2.ts", "export * from './leaf';"),
        ("leaf.ts", "import { f } from '@/impl';\nexport { f };"),
        ("impl.ts", IMPL),
    ]);
    for next in ["side2", "leaf"] {
        write(
            dir.path(),
            "side1.ts",
            &format!("export * from './{next}';"),
        );
        assert_target(&graph(dir.path()), "app.ts", Some(("impl.ts", 1)));
    }
}

#[test]
fn a_short_claim_or_conflict_cannot_be_replaced_by_a_deep_target() {
    let dir = fixture(CHAIN);
    write(dir.path(), "impl.ts", IMPL);
    let bar = "export * from './one';";
    for competing in [
        "export * from './claim';",
        "export * from './first';\nexport * from './second';",
    ] {
        write(dir.path(), "bar.ts", &format!("{bar}\n{competing}"));
        write(dir.path(), "claim.ts", "export const f = 1;");
        write(dir.path(), "first.ts", IMPL);
        write(dir.path(), "second.ts", IMPL);
        assert_target(&graph(dir.path()), "app.ts", None);
    }
    write(dir.path(), "bar.ts", bar);
    assert_target(&graph(dir.path()), "app.ts", Some(("impl.ts", 1)));
}

fn cold(repo: &LoadedRepo) -> CodePropertyGraph {
    CodePropertyGraph::build_enriched_with_scope_graph_inputs(
        &repo.files,
        None,
        repo.scope_graph_inputs.as_ref(),
    )
}

fn store(graph: &CodePropertyGraph, repo: &LoadedRepo, dir: &tempfile::TempDir) -> CacheResult {
    let topology = cpg_cache::compute_topology_key(&repo.file_hashes, &repo.manifest_hashes);
    assert_eq!(
        cpg_cache::save_cache_with_topology(graph, &repo.file_hashes, &topology, false, dir.path())
            .unwrap(),
        cpg_cache::SaveOutcome::Saved
    );
    cpg_cache::load_cache_with_topology(&repo.file_hashes, &topology, false, dir.path())
}

#[test]
fn relative_depth_agrees_between_cold_partial_and_stored_builds() {
    let dir = fixture(CHAIN);
    write(
        dir.path(),
        "impl.ts",
        "export function f() { return 'first'; }\nexport function other() {}",
    );
    let cache = tempfile::tempdir().unwrap();
    let mut before = load_repo(dir.path()).unwrap();
    let mut original = cold(&before);
    assert_target(&original.call_graph, "app.ts", Some(("impl.ts", 1)));

    for (path, source, expected) in [
        (
            "two.ts",
            "export { other as f } from './impl';",
            Some(("impl.ts", 2, "other")),
        ),
        ("impl.js", IMPL, None),
    ] {
        let CacheResult::Hit(stored) = store(&original, &before, &cache) else {
            panic!("expected a stored CPG before {path}");
        };
        write(dir.path(), path, source);
        let after = load_repo(dir.path()).unwrap();
        let rebuilt = cold(&after);
        let topology = cpg_cache::compute_topology_key(&after.file_hashes, &after.manifest_hashes);
        let (cached_call_graph, cached_dfg, changed_files) =
            match cpg_cache::load_cache_with_topology(
                &after.file_hashes,
                &topology,
                false,
                cache.path(),
            ) {
                CacheResult::PartialHit {
                    cached_call_graph,
                    cached_dfg,
                    changed_files,
                } => {
                    assert_eq!(path, "two.ts");
                    (cached_call_graph, cached_dfg, changed_files)
                }
                CacheResult::Miss if path == "impl.js" => {
                    // The normal cache rejects changed topology. Exercise the merge explicitly.
                    (
                        stored.call_graph,
                        stored.dfg,
                        BTreeSet::from([path.to_owned()]),
                    )
                }
                _ => panic!("unexpected cache disposition after {path}"),
            };
        let partial = CodePropertyGraph::build_incremental_with_scope_graph_inputs(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &after.files,
            None,
            after.scope_graph_inputs.as_ref(),
        );
        let CacheResult::Hit(stored) = store(&partial, &after, &cache) else {
            panic!("expected a stored CPG after {path}");
        };
        let row = outcome(&rebuilt.call_graph, "app.ts", "f");
        let targets = row["resolved_targets"].as_array().unwrap();
        if let Some((file, line, name)) = expected {
            assert_eq!(targets.len(), 1, "{row}");
            assert_eq!(targets[0]["function_id"]["file"], file);
            assert_eq!(targets[0]["function_id"]["start_line"], line);
            assert_eq!(targets[0]["function_id"]["name"], name);
            assert_eq!(targets[0]["confidence"], "exact");
        } else {
            assert!(targets.is_empty(), "{row}");
        }
        assert_eq!(outcome(&partial.call_graph, "app.ts", "f"), row, "{path}");
        assert_eq!(outcome(&stored.call_graph, "app.ts", "f"), row, "{path}");
        before = after;
        original = partial;
    }
}

#[test]
fn a_config_with_a_directory_variable_does_not_prove_a_longer_chain() {
    for (include, target) in [
        ("./**/*", Some(("impl.ts", 1))),
        ("${configDir}/**/*", None),
    ] {
        let config = format!(
            r#"{{"compilerOptions":{{"module":"ESNext","moduleResolution":"Bundler"}},"include":["{include}"]}}"#
        );
        let mut files = CHAIN.to_vec();
        files.extend([("impl.ts", IMPL), ("tsconfig.json", config.as_str())]);
        let dir = fixture(&files);
        assert_target(&graph(dir.path()), "app.ts", target);
    }
}
