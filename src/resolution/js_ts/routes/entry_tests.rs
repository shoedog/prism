//! Certificate E (`routes/entry.rs`): an exact `exports` key of a workspace package. One tree
//! per form that is read and per danger that refuses, each through the loader, the route table
//! and the call edge.
use super::alias_tests::{checkout, exact, graph};
use crate::call_graph::CallGraph;
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeMap;

const MAIN: &str = "apps/web/src/main.ts";
const SPEC: &str = "@acme/ui/format";
const FORMAT: &str = "packages/ui/format.ts";
const TSX: &str = "packages/ui/format.tsx";
const INDEX: &str = "packages/ui/format/index.ts";
const INDEX_TSX: &str = "packages/ui/format/index.tsx";
const SRC: &str = "packages/ui/src/fmt.ts";
const PKG: &str = "packages/ui/package.json";
const WEB: &str = "apps/web/package.json";
const F: &str = "export function f() { return 1; }\n";
const AMBIGUOUS: &str = "entry_ambiguous";
const CONFLICT: &str = "entry_conflict";
const NO_SOURCE: &str = "entry_no_source";
const UNCERTIFIED: &str = "entry_uncertified";

type Change<'a> = (&'a str, &'a str);
type Row<'a> = (&'a str, &'a str, &'a [Change<'a>], &'a str);

/// The manifest of `@acme/ui` with `exports` written as `value`.
fn exports(value: &str) -> String {
    format!(r#"{{"name":"@acme/ui","version":"1.0.0","exports":{value}}}"#)
}

/// The manifest whose one key `./format` names `path`.
fn key(path: &str) -> String {
    exports(&format!(r#"{{"./format":"{path}"}}"#))
}

/// An npm workspace whose `apps/web` imports `f` from `SPEC` and declares nothing.
fn base() -> BTreeMap<String, String> {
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
fn tree(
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
fn answer(cg: &CallGraph, importer: &str, spec: &str) -> String {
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
    let cg = graph(&root);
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
        let target: Vec<String> = Some(format!("{file}#f"))
            .filter(|_| file.contains(".ts"))
            .into_iter()
            .collect();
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

/// The Exact targets of the calls of `callee` in `importer`, for the base tree with `change`.
fn targets(importer: &str, main: &str, change: &[Change<'_>], callee: &str) -> Vec<String> {
    let mut files = base();
    files.remove(MAIN);
    files.insert(importer.into(), main.into());
    let (_d, root) = tree(files, change);
    let sites = exact(&graph(&root), importer, callee);
    assert!(!sites.is_empty(), "no call `{callee}` in {importer}");
    sites.into_iter().flat_map(|(_, to)| to).collect()
}

#[test]
fn every_form_of_use_reaches_the_declaration() {
    let call =
        |import: &str, name: &str| format!("{import}\nexport function run() {{ {name}(); }}\n");
    let named = call(&format!("import {{ f }} from '{SPEC}';"), "f");
    let renamed = call(&format!("import {{ f as g }} from '{SPEC}';"), "g");
    let default = call(&format!("import h from '{SPEC}';"), "h");
    let own = "export default function h() { return 1; }\n";
    assert_eq!(targets(MAIN, &named, &[], "f"), [format!("{FORMAT}#f")]);
    assert_eq!(targets(MAIN, &renamed, &[], "g"), [format!("{FORMAT}#f")]);
    assert_eq!(
        targets(MAIN, &default, &[(FORMAT, own)], "h"),
        [format!("{FORMAT}#h")]
    );

    let view = "apps/web/src/view.tsx";
    let jsx = "import { Button } from '@acme/ui/format';\nexport function View() { return <Button />; }\n";
    let pkg = key("./format.tsx");
    let button = "export function Button() { return <b />; }\n";
    let change = [(PKG, pkg.as_str()), (FORMAT, ""), (TSX, button)];
    assert_eq!(
        targets(view, jsx, &change, "Button"),
        [format!("{TSX}#Button")]
    );

    // Re-exports behind the entry.
    let (a, b) = ("packages/ui/a.ts", "packages/ui/b.ts");
    let one = "export { f } from './a';\n";
    assert_eq!(
        targets(MAIN, &named, &[(FORMAT, one), (a, F)], "f"),
        [format!("{a}#f")]
    );
    let star = "export * from './a';\n";
    let two = [(FORMAT, star), (a, "export { f } from './b';\n"), (b, F)];
    assert_eq!(targets(MAIN, &named, &two, "f"), [format!("{b}#f")]);
    // Two stars export the name: the module exports neither.
    let twice = "export * from './a';\nexport * from './b';\n";
    let conflict = [(FORMAT, twice), (a, F), (b, F)];
    assert_eq!(targets(MAIN, &named, &conflict, "f"), [String::new(); 0]);
    // A hop through a package name is not followed.
    let through = "export { f } from '@acme/ui/other';\n";
    let change = [(FORMAT, through), ("packages/ui/other.ts", F)];
    assert_eq!(targets(MAIN, &named, &change, "f"), [String::new(); 0]);
}

/// Every target of `super.f()` in `app/main.ts`, as `file:line` with `!` if certain, and the
/// route of the `ui/format` import of `importer`.
fn super_targets(change: &[Change<'_>], importer: &str) -> (String, Vec<String>) {
    let extends = "import { C } from \"ui/format\";\nexport class D extends C { run() { return super.f() } }\n";
    let ui = r#"{"name":"ui","version":"1.0.0","exports":{"./format":"./format.ts"}}"#;
    let files = [
        (
            "package.json",
            r#"{"name":"r","private":true,"workspaces":["ui","app"]}"#,
        ),
        ("package-lock.json", r#"{"lockfileVersion":3}"#),
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#,
        ),
        ("app/package.json", r#"{"name":"app"}"#),
        ("app/main.ts", extends),
        ("ui/package.json", ui),
        ("ui/format.ts", "export { C } from \"./impl\";\n"),
        ("ui/impl.ts", "export class C { f() { return 1 } }\n"),
        ("ui/impl.js", "export class C { f() { return 2 } }\n"),
    ];
    let files = files
        .iter()
        .map(|(p, t)| (p.to_string(), t.to_string()))
        .collect();
    let (_d, root) = tree(files, change);
    let cg = graph(&root);
    let mut out = Vec::new();
    for site in cg.calls.values().flatten() {
        if site.caller.file == "app/main.ts" && site.callee_name == "f" {
            for callee in cg.resolve_call_site_full(site).resolved {
                let exact = callee.confidence == ResolutionConfidence::Exact;
                let target = callee.target;
                let mark = if exact { "!" } else { "" };
                out.push(format!("{}:{}{mark}", target.file, target.start_line));
            }
        }
    }
    out.sort();
    (answer(&cg, importer, "ui/format"), out)
}

/// The walk from `super.m()` follows a relative hop on its own, to the first indexed file. A
/// package row stays out of it.
#[test]
fn package_super_ambiguous_hop_keeps_base_candidates() {
    let entry = "ui/format.ts".to_owned();
    let both = vec!["ui/impl.js:1".to_owned(), "ui/impl.ts:1".to_owned()];
    assert_eq!(
        super_targets(&[], "app/main.ts"),
        (entry.clone(), both.clone())
    );
    // The same with one source.
    let one = vec!["ui/impl.ts:1".to_owned()];
    assert_eq!(
        super_targets(&[("ui/impl.js", "")], "app/main.ts"),
        (entry.clone(), one.clone())
    );
    // The package row one hop down the walk: a relative barrel imports the class.
    let barrel: &[Change<'_>] = &[
        (
            "app/main.ts",
            "import { C } from \"./barrel\";\nexport class D extends C { run() { return super.f() } }\n",
        ),
        (
            "app/barrel.ts",
            "import { C } from \"ui/format\";\nexport { C };\n",
        ),
    ];
    assert_eq!(super_targets(barrel, "app/barrel.ts"), (entry, both));
    // Control: a certified alias keeps the walk it has.
    let paths = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"ui/format":["./ui/format.ts"]}}}"#;
    let alias = [("tsconfig.json", paths), ("ui/impl.js", "")];
    assert_eq!(
        super_targets(&alias, "app/main.ts"),
        (
            "alias:ui/format.ts".to_owned(),
            vec!["ui/impl.ts:1!".to_owned()]
        )
    );
}
