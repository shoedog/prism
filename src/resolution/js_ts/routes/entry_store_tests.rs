//! Certificate E through the review interface: a stored graph answers as a cold build does after
//! each change to what the certificate reads. A change of a source file is a partial hit, whose
//! incremental build keeps the unchanged importer; navigation discards such a graph, review does
//! not (the navigation rows are in prism-review's `alias_edges_cache_test.rs`).
use super::alias_tests::{checkout, exact};
use crate::api::{build_context, load_review_inputs, ReviewInputs, ReviewOptions};
use crate::cpg_cache::{self, CacheResult};
use std::path::Path;

const MAIN: &str = "app/src/main.ts";
const ENTRY: &str = "ui/form/index.ts";
const IMPL: &str = "ui/form/impl.ts";
const PKG: &str = "ui/package.json";

const BASE: [(&str, &str); 10] = [
    (
        "package.json",
        r#"{"name":"r","private":true,"workspaces":["ui","app","tools"]}"#,
    ),
    ("package-lock.json", "{}"),
    ("tsconfig.json", r#"{"compilerOptions":{"strict":true}}"#),
    (
        PKG,
        r#"{"name":"@acme/ui","exports":{"./form":"./form/index.ts"}}"#,
    ),
    (ENTRY, "export { f } from './impl';\n"),
    (IMPL, "export function f() { return 1; }\n"),
    ("app/package.json", r#"{"name":"app"}"#),
    (
        MAIN,
        "import { f } from '@acme/ui/form';\nexport function run() { f(); }\n",
    ),
    (
        "tools/jest.config.js",
        "module.exports = { moduleNameMapper: { '^@other$': '<rootDir>/mock.ts' } };\n",
    ),
    ("tools/mock.ts", "export function f() { return 3; }\n"),
];

/// The review names the importer and what stands behind the entry.
fn inputs(root: &Path, opts: &ReviewOptions) -> ReviewInputs {
    let files: Vec<String> = [MAIN, ENTRY, IMPL]
        .iter()
        .filter(|p| root.join(p).exists())
        .map(|p| format!(r#"{{"file_path":"{p}","modify_type":"Modified","diff_lines":[1]}}"#))
        .collect();
    load_review_inputs(opts, &format!(r#"{{"files":[{}]}}"#, files.join(","))).unwrap()
}

/// The route of the package import and the Exact targets of `f()`.
fn ask(inputs: &ReviewInputs, opts: &ReviewOptions) -> (String, Vec<String>) {
    let built = build_context(inputs, opts).unwrap();
    let cg = &built.ctx.cpg.call_graph;
    let route = serde_json::to_string(&cg.js_module_route(MAIN, "@acme/ui/form")).unwrap();
    let targets = exact(cg, MAIN, "f").into_iter().flat_map(|(_, to)| to);
    (route, targets.collect())
}

/// What the cache would say to `inputs`, asked as `build_context` asks.
fn kind(inputs: &ReviewInputs, cache: &Path) -> &'static str {
    let hashes = cpg_cache::compute_file_hashes(&inputs.sources);
    let key = cpg_cache::compute_topology_key(&hashes, &inputs.scope_graph_inputs.manifest_hashes);
    match cpg_cache::load_cache_with_topology(&hashes, &key, false, cache) {
        CacheResult::Hit(_) => "hit",
        CacheResult::PartialHit { .. } => "partial",
        CacheResult::Miss => "miss",
    }
}

/// A change: what it is, the path, the new text (empty: removed), what the cache says to it,
/// and whether the call has its target afterwards.
type Change<'a> = (&'a str, &'a str, &'a str, &'a str, bool);

/// Each change from a tree that is `BASE` with `before` added.
fn compare(before: &[(&str, &str)], had_edge: bool, changes: &[Change<'_>]) {
    let mut wrong = Vec::new();
    for &(what, path, text, hit, survives) in changes {
        let mut files = BASE.to_vec();
        files.extend(before);
        let (_d, root) = checkout(&files);
        let cache = tempfile::TempDir::new().unwrap();
        let cold_opts = ReviewOptions::new(&root);
        let mut opts = ReviewOptions::new(&root);
        opts.cache_dir = Some(cache.path().to_path_buf());
        let first = ask(&inputs(&root, &opts), &opts);
        if first.1.len() != usize::from(had_edge) {
            wrong.push(format!("{what}: before the change {first:?}"));
        }
        assert_eq!(kind(&inputs(&root, &opts), cache.path()), "hit", "{what}");
        if text.is_empty() {
            std::fs::remove_file(root.join(path)).unwrap();
        } else {
            let at = root.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }
        let changed = inputs(&root, &opts);
        let said = kind(&changed, cache.path());
        if said != hit {
            wrong.push(format!("{what}: the cache says {said}, want {hit}"));
        }
        let stored = ask(&changed, &opts);
        let cold = ask(&inputs(&root, &cold_opts), &cold_opts);
        if stored != cold {
            wrong.push(format!("{what}: stored {stored:?}\ncold {cold:?}"));
        }
        if cold.1.len() != usize::from(survives) {
            wrong.push(format!("{what}: cold {cold:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn a_stored_review_graph_answers_as_a_cold_one() {
    let changes = [
        (
            "the exports value",
            PKG,
            r#"{"name":"@acme/ui","exports":{"./form":"./dist/form.js"}}"#,
            "miss",
            false,
        ),
        (
            "a file beside the plain subpath",
            "ui/form.js",
            "export const f = 1;\n",
            "miss",
            false,
        ),
        (
            "a platform variant of the plain subpath",
            "ui/form.web.ts",
            "export const f = 1;\n",
            "miss",
            false,
        ),
        (
            "a .json beside the plain subpath",
            "ui/form.json",
            "{}",
            "miss",
            false,
        ),
        (
            "the table of another package",
            "tools/jest.config.js",
            "module.exports = { moduleNameMapper: { '^@acme/ui/form$': '<rootDir>/mock.ts' } };\n",
            "miss",
            false,
        ),
        (
            "the entry",
            ENTRY,
            "export const z = 1;\nexport { f } from './impl';\n",
            "partial",
            true,
        ),
        (
            "the entry exports another name",
            ENTRY,
            "export { g } from './impl';\n",
            "partial",
            false,
        ),
        (
            "the file behind the entry",
            IMPL,
            "export const z = 1;\nexport function f() { return z; }\n",
            "partial",
            true,
        ),
        (
            "the file behind it loses the name",
            IMPL,
            "export function g() { return 1; }\n",
            "partial",
            false,
        ),
    ];
    compare(&[], true, &changes);
    // The other way: what refused the entry goes away.
    let rival = [("ui/form.js", "export const f = 1;\n")];
    compare(
        &rival,
        false,
        &[("the rival goes", "ui/form.js", "", "miss", true)],
    );
}
