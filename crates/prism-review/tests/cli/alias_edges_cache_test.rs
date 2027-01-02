//! js-modules slice 1a (#352): the certified alias edges of a warm run are those of a cold one
//! after a change to each kind of input the certificate reads, a partial hit included.
use std::path::Path;

/// The Exact callees of `run`, the route counts, and whether the graph was a full cache hit.
fn run(repo: &Path, cache: Option<&Path>) -> (Vec<String>, serde_json::Value, bool) {
    let nav = |query: &[&str]| {
        let mut command = assert_cmd::Command::cargo_bin("prism").unwrap();
        command.arg("nav");
        match cache {
            Some(dir) => command.arg("--cache-dir").arg(dir),
            None => command.arg("--no-cache"),
        };
        let out = command.args(query).arg("--repo").arg(repo).assert();
        let out = out.success().get_output().clone();
        let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        (v, String::from_utf8_lossy(&out.stderr).into_owned())
    };
    let (stats, stderr) = nav(&["call-stats"]);
    let (callees, _) = nav(&["callees", "--symbol", "run", "--format", "json"]);
    let mut exact: Vec<String> = callees["items"]
        .as_array()
        .unwrap()
        .iter()
        // An unresolved callee is listed without a symbol.
        .filter(|n| n["score"] == 1.0 && !n["symbol"].is_null())
        .map(|n| n.to_string())
        .collect();
    exact.sort();
    let hit = cache.is_some() && !stderr.contains("nav cache:");
    (exact, stats["js_module_routes"].clone(), hit)
}

fn put(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

const BASE: [(&str, &str); 10] = [
    (
        "package.json",
        r#"{"name":"r","private":true,"workspaces":["config","app"]}"#,
    ),
    ("package-lock.json", "{}"),
    (
        "config/package.json",
        r#"{"name":"@acme/tsconfig","version":"1.0.0"}"#,
    ),
    ("config/base.json", r#"{"compilerOptions":{"strict":true}}"#),
    (
        "app/package.json",
        r#"{"name":"app","devDependencies":{"@acme/tsconfig":"*"}}"#,
    ),
    ("app/base.json", r#"{"extends":"@acme/tsconfig/base.json"}"#),
    (
        "app/tsconfig.json",
        r#"{"extends":"./base.json","compilerOptions":{"moduleResolution":"bundler","module":"esnext","paths":{"@/*":["./src/*"]}}}"#,
    ),
    ("app/src/lib/index.ts", "export { f } from './impl';\n"),
    ("app/src/lib/impl.ts", "export function f() { return 1; }\n"),
    (
        "app/src/main.ts",
        "import { f } from '@/lib';\nexport function run() { f(); }\n",
    ),
];

#[test]
fn certified_alias_edges_are_the_same_warm_and_cold() {
    let rows = [
        (
            "only a parent config",
            "app/base.json",
            r#"{"compilerOptions":{"moduleSuffixes":[".native",""]}}"#,
            false,
        ),
        (
            "a preset manifest",
            "config/package.json",
            r#"{"name":"@acme/tsconfig","version":"1.0.0","exports":{"./base.json":"./base.json"}}"#,
            false,
        ),
        (
            "a preset file",
            "config/base.json",
            r#"{"compilerOptions":{"customConditions":["dev"]}}"#,
            false,
        ),
        (
            "a bundler config",
            "app/vite.config.ts",
            "export default { resolve: { alias: { '@': process.env.SRC } } };\n",
            false,
        ),
        (
            "a sibling of the target",
            "app/src/lib.js",
            "export const f = 1;\n",
            false,
        ),
        (
            "a sibling of a hop",
            "app/src/lib/impl.js",
            "export const f = 1;\n",
            false,
        ),
        (
            "an extension-less file beside a hop",
            "app/src/lib/impl",
            "x\n",
            false,
        ),
        (
            "an installed package that declares the alias",
            "node_modules/@types/mock/index.d.ts",
            "declare module '@/lib' { export function f(): string; }\n",
            false,
        ),
        (
            "node_modules above the checkout",
            "../node_modules/x/index.d.ts",
            "export {};\n",
            false,
        ),
        (
            "a partial hit: the terminal",
            "app/src/lib/impl.ts",
            "export const z = 1;\nexport function f() { return z; }\n",
            true,
        ),
        (
            "a partial hit: the barrel names another export",
            "app/src/lib/index.ts",
            "export { g as f } from './impl';\n",
            false,
        ),
        ("an unrelated file", "docs/readme.md", "x\n", true),
    ];
    compare(&BASE, &rows);
}

/// (what changes, path relative to the checkout, text, whether the edge survives)
type Change<'a> = (&'a str, &'a str, &'a str, bool);

fn compare(base: &[(&str, &str)], rows: &[Change<'_>]) {
    let mut wrong = Vec::new();
    for &(what, path, text, survives) in rows {
        let d = tempfile::TempDir::new().unwrap();
        let root = d.path().join("w/r");
        for &(path, text) in base {
            put(&root, path, text);
        }
        let cache = tempfile::TempDir::new().unwrap();
        let first = run(&root, Some(cache.path()));
        if first.0.len() != 1 {
            wrong.push(format!("{what}: no edge before the change: {:?}", first.0));
        }
        assert!(!first.2, "{what}: control, the first run misses");
        let again = run(&root, Some(cache.path()));
        assert!(again.2, "{what}: control, a second run hits");
        assert_eq!((&again.0, &again.1), (&first.0, &first.1), "{what}");
        put(&root, path, text);
        let warm = run(&root, Some(cache.path()));
        let cold = run(&root, None);
        if (&warm.0, &warm.1) != (&cold.0, &cold.1) {
            wrong.push(format!("{what}: warm {warm:?}\ncold {cold:?}"));
        }
        if cold.0.len() != usize::from(survives) {
            wrong.push(format!("{what}: cold {:?}", cold.0));
        }
        let hit = run(&root, Some(cache.path()));
        if !hit.2 || hit.0 != cold.0 {
            wrong.push(format!("{what}: the run after it is no full hit"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

// The other import kinds ask the same table and are part of the cache key, though no edge goes
// through a certified alias for them yet: their route counts are compared too.
#[test]
fn other_import_kinds_are_the_same_warm_and_cold() {
    let importers = [
        (
            "a namespace",
            "import * as ns from '@/lib';\nexport function run() { ns.f(); }\n",
        ),
        (
            "a type-only import",
            "import type { T } from '@/lib';\nexport function run(t: T) { return t; }\n",
        ),
        (
            "a require",
            "const { f } = require('@/lib');\nexport function run() { f(); }\n",
        ),
        (
            "a named import",
            "import { f } from '@/lib';\nexport function run() { f(); }\n",
        ),
    ];
    let jest = r#"{"moduleFileExtensions":["json","ts"],"moduleNameMapper":{"^@/(.*)$":"<rootDir>/src/$1"}}"#;
    // (what changes, path relative to the checkout, text): each refuses the alias.
    let changes = [
        (
            "a sibling of the target",
            "app/src/lib.js",
            "export const f = 1;\n",
        ),
        (
            "a bundler config",
            "app/vite.config.ts",
            "export default { resolve: { alias: { '@': process.env.SRC } } };\n",
        ),
        (
            "a file of a listed extension beside the target",
            "app/src/lib/index.json",
            "{}",
        ),
        ("a manifest that does not parse", "app/package.json", "{,}"),
    ];
    let mut wrong = Vec::new();
    for (kind, importer) in importers {
        for (change, path, text) in changes {
            let what = format!("{kind}, {change}");
            let d = tempfile::TempDir::new().unwrap();
            let root = d.path().join("w/r");
            for (path, text) in BASE {
                put(&root, path, text);
            }
            put(&root, "app/jest.config.json", jest);
            put(&root, "app/src/main.ts", importer);
            let cache = tempfile::TempDir::new().unwrap();
            let first = run(&root, Some(cache.path()));
            assert!(run(&root, Some(cache.path())).2, "{what}: control, a hit");
            put(&root, path, text);
            let warm = run(&root, Some(cache.path()));
            let cold = run(&root, None);
            if (&warm.0, &warm.1) != (&cold.0, &cold.1) {
                wrong.push(format!("{what}: warm {warm:?}\ncold {cold:?}"));
            }
            if cold.1 == first.1 {
                wrong.push(format!("{what}: control, the change moves no count"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

// The entry of a workspace package (certificate E, an exact `exports` key): each input it reads
// is part of the key of the stored navigation graph.
#[test]
fn package_entry_edges_are_the_same_warm_and_cold() {
    let base = [
        (
            "package.json",
            r#"{"name":"r","private":true,"workspaces":["ui","app","tools"]}"#,
        ),
        ("package-lock.json", "{}"),
        ("tsconfig.json", r#"{"compilerOptions":{"strict":true}}"#),
        (
            "ui/package.json",
            r#"{"name":"@acme/ui","exports":{"./form":"./form/index.ts"}}"#,
        ),
        ("ui/form/index.ts", "export { f } from './impl';\n"),
        ("ui/form/impl.ts", "export function f() { return 1; }\n"),
        ("app/package.json", r#"{"name":"app"}"#),
        (
            "app/src/main.ts",
            "import { f } from '@acme/ui/form';\nexport function run() { f(); }\n",
        ),
        (
            "tools/jest.config.js",
            "module.exports = { moduleNameMapper: { '^@other$': '<rootDir>/mock.ts' } };\n",
        ),
        ("tools/mock.ts", "export function f() { return 3; }\n"),
    ];
    let js = "export const f = 1;\n";
    let rows = [
        (
            "the exports value",
            "ui/package.json",
            r#"{"name":"@acme/ui","exports":{"./form":"./dist/form.js"}}"#,
            false,
        ),
        (
            "the declaration of the importer",
            "app/package.json",
            r#"{"name":"app","dependencies":{"@acme/ui":"npm:other@1.0.0"}}"#,
            false,
        ),
        ("a file at the plain subpath", "ui/form.js", js, false),
        ("a platform variant of it", "ui/form.native.ts", js, false),
        ("a .node file beside it", "ui/form.node", "x", false),
        ("a sibling of a hop", "ui/form/impl.js", js, false),
        (
            "a manifest in the plain directory",
            "ui/form/package.json",
            r#"{"main":"x.js"}"#,
            false,
        ),
        (
            "an installed copy",
            "app/node_modules/@acme/ui/form.js",
            js,
            false,
        ),
        (
            "a file for the Classic walk",
            "app/@acme/ui/form.ts",
            js,
            false,
        ),
        (
            "a config that includes the importer",
            "lib/tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@acme/ui/*":["../ui/form/impl"]}},"include":["../app"]}"#,
            false,
        ),
        (
            "the table of another package",
            "tools/jest.config.js",
            "module.exports = { moduleNameMapper: { '^@acme/ui/form$': '<rootDir>/mock.ts' } };\n",
            false,
        ),
        (
            "a partial hit: the entry",
            "ui/form/index.ts",
            "export const z = 1;\nexport { f } from './impl';\n",
            true,
        ),
        (
            "a partial hit: the terminal",
            "ui/form/impl.ts",
            "export const z = 1;\nexport function f() { return z; }\n",
            true,
        ),
        ("an unrelated file", "docs/readme.md", "x\n", true),
    ];
    compare(&base, &rows);
}
