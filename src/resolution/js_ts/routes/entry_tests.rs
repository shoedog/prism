//! Certificate E (`routes/entry.rs`): an exact `exports` key of a workspace package. One tree
//! per form that is read and per danger that refuses, each through the loader, the route table
//! and the call edge.
use super::alias_tests::{checkout, exact, graph};
use crate::call_graph::CallGraph;
use std::collections::BTreeMap;

pub(super) const MAIN: &str = "apps/web/src/main.ts";
pub(super) const SPEC: &str = "@acme/ui/format";
pub(super) const FORMAT: &str = "packages/ui/format.ts";
pub(super) const TSX: &str = "packages/ui/format.tsx";
const INDEX: &str = "packages/ui/format/index.ts";
const INDEX_TSX: &str = "packages/ui/format/index.tsx";
const SRC: &str = "packages/ui/src/fmt.ts";
pub(super) const PKG: &str = "packages/ui/package.json";
const WEB: &str = "apps/web/package.json";
pub(super) const F: &str = "export function f() { return 1; }\n";
const AMBIGUOUS: &str = "entry_ambiguous";
const CONFLICT: &str = "entry_conflict";
const NO_SOURCE: &str = "entry_no_source";
const UNCERTIFIED: &str = "entry_uncertified";

pub(super) type Change<'a> = (&'a str, &'a str);
type Row<'a> = (&'a str, &'a str, &'a [Change<'a>], &'a str);

/// The manifest of `@acme/ui` with `exports` written as `value`.
fn exports(value: &str) -> String {
    format!(r#"{{"name":"@acme/ui","version":"1.0.0","exports":{value}}}"#)
}

/// The manifest whose one key `./format` names `path`.
pub(super) fn key(path: &str) -> String {
    exports(&format!(r#"{{"./format":"{path}"}}"#))
}

/// An npm workspace whose `apps/web` imports `f` from `SPEC` and declares nothing.
pub(super) fn base() -> BTreeMap<String, String> {
    let main = format!("import {{ f }} from '{SPEC}';\nexport function run() {{ f(); }}\n");
    let pkg = key("./format.ts");
    let files = [
        (
            "package.json",
            r#"{"name":"root","private":true,"workspaces":["packages/*","apps/*"]}"#,
        ),
        ("package-lock.json", r#"{"lockfileVersion":3}"#),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#,
        ),
        (WEB, r#"{"name":"web"}"#),
        (PKG, &pkg),
        (FORMAT, F),
        (MAIN, &main),
    ];
    files
        .iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect()
}

/// `files` with `change` laid over it, on disk; an empty text removes a file.
pub(super) fn tree(
    mut files: BTreeMap<String, String>,
    change: &[Change<'_>],
) -> (tempfile::TempDir, std::path::PathBuf) {
    for (path, text) in change {
        files.insert(path.to_string(), text.to_string());
    }
    let files: Vec<(&str, &str)> = files
        .iter()
        .filter(|(_, t)| !t.is_empty())
        .map(|(p, t)| (p.as_str(), t.as_str()))
        .collect();
    checkout(&files)
}

/// The route of `spec`: the file of a package proof, `alias:<file>`, else the reason.
pub(super) fn answer(cg: &CallGraph, importer: &str, spec: &str) -> String {
    let route = serde_json::to_value(cg.js_module_route(importer, spec).expect("a row")).unwrap();
    let text = |p: &str| route.pointer(p).and_then(|v| v.as_str()).map(str::to_owned);
    let file = text("/file/file").and_then(|file| match text("/file/proof")?.as_str() {
        "package_source" => Some(file),
        proof => Some(format!("{proof}:{file}")),
    });
    file.or(text("/in_repo_package/reason"))
        .or(text("/unknown/reason"))
        .unwrap_or_else(|| route.to_string())
}

/// The route of `spec` and the Exact targets of `f()`, for the base tree with `change`.
fn run(spec: &str, change: &[Change<'_>]) -> (String, Vec<String>) {
    let mut files = base();
    let main = files[MAIN].replace(SPEC, spec);
    files.insert(MAIN.into(), main);
    let (_d, root) = tree(files, change);
    observe(&root, spec)
}

fn observe(root: &std::path::Path, spec: &str) -> (String, Vec<String>) {
    let cg = graph(root);
    let sites = exact(&cg, MAIN, "f");
    assert_eq!(sites.len(), 1, "{sites:?}");
    (answer(&cg, MAIN, spec), sites[0].1.clone())
}

/// The route is `want`, and there is an edge exactly for a file.
fn check(rows: &[Row<'_>]) {
    let mut wrong = Vec::new();
    for (id, spec, change, want) in rows {
        let (route, edge) = run(spec, change);
        let file = want.strip_prefix("alias:").unwrap_or(want);
        let mut target: Vec<String> = Vec::new();
        if file.contains(".ts") {
            target.push(format!("{file}#f"));
        }
        if route != *want || edge != target {
            wrong.push(format!("{id}: route {route}, edge {edge:?}, want {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn an_exact_exports_key_to_a_source_is_a_target() {
    let moved = key("./src/fmt.ts");
    let index = key("./format/index.ts");
    let tsx = key("./format.tsx");
    let index_tsx = key("./format/index.tsx");
    let spelled = exports(r#"{"./format.js":"./format.ts"}"#);
    let more = exports(r#"{".":"./x.js","./format":"./format.ts","./other/*":"./other/*.ts"}"#);
    let star = exports(r#"{"./format":"./format.ts","./*":"./*.ts"}"#);
    let versions = r#"{"name":"@acme/ui","exports":{"./format":"./format.ts"},"typesVersions":{"*":{"format":["./format.ts"]}}}"#;
    let pnpm: &[Change<'_>] = &[
        ("package-lock.json", ""),
        ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
        (
            "pnpm-workspace.yaml",
            "packages:\n  - packages/*\n  - apps/*\n",
        ),
        (
            WEB,
            r#"{"name":"web","dependencies":{"@acme/ui":"workspace:*"}}"#,
        ),
    ];
    let other_table =
        "module.exports = { moduleNameMapper: { '^@other/(.*)$': '<rootDir>/x/$1' } };";
    let same_elsewhere =
        "module.exports = { moduleNameMapper: { '^@acme/ui/(.*)$': '<rootDir>/../ui/$1' } };";
    let twin = "export function f(): number;\n";
    check(&[
        ("the plain subpath is the file", SPEC, &[], FORMAT),
        (
            "the plain subpath names nothing",
            SPEC,
            &[(PKG, &moved), (FORMAT, ""), (SRC, F)],
            SRC,
        ),
        (
            "the plain subpath is the directory index",
            SPEC,
            &[(PKG, &index), (FORMAT, ""), (INDEX, F)],
            INDEX,
        ),
        (
            "a .tsx value",
            SPEC,
            &[(PKG, &tsx), (FORMAT, ""), (TSX, F)],
            TSX,
        ),
        (
            "a .tsx index",
            SPEC,
            &[(PKG, &index_tsx), (FORMAT, ""), (INDEX_TSX, F)],
            INDEX_TSX,
        ),
        (
            "a declaration twin",
            SPEC,
            &[("packages/ui/format.d.ts", twin)],
            FORMAT,
        ),
        (
            "a declaration twin of the index",
            SPEC,
            &[
                (PKG, &index),
                (FORMAT, ""),
                (INDEX, F),
                ("packages/ui/format/index.d.ts", twin),
            ],
            INDEX,
        ),
        (
            "a spelled .js subpath of the same source",
            "@acme/ui/format.js",
            &[(PKG, &spelled)],
            FORMAT,
        ),
        ("other keys beside it", SPEC, &[(PKG, &more)], FORMAT),
        ("a star that agrees", SPEC, &[(PKG, &star)], FORMAT),
        (
            "typesVersions to the same file",
            SPEC,
            &[(PKG, versions)],
            FORMAT,
        ),
        ("pnpm, declared", SPEC, pnpm, FORMAT),
        (
            "a table of another name",
            SPEC,
            &[("apps/web/jest.config.js", other_table)],
            FORMAT,
        ),
        (
            "a table elsewhere that names the same file",
            SPEC,
            &[("packages/atoms/jest.config.js", same_elsewhere)],
            FORMAT,
        ),
    ]);
}

#[test]
fn a_form_that_is_not_read_has_no_target() {
    let form = |id, value: &str| {
        let pkg = exports(value);
        check(&[(id, SPEC, &[(PKG, &pkg)], UNCERTIFIED)]);
    };
    form("conditions", r#"{"./format":{"import":"./format.ts"}}"#);
    form(
        "default condition",
        r#"{"./format":{"default":"./format.ts"}}"#,
    );
    form("array", r#"{"./format":["./format.ts"]}"#);
    form("null", r#"{"./format":null}"#);
    form("star", r#"{"./*":"./*.ts"}"#);
    form("folder", r#"{"./":"./"}"#);
    form("no key", r#"{"./other":"./format.ts"}"#);
    form("a string", r#""./format.ts""#);
    form("top conditions", r#"{"import":"./format.ts"}"#);
    form(
        "mixed keys",
        r#"{"./format":"./format.ts","import":"./x.ts"}"#,
    );
    form("no dot", r#"{"./format":"format.ts"}"#);
    form("dots", r#"{"./format":"./src/../format.ts"}"#);
    form("a star in the value", r#"{"./format":"./*.ts"}"#);
    let root = exports(r#"{".":"./format.ts","./format":"./format.ts"}"#);
    let published = r#"{"name":"@acme/ui","exports":{"./format":"./format.ts"},"publishConfig":{"directory":"dist"}}"#;
    check(&[
        ("the bare name", "@acme/ui", &[(PKG, &root)], UNCERTIFIED),
        (
            "no exports",
            SPEC,
            &[(PKG, r#"{"name":"@acme/ui"}"#)],
            UNCERTIFIED,
        ),
        (
            "the bare name without exports",
            "@acme/ui",
            &[(PKG, r#"{"name":"@acme/ui","main":"./format.ts"}"#)],
            UNCERTIFIED,
        ),
        ("an empty segment", "@acme/ui//format", &[], UNCERTIFIED),
        ("a trailing slash", "@acme/ui/format/", &[], UNCERTIFIED),
        (
            "pnpm links another directory",
            SPEC,
            &[(PKG, published)],
            UNCERTIFIED,
        ),
        (
            "no TypeScript config",
            SPEC,
            &[("tsconfig.json", "")],
            UNCERTIFIED,
        ),
    ]);
}

#[test]
fn a_value_that_is_no_source_as_written_has_no_target() {
    let of = |id, value: &str, change: &[Change<'_>]| {
        let pkg = key(value);
        let mut all = vec![(PKG, pkg.as_str())];
        all.extend(change);
        check(&[(id, SPEC, &all, NO_SOURCE)]);
    };
    of("a build output", "./dist/format.js", &[]);
    of(
        "a build output that is present",
        "./dist/format.js",
        &[("packages/ui/dist/format.js", F)],
    );
    of("a .js value with its source", "./format.js", &[]);
    of(
        "a declaration",
        "./format.d.ts",
        &[("packages/ui/format.d.ts", "export function f(): number;\n")],
    );
    of("no extension", "./format", &[]);
    of("a directory", "./format", &[(FORMAT, ""), (INDEX, F)]);
    of("a source that is not there", "./dist/format.ts", &[]);
}

/// Each form a tool without `exports` reads at the plain subpath, beside or instead of the file
/// that `exports` names. The controls are the rows of
/// `an_exact_exports_key_to_a_source_is_a_target`, and one here per form that is a source.
#[test]
fn another_file_at_the_plain_subpath_has_no_target() {
    let text = |name: &str| match name.rsplit_once('.').map(|(_, e)| e) {
        Some("json") if name.ends_with("package.json") => r#"{"main":"other.js"}"#,
        Some("json") => "{}",
        Some("node") | None => "x",
        _ => F,
    };
    let beside_file = [
        "format.tsx",
        "format.js",
        "format.jsx",
        "format.mjs",
        "format.cjs",
        "format.mts",
        "format.cts",
        "format.json",
        "format.node",
        "format",
        "format/index.ts",
        "format/index.tsx",
        "format/index.d.ts",
        "format/index.js",
        "format/index.json",
        "format/index.node",
        "format/package.json",
        "format.web.ts",
        "format.native.tsx",
        "format.ios.js",
        "format.android.ts",
        "format/index.web.ts",
    ];
    let beside_index = [
        "format.ts",
        "format.tsx",
        "format.d.ts",
        "format.js",
        "format.json",
        "format/index.tsx",
        "format/index.js",
        "format/index.json",
        "format/package.json",
        "format.web.ts",
        "format/index.native.ts",
    ];
    let instead = [
        "format.ts",
        "format.d.ts",
        "format.js",
        "format.json",
        "format.node",
        "format/index.ts",
        "format/index.js",
        "format/package.json",
        "format.web.ts",
    ];
    let index = key("./format/index.ts");
    let moved = key("./src/fmt.ts");
    let shapes: [(&str, &[&str], Vec<Change<'_>>); 3] = [
        ("beside the file", &beside_file, vec![]),
        (
            "beside the index",
            &beside_index,
            vec![(PKG, index.as_str()), (FORMAT, ""), (INDEX, F)],
        ),
        (
            "instead of the file",
            &instead,
            vec![(PKG, moved.as_str()), (FORMAT, ""), (SRC, F)],
        ),
    ];
    let mut wrong = Vec::new();
    for (shape, names, start) in shapes {
        for name in names {
            let path = format!("packages/ui/{name}");
            let mut change = start.clone();
            change.push((path.as_str(), text(name)));
            let (route, edge) = run(SPEC, &change);
            if route != AMBIGUOUS || !edge.is_empty() {
                wrong.push(format!("{name} {shape}: route {route}, edge {edge:?}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    // Controls: the plain subpath leads to the very file that `exports` names.
    let tsx = key("./format.tsx");
    let index_tsx = key("./format/index.tsx");
    check(&[
        (
            "format.tsx",
            SPEC,
            &[(PKG, &tsx), (FORMAT, ""), (TSX, F)],
            TSX,
        ),
        (
            "format/index.ts",
            SPEC,
            &[(PKG, &index), (FORMAT, ""), (INDEX, F)],
            INDEX,
        ),
        (
            "format/index.tsx",
            SPEC,
            &[(PKG, &index_tsx), (FORMAT, ""), (INDEX_TSX, F)],
            INDEX_TSX,
        ),
    ]);
}

#[test]
fn another_route_to_another_file_has_no_target() {
    let other = ("packages/ui/src/fmt.ts", F);
    let star = exports(r#"{"./format":"./format.ts","./*":"./src/*.ts"}"#);
    let versions = r#"{"name":"@acme/ui","exports":{"./format":"./format.ts"},"typesVersions":{"*":{"format":["src/fmt.ts"]}}}"#;
    let swapped = r#"{"name":"@acme/ui","exports":{"./format":"./format.ts"},"browser":{"./format.ts":"./web.ts"}}"#;
    let ambient = |n: &str| format!("declare module '{n}' {{ export function f(): string; }}");
    check(&[
        (
            "a star that names another file",
            SPEC,
            &[(PKG, &star), ("packages/ui/src/format.ts", F)],
            CONFLICT,
        ),
        (
            "typesVersions names another file",
            SPEC,
            &[(PKG, versions), other],
            CONFLICT,
        ),
        (
            "an installed copy",
            SPEC,
            &[("apps/web/node_modules/@acme/ui/format.js", F)],
            CONFLICT,
        ),
        (
            "a browser map of the package",
            SPEC,
            &[(PKG, swapped)],
            CONFLICT,
        ),
        (
            "an ambient module",
            SPEC,
            &[("types/a.d.ts", &ambient(SPEC))],
            "ambient_claim",
        ),
        (
            "an ambient pattern",
            SPEC,
            &[("types/a.d.ts", &ambient("@acme/ui/*"))],
            CONFLICT,
        ),
        (
            "a browser map of the importer",
            SPEC,
            &[(WEB, r#"{"name":"web","browser":{"@acme/ui":"./ui.js"}}"#)],
            "browser_map",
        ),
        (
            "a file for the Classic walk",
            SPEC,
            &[("apps/web/@acme/ui/format.ts", F)],
            "classic_candidate",
        ),
        (
            "moduleSuffixes",
            SPEC,
            &[(
                "tsconfig.json",
                r#"{"compilerOptions":{"moduleSuffixes":[".ios",""]}}"#,
            )],
            "entry_config_option",
        ),
    ]);
}

/// A tsconfig or a bundler table that claims the name keeps the answer that main has, also when
/// it leads to the same file.
#[test]
fn a_claimed_name_keeps_the_answer_it_had() {
    let paths = |to: &str| {
        format!(
            r#"{{"compilerOptions":{{"module":"esnext","moduleResolution":"bundler","paths":{{"@acme/ui/*":["{to}/*"]}}}},"include":[".","../web"]}}"#
        )
    };
    let (same, rival) = (paths("../../packages/ui"), paths("./mock"));
    let mapper = |to: &str| {
        format!("module.exports = {{ moduleNameMapper: {{ '^@acme/ui/(.*)$': '<rootDir>/{to}/$1' }} }};")
    };
    let (mock, own) = (mapper("mock"), mapper("../../packages/ui"));
    let aliased = format!("alias:{FORMAT}");
    // TypeScript reads `\\` as `/` in `include`, so this config governs the importer too.
    let backslashes = same.replace(r#""../web""#, r#""..\\web""#);
    assert_ne!(backslashes, same);
    check(&[
        (
            "paths above the importer, the same file",
            SPEC,
            &[("apps/web/tsconfig.json", &same)],
            &aliased,
        ),
        (
            "paths beside the importer, the same file",
            SPEC,
            &[("apps/lib/tsconfig.json", &same)],
            "no_file",
        ),
        (
            "paths beside the importer, `include` with backslashes",
            SPEC,
            &[("apps/lib/tsconfig.json", &backslashes)],
            "no_file",
        ),
        (
            "paths beside the importer, another file",
            SPEC,
            &[
                ("apps/lib/tsconfig.json", &rival),
                ("apps/lib/mock/format.ts", F),
            ],
            "no_file",
        ),
        (
            "a table above, the same file",
            SPEC,
            &[("apps/web/jest.config.js", &own)],
            "bundler_alias",
        ),
        (
            "a table above, another file",
            SPEC,
            &[
                ("apps/web/jest.config.js", &mock),
                ("apps/web/mock/format.ts", F),
            ],
            "bundler_alias",
        ),
        (
            "a table above that cannot be read",
            SPEC,
            &[("apps/web/vite.config.ts", "export default {{{\n")],
            "bundler_config_unread",
        ),
        (
            "a table of another package that replaces the specifier",
            SPEC,
            &[
                ("packages/atoms/jest.config.js", &mock),
                ("packages/atoms/mock/format.ts", F),
            ],
            CONFLICT,
        ),
    ]);
}

#[test]
fn entry_requires_config_parent_authority() {
    let parent = (
        "packages/config/package.json",
        r#"{"name":"@acme/config","version":"1.0.0"}"#,
    );
    let settings = (
        "packages/config/base.json",
        r#"{"compilerOptions":{"baseUrl":"${configDir}"},"include":["${configDir}/src"]}"#,
    );
    let child = (
        "apps/web/tsconfig.json",
        r#"{"extends":"@acme/config/base.json"}"#,
    );
    let external = (
        "apps/web/tsconfig.json",
        r#"{"extends":"@external/config/base.json"}"#,
    );
    let installed = r#"{"compilerOptions":{"paths":{"@acme/ui/format":["./mock.ts"]}}}"#;
    let config_option = "entry_config_option";
    check(&[
        (
            "external parent",
            SPEC,
            &[
                external,
                (
                    "apps/web/node_modules/@external/config/base.json",
                    installed,
                ),
            ],
            config_option,
        ),
        (
            "shadowed workspace parent",
            SPEC,
            &[
                parent,
                settings,
                child,
                ("apps/web/node_modules/@acme/config/base.json", installed),
            ],
            config_option,
        ),
        (
            "unproved workspace parent",
            SPEC,
            &[
                parent,
                settings,
                child,
                (
                    WEB,
                    r#"{"name":"web","devDependencies":{"@acme/config":"^2.0.0"}}"#,
                ),
            ],
            config_option,
        ),
        (
            "proved workspace parent with substituted configDir",
            SPEC,
            &[parent, settings, child],
            FORMAT,
        ),
        (
            "malformed options",
            SPEC,
            &[(
                "apps/web/tsconfig.json",
                r#"{"compilerOptions":{"paths":[]}}"#,
            )],
            config_option,
        ),
        (
            "unsubstituted typeRoots",
            SPEC,
            &[(
                "apps/web/tsconfig.json",
                r#"{"compilerOptions":{"typeRoots":["${configDir}/../../types"]}}"#,
            )],
            config_option,
        ),
    ]);
}

#[test]
fn entry_checks_paths_in_captured_projects() {
    let project = "apps/lib/tsconfig.json";
    let driver = ("apps/lib/driver.ts", "import '../web/src/main';");
    let mock = ("apps/lib/mock.ts", "export function f() { return 2; }");
    let config = |file: &str, key: &str, target: &str| {
        serde_json::json!({
            "compilerOptions": {"paths": {key: [target]}},
            "files": [file],
        })
        .to_string()
    };
    let transitive = config("driver.ts", SPEC, "./mock.ts");
    let letter_case = config("../Web/src/main.ts", "@acme/ui/*", "./*");
    let same = config("driver.ts", SPEC, "../../packages/ui/format.ts");
    let missing = config("driver.ts", "@acme/ui/*", "./missing/*");
    let unrelated = config("driver.ts", "@acme/other/*", "./mock.ts");
    let mut inherited: serde_json::Value = serde_json::from_str(&transitive).unwrap();
    inherited["extends"] = serde_json::json!("@external/config/base.json");
    let inherited = inherited.to_string();
    check(&[
        (
            "transitive member",
            SPEC,
            &[(project, &transitive), driver, mock],
            CONFLICT,
        ),
        (
            "files with different case",
            SPEC,
            &[(project, &letter_case), ("apps/lib/format.ts", mock.1)],
            CONFLICT,
        ),
        (
            "a matched target with an unproved baseUrl",
            SPEC,
            &[
                (project, &inherited),
                driver,
                (
                    "apps/lib/node_modules/@external/config/base.json",
                    r#"{"compilerOptions":{"baseUrl":"../../../replacement"}}"#,
                ),
                ("apps/lib/replacement/mock.ts", mock.1),
            ],
            CONFLICT,
        ),
        ("same file", SPEC, &[(project, &same), driver], FORMAT),
        (
            "absent target",
            SPEC,
            &[(project, &missing), driver],
            FORMAT,
        ),
        (
            "unrelated key",
            SPEC,
            &[(project, &unrelated), driver, mock],
            FORMAT,
        ),
    ]);
}

#[test]
fn entry_checks_paths_in_a_project_with_absolute_files() {
    let (_d, root) = tree(base(), &[("apps/lib/mock.ts", F)]);
    let content = serde_json::json!({
        "compilerOptions": {"paths": {SPEC: ["./mock.ts"]}},
        "files": [root.join(MAIN)],
    });
    std::fs::write(root.join("apps/lib/tsconfig.json"), content.to_string()).unwrap();
    assert_eq!(
        observe(&root, SPEC),
        (CONFLICT.to_owned(), Vec::new()),
        "absolute files entry"
    );
}

#[test]
fn entry_requires_parent_authority_for_absolute_members() {
    let (_d, root) = tree(
        base(),
        &[
            ("apps/lib/mock.ts", "export function f() { return 2; }"),
            (
                "apps/lib/node_modules/@external/config/base.json",
                r#"{"compilerOptions":{"paths":{"@acme/ui/format":["${configDir}/mock.ts"]}}}"#,
            ),
        ],
    );
    let project = root.join("apps/lib/tsconfig.json");
    let content = |member: &str| {
        serde_json::json!({
            "extends": "@external/config/base.json",
            "files": [member],
        })
        .to_string()
    };
    std::fs::write(&project, content(root.join(FORMAT).to_str().unwrap())).unwrap();
    assert_eq!(
        observe(&root, SPEC),
        (FORMAT.into(), vec![format!("{FORMAT}#f")])
    );
    std::fs::write(&project, content(root.join(MAIN).to_str().unwrap())).unwrap();
    assert_eq!(observe(&root, SPEC), ("entry_config_option".into(), vec![]));
}

#[test]
fn entry_requires_matching_table_values_to_lead_to_its_file() {
    let config = "apps/lib/webpack.config.cjs";
    let table = |path: &str, extensions: &str| {
        format!(
            "const path = require('node:path'); module.exports = {{ resolve: {{ {extensions} alias: {{ '@acme/ui/format$': path.resolve(__dirname, '{path}') }} }} }};"
        )
    };
    let custom = "extensions: ['.jsm', '.ts'],";
    let stem = table("../../packages/ui/format", custom);
    let index = key("./format/index.ts");
    let missing = table("mock", "");
    let with_extensions = table("mock", custom);
    let folder = table("../../packages/ui/format", "");
    check(&[
        ("certified stem", SPEC, &[(config, &stem)], FORMAT),
        (
            "certified folder",
            SPEC,
            &[(config, &folder), (PKG, &index), (FORMAT, ""), (INDEX, F)],
            INDEX,
        ),
        ("absent", SPEC, &[(config, &missing)], CONFLICT),
        (
            "absent with extensions",
            SPEC,
            &[(config, &with_extensions)],
            CONFLICT,
        ),
        (
            "custom extension",
            SPEC,
            &[
                (config, &with_extensions),
                ("apps/lib/mock.jsm", "export function f() { return 2; }"),
            ],
            CONFLICT,
        ),
        (
            "ordinary extension",
            SPEC,
            &[
                (config, &with_extensions),
                ("apps/lib/mock.ts", "export function f() { return 2; }"),
            ],
            CONFLICT,
        ),
    ]);
}

#[test]
fn entry_requires_a_readable_matching_esbuild_extension_list() {
    let config = "apps/lib/esbuild.config.cjs";
    let table = |suffix: &str, list: &str| {
        format!(
            "const path = require('node:path'); module.exports = {{ resolveExtensions: {list}, alias: {{ '@acme/ui/format': path.resolve(__dirname, '../../packages/ui/format{suffix}') }} }};"
        )
    };
    let rival = (
        "packages/ui/format.test.ts",
        "export function f() { return 2; }",
    );
    let rival_first = table("", "['.test.ts', '.ts']");
    let certified_first = table("", "['.ts', '.test.ts']");
    let no_match = table("", "['.js']");
    let unread = table("", "['.ts', ...['.js']]");
    let explicit = table(".ts", "['.test.ts']");
    check(&[
        (
            "rival first",
            SPEC,
            &[(config, &rival_first), rival],
            CONFLICT,
        ),
        (
            "certified first",
            SPEC,
            &[(config, &certified_first), rival],
            CONFLICT,
        ),
        ("no match", SPEC, &[(config, &no_match)], CONFLICT),
        ("unread list", SPEC, &[(config, &unread)], CONFLICT),
        (
            "only certified present",
            SPEC,
            &[(config, &rival_first)],
            FORMAT,
        ),
        ("explicit .ts", SPEC, &[(config, &explicit), rival], FORMAT),
    ]);
}

#[test]
fn entry_requires_extension_names_to_hold_plain_lists() {
    let config = "apps/lib/esbuild.config.cjs";
    let check_case = |head: &str, field: &str, suffix: &str, rival: bool, want: &str| {
        let script = format!(
            "const path = require('node:path'); {head}\nmodule.exports = {{ {field} alias: {{ '@acme/ui/format': path.resolve(__dirname, '../../packages/ui/format{suffix}') }} }};"
        );
        let mut files = vec![(config, script.as_str())];
        if rival {
            files.push((
                "packages/ui/format.test.ts",
                "export function f() { return 2; }",
            ));
        }
        let label = if field.is_empty() { head } else { field };
        check(&[(label, SPEC, &files, want)]);
    };
    let getter = "get resolveExtensions() { return ['.test.ts', '.ts'] },";
    let template = "[`resolveExtensions`]: ['.test.ts', '.ts'],";
    for field in [getter, template] {
        check_case("", field, "", true, CONFLICT);
    }
    for field in [
        "resolveExtensions() { return ['.ts'] },",
        "['resolveExtensions']: ['.ts'],",
        "resolveExtensions: [`.ts`],",
        "resolveExtensions: [, '.ts'],",
    ] {
        check_case("", field, "", false, CONFLICT);
    }
    for (head, field) in [
        ("const resolveExtensions = ['.ts'];", "resolveExtensions,"),
        ("function read({ resolveExtensions: list }) {}", ""),
        (
            "console.log('resolveExtensions');",
            "resolveExtensions: ['.ts'],",
        ),
        (
            "const config = {}; config['resolveExtensions'] = ['.ts'];",
            "",
        ),
    ] {
        check_case(head, field, "", false, CONFLICT);
    }
    check_case(
        "// resolveExtensions",
        "'resolveExtensions': ['.ts'],",
        "",
        false,
        FORMAT,
    );
    check_case(
        "const config = {}; config.resolveExtensions = ['.ts',];",
        "",
        "",
        false,
        FORMAT,
    );
    check_case("", getter, ".ts", true, FORMAT);

    let jest = "apps/lib/jest.config.json";
    let json = |list: &str| {
        format!(
            r#"{{"moduleFileExtensions":{list},"moduleNameMapper":{{"^@acme/ui/format$":"<rootDir>/../../packages/ui/format"}}}}"#
        )
    };
    let plain = json(r#"["ts"]"#);
    let mixed = json(r#"["ts",null]"#);
    let scalar = json(r#""ts""#);
    check(&[
        ("JSON plain list", SPEC, &[(jest, &plain)], FORMAT),
        ("JSON mixed list", SPEC, &[(jest, &mixed)], CONFLICT),
        ("JSON scalar", SPEC, &[(jest, &scalar)], CONFLICT),
    ]);
}

#[test]
fn entry_refuses_a_named_unread_table_value_elsewhere() {
    let jest =
        "module.exports = { moduleNameMapper: { '^@acme/ui/format$': require('./helper') } };";
    let vite = "export default { resolve: { alias: { '@acme/ui/format': '/src/mock' } } };";
    let computed = "export default { resolve: { alias: { [['@acme', 'ui', 'format'].join('/')]: '/src/mock' } } };";
    check(&[
        (
            "unread Jest replacement",
            SPEC,
            &[
                ("apps/lib/jest.config.js", jest),
                (
                    "apps/lib/helper.js",
                    "module.exports = '<rootDir>/mock.ts';",
                ),
                ("apps/lib/mock.ts", F),
            ],
            CONFLICT,
        ),
        (
            "unread Vite replacement",
            SPEC,
            &[("apps/lib/vite.config.ts", vite)],
            CONFLICT,
        ),
        (
            "computed key",
            SPEC,
            &[("apps/web/vite.config.ts", computed)],
            FORMAT,
        ),
        (
            "unrelated unread replacement",
            SPEC,
            &[(
                "apps/lib/jest.config.js",
                &jest.replace("ui/format", "ui/other"),
            )],
            FORMAT,
        ),
        (
            "table without a known key",
            SPEC,
            &[("apps/lib/vite.config.ts", "export default {{{\n")],
            FORMAT,
        ),
    ]);
}

/// Certificate P comes first: where the name does not lead to one linked directory, no entry
/// is asked.
#[test]
fn a_name_that_is_not_linked_has_no_target() {
    let root = |more: &str| {
        format!(r#"{{"name":"root","private":true,"workspaces":["packages/*","apps/*"]{more}}}"#)
    };
    let overrides = root(r#","overrides":{"@acme/ui":"3.0.0"}"#);
    check(&[
        (
            "two packages of one name",
            SPEC,
            &[("examples/ui/package.json", r#"{"name":"@acme/ui"}"#)],
            "pkg_name_duplicate",
        ),
        (
            "a registry version",
            SPEC,
            &[(
                WEB,
                r#"{"name":"web","dependencies":{"@acme/ui":"^2.0.0"}}"#,
            )],
            "pkg_declared_elsewhere",
        ),
        (
            "an override",
            SPEC,
            &[
                ("package.json", &overrides),
                (
                    WEB,
                    r#"{"name":"web","dependencies":{"@acme/ui":"^1.0.0"}}"#,
                ),
            ],
            "pkg_declared_elsewhere",
        ),
        (
            "no member",
            SPEC,
            &[("package.json", r#"{"name":"root","workspaces":["apps/*"]}"#)],
            "pkg_not_member",
        ),
    ]);
}
