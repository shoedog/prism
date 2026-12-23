//! Rows for the route table: fixture trees W14, W15, W16, W16b, W27, W28 of the js-modules
//! design (`fixtures/ROWS.md`, class only), rule F rows, and the certificates P and N.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

type Files<'a> = &'a [(&'a str, &'a str)];

pub(super) fn tree(files: Files<'_>) -> tempfile::TempDir {
    let d = tempfile::TempDir::new().unwrap();
    for (path, text) in files {
        let full = d.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    d
}

pub(super) fn route_in(d: &tempfile::TempDir, importer: &str, spec: &str) -> JsModuleRoute {
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref().unwrap();
    let indexed = repo.files.keys().cloned().collect();
    JsModuleRouter::new(&inputs.js_paths_snapshot, &indexed)
        .with_ambient(ambient_names(&repo.files))
        .js_module_route(importer, spec)
}

pub(super) fn route(files: Files<'_>, importer: &str, spec: &str) -> JsModuleRoute {
    route_in(&tree(files), importer, spec)
}

fn file(f: &str) -> JsModuleRoute {
    JsModuleRoute::File {
        file: f.into(),
        proof: RouteProof::Relative,
    }
}
pub(super) fn unknown(reason: UnknownReason) -> JsModuleRoute {
    JsModuleRoute::Unknown { reason }
}
pub(super) fn package(dir: &str) -> JsModuleRoute {
    JsModuleRoute::InRepoPackage {
        dir: dir.into(),
        reason: PackageReason::EntryUncertified,
    }
}
pub(super) fn external(kind: ExternalKind) -> JsModuleRoute {
    JsModuleRoute::External { kind }
}

const MAIN: (&str, &str) = (
    "apps/web/src/main.ts",
    "import { f } from '@acme/ui'; export function main() { return f(1); }",
);
const UI_SRC: (&str, &str) = (
    "packages/ui/src/index.ts",
    "export function f(x: number) { return 'packages/ui/src/index.ts'; }",
);
const UI_PKG: (&str, &str) = (
    "packages/ui/package.json",
    r#"{"name":"@acme/ui","exports":{".":"./src/index.ts"}}"#,
);
const ROOT_WS: (&str, &str) = (
    "package.json",
    r#"{"name":"root","private":true,"workspaces":["packages/*","apps/*"]}"#,
);
const WEB_DECLARES: (&str, &str) = (
    "apps/web/package.json",
    r#"{"name":"web","dependencies":{"@acme/ui":"workspace:*"}}"#,
);

// W14: two in-repo package.json files carry the name: identity is not unique.
#[test]
fn w14_duplicate_package_name_is_refused() {
    let files = [
        WEB_DECLARES,
        MAIN,
        (
            "examples/template/package.json",
            r#"{"name":"@acme/ui","exports":{".":"./src/index.ts"}}"#,
        ),
        (
            "examples/template/src/index.ts",
            "export function f(x: number) { return 1; }",
        ),
        ROOT_WS,
        UI_PKG,
        UI_SRC,
    ];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgNameDuplicate)
    );
}

// W15: the only package of that name sits in a directory no workspace glob matches (and
// in `vendor/`, a directory the indexing walk skips: the inventory still reads it).
#[test]
fn w15_non_member_package_is_refused() {
    let files = [
        WEB_DECLARES,
        MAIN,
        (
            "package.json",
            r#"{"name":"root","private":true,"workspaces":["apps/*"]}"#,
        ),
        (
            "vendor/ui/package.json",
            r#"{"name":"@acme/ui","exports":{".":"./src/index.ts"}}"#,
        ),
        (
            "vendor/ui/src/index.ts",
            "export function f(x: number) { return 1; }",
        ),
    ];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgNotMember)
    );
}

/// The link table reads the package manager: an npm lock file beside the root manifest.
pub(super) const NPM_LOCK: (&str, &str) = ("package-lock.json", "{}");

// W16: the importer does not declare the member; npm/yarn hoist every member.
#[test]
fn w16_undeclared_member_under_npm_hoisting_is_in_repo_package() {
    let files = [
        ("apps/web/package.json", r#"{"name":"web"}"#),
        MAIN,
        ROOT_WS,
        NPM_LOCK,
        UI_PKG,
        UI_SRC,
    ];
    assert_eq!(route(&files, MAIN.0, "@acme/ui"), package("packages/ui"));
}

// W16b: the importer pins a range the member's version does not satisfy.
#[test]
fn w16b_declared_elsewhere_is_refused() {
    let files = [
        (
            "apps/web/package.json",
            r#"{"name":"web","dependencies":{"@acme/ui":"^1.0.0"}}"#,
        ),
        MAIN,
        ROOT_WS,
        (
            "packages/ui/package.json",
            r#"{"name":"@acme/ui","version":"2.0.0","exports":{".":"./src/index.ts"}}"#,
        ),
        UI_SRC,
    ];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgDeclaredElsewhere)
    );
}

// W27: an npm package declared with a registry range, not in the repository, whose last
// segment equals an in-repo stem.
#[test]
fn w27_declared_npm_package_is_external() {
    let files = [
        (
            "apps/web/package.json",
            r#"{"name":"web","dependencies":{"some-lib":"^1.0.0"}}"#,
        ),
        (
            "apps/web/src/main.ts",
            "import { parse } from 'some-lib/utils'; export function main(x: string) { return parse(x); }",
        ),
        ("apps/web/src/utils.ts", "export function parse(s: string) { return s; }"),
        ROOT_WS,
        ("packages/ui/package.json", r#"{"name":"@acme/ui"}"#),
        UI_SRC,
    ];
    assert_eq!(
        route(&files, "apps/web/src/main.ts", "some-lib/utils"),
        external(ExternalKind::Dependency)
    );
}

const PNPM_ROOT: (&str, &str) = ("package.json", r#"{"name":"root","private":true}"#);
const PNPM_WS: (&str, &str) = (
    "pnpm-workspace.yaml",
    "packages:\n  - 'packages/*'\n  - 'apps/*'\n",
);

// W28: the workspace is declared by pnpm-workspace.yaml.
#[test]
fn w28_pnpm_workspace_member_is_in_repo_package() {
    let files = [WEB_DECLARES, MAIN, PNPM_ROOT, UI_PKG, UI_SRC, PNPM_WS];
    assert_eq!(route(&files, MAIN.0, "@acme/ui"), package("packages/ui"));
}

#[test]
fn pnpm_undeclared_member_is_refused() {
    let files = [
        ("apps/web/package.json", r#"{"name":"web"}"#),
        MAIN,
        PNPM_ROOT,
        UI_PKG,
        UI_SRC,
        PNPM_WS,
    ];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgUndeclaredPnpm)
    );
}

#[test]
fn member_version_and_self_reference_link() {
    let files = [
        (
            "apps/web/package.json",
            r#"{"name":"web","dependencies":{"@acme/ui":"^2.0.0"}}"#,
        ),
        MAIN,
        PNPM_ROOT,
        (
            "packages/ui/package.json",
            r#"{"name":"@acme/ui","version":"2.0.0","exports":{".":"./src/index.ts"}}"#,
        ),
        UI_SRC,
        (
            "packages/ui/src/self.ts",
            "import { f } from '@acme/ui'; f(1);",
        ),
        // pnpm links a range to a member only with this setting.
        (
            "pnpm-workspace.yaml",
            "packages:\n  - 'packages/*'\n  - 'apps/*'\nlinkWorkspacePackages: true\n",
        ),
    ];
    let d = tree(&files);
    assert_eq!(route_in(&d, MAIN.0, "@acme/ui"), package("packages/ui"));
    assert_eq!(
        route_in(&d, "packages/ui/src/self.ts", "@acme/ui/sub"),
        package("packages/ui")
    );
}

#[test]
fn unsupported_workspace_glob_is_refused() {
    let files = [
        WEB_DECLARES,
        MAIN,
        (
            "package.json",
            r#"{"name":"root","workspaces":["packages/{ui,lib}","apps/*"]}"#,
        ),
        UI_PKG,
        UI_SRC,
    ];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::ManifestGlobUnsupported)
    );
}

#[test]
fn types_declaration_proves_an_external_dependency() {
    let files = [
        (
            "package.json",
            r#"{"name":"app","devDependencies":{"@types/lodash":"^4.0.0","@types/scope__lib":"1.0.0"}}"#,
        ),
        ("src/a.ts", "import x from 'lodash';"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/a.ts", "lodash"),
        external(ExternalKind::Dependency)
    );
    assert_eq!(
        route_in(&d, "src/a.ts", "@scope/lib/deep"),
        external(ExternalKind::Dependency)
    );
    assert_eq!(
        route_in(&d, "src/a.ts", "left-pad"),
        unknown(UnknownReason::Undeclared)
    );
}

#[test]
fn non_registry_declaration_and_other_specifiers() {
    let files = [
        (
            "package.json",
            r#"{"name":"app","dependencies":{"local-thing":"file:../elsewhere"}}"#,
        ),
        ("src/a.ts", "import x from 'local-thing';"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/a.ts", "local-thing"),
        unknown(UnknownReason::DependencyNotRegistry)
    );
    assert_eq!(
        route_in(&d, "src/a.ts", "virtual:pwa-register"),
        unknown(UnknownReason::SpecifierOther)
    );
    assert_eq!(
        route_in(&d, "src/a.ts", "#internal/x"),
        unknown(UnknownReason::PackageImports)
    );
}

#[test]
fn node_builtins_are_external() {
    let files = [("src/a.ts", "import fs from 'fs';")];
    let d = tree(&files);
    for spec in ["fs", "node:fs", "fs/promises", "node:test", "path"] {
        assert_eq!(
            route_in(&d, "src/a.ts", spec),
            external(ExternalKind::Builtin),
            "{spec}"
        );
    }
    // `test` is a builtin only with the `node:` prefix.
    assert_eq!(
        route_in(&d, "src/a.ts", "test"),
        unknown(UnknownReason::Undeclared)
    );
}

// P-builtin (review fold 2026-12-19): Node answers the builtin, tsc the member.
#[test]
fn an_in_repo_package_named_like_a_builtin_is_a_collision() {
    let files = [
        (
            "package.json",
            r#"{"name":"root","workspaces":["packages/*"]}"#,
        ),
        ("packages/events/package.json", r#"{"name":"events"}"#),
        ("packages/events/index.ts", "export const e = 1;"),
        ("src/a.ts", "import e from 'events';"),
    ];
    assert_eq!(
        route(&files, "src/a.ts", "events"),
        unknown(UnknownReason::BuiltinCollision)
    );
    assert_eq!(
        route(&files, "src/a.ts", "node:events"),
        external(ExternalKind::Builtin)
    );
}

#[test]
fn an_alias_of_a_declared_dependency_is_refused() {
    let files = [
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@app/*":["src/*"]}}}"#,
        ),
        (
            "package.json",
            r#"{"name":"app","dependencies":{"@app/x":"^1"}}"#,
        ),
        ("src/a.ts", "import { x } from '@app/x';"),
        ("src/x.ts", "export const x = 1;"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/a.ts", "@app/x"),
        unknown(UnknownReason::AliasDeclaredDependency)
    );
}

#[test]
fn an_alias_in_an_extended_config_with_another_name_is_seen() {
    let files = [
        ("tsconfig.json", r#"{"extends":"./configs/base.json"}"#),
        (
            "configs/base.json",
            r#"{"compilerOptions":{"baseUrl":"..","paths":{"~/*":["src/*"]}}}"#,
        ),
        ("package.json", r#"{"name":"app"}"#),
        ("src/a.ts", "import { x } from '~/x';"),
        ("src/x.ts", "export const x = 1;"),
    ];
    assert_eq!(
        route(&files, "src/a.ts", "~/x"),
        JsModuleRoute::File {
            file: "src/x.ts".into(),
            proof: RouteProof::Alias
        }
    );
}

// Rule F rows.
#[test]
fn rule_f_a_file_wins_over_a_directory() {
    let files = [
        ("src/main.ts", "import { B } from './button';"),
        ("src/button.tsx", "export const B = 1;"),
        ("src/button/index.ts", "export const B = 2;"),
    ];
    assert_eq!(
        route(&files, "src/main.ts", "./button"),
        file("src/button.tsx")
    );
}

#[test]
fn rule_f_two_file_candidates_are_refused() {
    let files = [
        ("src/main.ts", "import { u } from './util';"),
        ("src/util.ts", "export const u = 1;"),
        ("src/util.js", "export const u = 2;"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/main.ts", "./util"),
        unknown(UnknownReason::RouteAmbiguous)
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "./util.js"),
        unknown(UnknownReason::RouteAmbiguous)
    );
}

#[test]
fn rule_f_emitted_name_substitution_and_index() {
    let files = [
        ("src/main.ts", "import { u } from './util.js';"),
        ("src/util.ts", "export const u = 1;"),
        ("src/lib/index.ts", "export const l = 1;"),
        ("src/c.mjs", "export const c = 1;"),
        ("src/d.mts", "export const d = 1;"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/main.ts", "./util.js"),
        file("src/util.ts")
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "./lib"),
        file("src/lib/index.ts")
    );
    assert_eq!(route_in(&d, "src/main.ts", "./c.mjs"), file("src/c.mjs"));
    // Rule F names only indexed files, and prism does not index `.mts`/`.cts`.
    assert_eq!(
        route_in(&d, "src/main.ts", "./d.mjs"),
        unknown(UnknownReason::NoFile)
    );
    assert_eq!(
        route_in(&d, "src/lib/index.ts", ".."),
        unknown(UnknownReason::NoFile)
    );
}

#[test]
fn rule_f_a_lone_declaration_file_is_refused() {
    let files = [
        ("src/main.ts", "import { T } from './types';"),
        ("src/types.d.ts", "export declare const T: number;"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/main.ts", "./types"),
        unknown(UnknownReason::DeclarationOnly)
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "./types.d.ts"),
        unknown(UnknownReason::DeclarationOnly)
    );
}

#[test]
fn rule_f_missing_outside_and_package_directory() {
    let files = [
        ("src/main.ts", "import { p } from './pkg';"),
        ("src/pkg/package.json", r#"{"main":"index.ts"}"#),
        ("src/pkg/index.ts", "export const p = 1;"),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, "src/main.ts", "./missing"),
        unknown(UnknownReason::NoFile)
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "../../x"),
        unknown(UnknownReason::OutsideRoot)
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "./pkg"),
        unknown(UnknownReason::DirectoryPackage)
    );
}

// The inventory joins the snapshot topology for a JS repository only.
pub(super) fn topology(d: &tempfile::TempDir) -> BTreeMap<String, String> {
    crate::repo_loader::load_repo(d.path())
        .unwrap()
        .scope_graph_inputs
        .unwrap()
        .manifest_hashes
}

#[test]
fn package_json_and_workspace_manifest_bytes_join_the_topology() {
    let files = [WEB_DECLARES, MAIN, PNPM_ROOT, UI_PKG, UI_SRC, PNPM_WS];
    let d = tree(&files);
    let before = topology(&d);
    assert!(before.contains_key("js_paths_module_routes"), "{before:?}");
    std::fs::write(
        d.path().join("pnpm-workspace.yaml"),
        "packages:\n  - 'apps/*'\n",
    )
    .unwrap();
    let after_manifest = topology(&d);
    assert_ne!(before, after_manifest);
    std::fs::write(
        d.path().join("packages/ui/package.json"),
        r#"{"name":"@acme/ui2"}"#,
    )
    .unwrap();
    assert_ne!(after_manifest, topology(&d));
    // A package.json in a directory the indexing walk skips counts too.
    std::fs::create_dir_all(d.path().join("vendor/x")).unwrap();
    let before_vendor = topology(&d);
    std::fs::write(d.path().join("vendor/x/package.json"), r#"{"name":"x"}"#).unwrap();
    assert_ne!(before_vendor, topology(&d));
}

#[test]
fn a_repository_without_js_sources_keeps_its_topology() {
    let files = [
        (
            "package.json",
            r#"{"name":"tools","devDependencies":{"x":"1"}}"#,
        ),
        ("main.go", "package main\nfunc main() {}\n"),
    ];
    let d = tree(&files);
    assert!(!topology(&d).keys().any(|k| k.starts_with("js_paths")));
}

pub(super) fn stats(d: &tempfile::TempDir) -> serde_json::Value {
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let cg = crate::call_graph::CallGraph::build_with_scope_graph_inputs(
        &repo.files,
        repo.scope_graph_inputs.as_ref(),
    );
    crate::navigation::queries::call_stats(&cg)
}

#[test]
fn call_stats_counts_routes_per_import_binding() {
    let files = [
        ("apps/web/package.json", r#"{"name":"web","dependencies":{"some-lib":"^1"}}"#),
        (
            "apps/web/src/main.ts",
            "import { f, g as h } from '@acme/ui';\nimport * as fs from 'node:fs';\nimport type { T } from 'some-lib';\nimport { u } from './util';\nimport { v } from 'nowhere';\nexport function main() { return f(1) + h(2) + u + v; }",
        ),
        ("apps/web/src/util.ts", "export const u = 1;"),
        ROOT_WS,
        NPM_LOCK,
        UI_PKG,
        UI_SRC,
    ];
    let s = stats(&tree(&files));
    let r = &s["js_module_routes"];
    assert_eq!(r["bindings"], 5, "{r:#}");
    assert_eq!(r["type_only_bindings"], 1, "{r:#}");
    assert_eq!(r["class"]["in_repo_package"], 2, "{r:#}");
    assert_eq!(r["class"]["file"], 1, "{r:#}");
    assert_eq!(r["class"]["external"], 2, "{r:#}");
    assert_eq!(r["class"]["unknown"], 1, "{r:#}");
    assert_eq!(r["proof"]["relative"], 1, "{r:#}");
    assert_eq!(r["external"]["builtin"], 1, "{r:#}");
    assert_eq!(r["external"]["dependency"], 1, "{r:#}");
    assert_eq!(r["unknown"]["undeclared"], 1, "{r:#}");
    assert_eq!(r["in_repo_package"]["entry_uncertified"], 2, "{r:#}");
    assert_eq!(r["link"]["hoisted"], 2, "{r:#}");
    assert_eq!(r["link_manager"]["npm"], 2, "{r:#}");
    assert_eq!(r["bundler_computed_alias"], 0, "{r:#}");
    assert_eq!(r["spec_class"]["workspace"], 2, "{r:#}");
    assert_eq!(r["spec_class"]["builtin"], 1, "{r:#}");
    assert_eq!(r["spec_class"]["relative"], 1, "{r:#}");
    assert_eq!(r["spec_class"]["npm"], 2, "{r:#}");
}

#[test]
fn call_stats_of_a_repository_without_js_imports_has_no_route_key() {
    let files = [(
        "main.go",
        "package main\nfunc main() { helper() }\nfunc helper() {}\n",
    )];
    let s = stats(&tree(&files));
    assert!(s.get("js_module_routes").is_none());
}

#[test]
fn the_call_graph_keeps_the_route_of_each_import() {
    let files = [WEB_DECLARES, MAIN, PNPM_ROOT, UI_PKG, UI_SRC, PNPM_WS];
    let d = tree(&files);
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let cg = crate::call_graph::CallGraph::build_with_scope_graph_inputs(
        &repo.files,
        repo.scope_graph_inputs.as_ref(),
    );
    assert_eq!(
        cg.js_module_route(MAIN.0, "@acme/ui"),
        Some(&package("packages/ui"))
    );
    assert_eq!(cg.js_module_route(MAIN.0, "./nothing-imported"), None);
}

#[test]
fn pnpm_workspace_reader_shapes() {
    use super::manifest::pnpm_packages;
    let ok = |t: &str| pnpm_packages(t.as_bytes()).unwrap();
    assert_eq!(
        ok("packages:\n  - 'packages/*'\n  - \"apps/*\" # apps\n  - '!**/test/**'\ncatalog:\n  react: ^18\n"),
        Some(vec!["packages/*".into(), "apps/*".into(), "!**/test/**".into()])
    );
    assert_eq!(
        ok("packages: [a/*, 'b']\n"),
        Some(vec!["a/*".into(), "b".into()])
    );
    assert_eq!(
        ok("packages:\n- a\n- b\n"),
        Some(vec!["a".into(), "b".into()])
    );
    assert_eq!(ok("catalog:\n  x: 1\n"), None);
    assert!(pnpm_packages(b"packages: &p\n  - a\n").is_err());
    assert!(pnpm_packages(b"packages:\n  - *alias\n").is_err());
    assert!(pnpm_packages(b"packages:\n  nested: a\n").is_err());
}

#[test]
fn workspace_glob_matching() {
    use super::manifest::glob_matches;
    assert_eq!(glob_matches("packages/*", "packages/ui"), Ok(true));
    assert_eq!(glob_matches("packages/*", "packages/ui/sub"), Ok(false));
    assert_eq!(
        glob_matches("./packages/plugin-*/", "packages/plugin-a"),
        Ok(true)
    );
    assert_eq!(
        glob_matches("packages/plugin-*", "packages/other"),
        Ok(false)
    );
    assert_eq!(glob_matches("src/plugins/**", "src/plugins/a/b"), Ok(true));
    assert_eq!(glob_matches("**/pkg", "pkg"), Ok(true));
    assert_eq!(glob_matches("excalidraw-app", "excalidraw-app"), Ok(true));
    assert!(glob_matches("packages/?", "packages/a").is_err());
    assert!(glob_matches("packages/{a,b}", "packages/a").is_err());
    assert!(glob_matches("../x/*", "x/a").is_err());
    assert!(glob_matches("a/**b", "a/b").is_err());
}

#[test]
fn package_name_syntax() {
    use super::external::{npm_specifier, package_name};
    assert_eq!(package_name("@acme/ui/a/b"), Some(("@acme/ui", "a/b")));
    assert_eq!(package_name("@acme/ui"), Some(("@acme/ui", "")));
    assert_eq!(package_name("lodash/fp"), Some(("lodash", "fp")));
    assert_eq!(package_name("@acme"), None);
    assert_eq!(package_name("@/x"), None);
    assert!(npm_specifier("~/x"));
    assert!(!npm_specifier("virtual:x"));
    assert!(!npm_specifier("raw-loader!./x"));
}

#[test]
fn a_negated_workspace_glob_excludes_a_member() {
    let files = [
        WEB_DECLARES,
        MAIN,
        (
            "package.json",
            r#"{"name":"root","workspaces":{"packages":["packages/*","apps/*","!packages/ui"]}}"#,
        ),
        UI_PKG,
        UI_SRC,
    ];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgNotMember)
    );
}

#[test]
fn a_path_link_must_name_the_member_directory() {
    let base = [MAIN, ROOT_WS, NPM_LOCK, UI_PKG, UI_SRC];
    let mut good = base.to_vec();
    good.push((
        "apps/web/package.json",
        r#"{"name":"web","dependencies":{"@acme/ui":"file:../../packages/ui"}}"#,
    ));
    assert_eq!(route(&good, MAIN.0, "@acme/ui"), package("packages/ui"));
    let mut bad = base.to_vec();
    bad.push((
        "apps/web/package.json",
        r#"{"name":"web","dependencies":{"@acme/ui":"link:../ui-legacy"}}"#,
    ));
    assert_eq!(
        route(&bad, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgDeclaredElsewhere)
    );
}

#[test]
fn an_unreadable_input_refuses_certificates_p_and_n() {
    let big = format!(
        r#"{{"name":"big","description":"{}"}}"#,
        "x".repeat(300_000)
    );
    let files = [
        WEB_DECLARES,
        MAIN,
        ROOT_WS,
        UI_PKG,
        UI_SRC,
        ("packages/big/package.json", big.as_str()),
    ];
    let d = tree(&files);
    assert_eq!(
        route_in(&d, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::InventoryIncomplete)
    );
    assert_eq!(
        route_in(&d, MAIN.0, "fs"),
        unknown(UnknownReason::InventoryIncomplete)
    );
    assert_eq!(
        route_in(&d, MAIN.0, "node:fs"),
        external(ExternalKind::Builtin)
    );
    // A config on the chain that is not JSON refuses every package route.
    let files = [
        ("tsconfig.json", "{ broken"),
        (
            "package.json",
            r#"{"name":"app","dependencies":{"x":"^1"}}"#,
        ),
        ("src/a.ts", "import y from 'x';"),
    ];
    assert_eq!(
        route(&files, "src/a.ts", "x"),
        unknown(UnknownReason::AliasConfigUnread)
    );
}

#[test]
fn config_dir_and_base_url_claims() {
    let files = [
        (
            "configs/base.json",
            r#"{"compilerOptions":{"baseUrl":"${configDir}/src"}}"#,
        ),
        ("app/tsconfig.json", r#"{"extends":"../configs/base.json"}"#),
        (
            "app/package.json",
            r#"{"name":"app","dependencies":{"lib":"^1"}}"#,
        ),
        ("app/src/a.ts", "import x from 'lib';"),
        ("app/src/lib.ts", "export default 1;"),
        ("app/src/b.ts", "import y from 'other';"),
    ];
    let d = tree(&files);
    // `${configDir}` is the leaf config's directory: `app/src/lib.ts` is reached.
    assert_eq!(
        route_in(&d, "app/src/a.ts", "lib"),
        unknown(UnknownReason::AliasConfigUnread)
    );
    assert_eq!(
        route_in(&d, "app/src/b.ts", "other"),
        unknown(UnknownReason::Undeclared)
    );
}

// Review fold 2026-12-19 rows (fixtures/ROWS-TO-ADD.md), slice 0 classes only.

// F-file-dir-mixed: Node `require` reads `button/index.js`, tsc reads `button.tsx`.
#[test]
fn f_file_beside_a_directory_index_of_another_family_is_refused() {
    let files = [
        ("src/main.ts", "import { B } from './button';"),
        ("src/button.tsx", "export const B = 1;"),
        ("src/button/index.js", "export const B = 2;"),
    ];
    assert_eq!(
        route(&files, "src/main.ts", "./button"),
        unknown(UnknownReason::RouteAmbiguous)
    );
}

// F-file-dir-manifest: a nested manifest's `main` wins in Node and ES-format `node16`.
#[test]
fn f_file_beside_a_directory_with_a_manifest_is_refused() {
    let files = [
        ("src/main.ts", "import { s } from './sub';"),
        ("src/sub.ts", "export const s = 1;"),
        ("src/sub/package.json", r#"{"main":"./x.ts"}"#),
        ("src/sub/x.ts", "export const s = 2;"),
    ];
    assert_eq!(
        route(&files, "src/main.ts", "./sub"),
        unknown(UnknownReason::RouteAmbiguous)
    );
}

// F-file-dir-same (control) and F-dts-beside.
#[test]
fn f_same_family_file_wins_and_a_declaration_beside_does_not_compete() {
    let files = [
        ("src/main.ts", "import { s } from './sub';"),
        ("src/sub.ts", "export const s = 1;"),
        ("src/sub/index.ts", "export const s = 2;"),
        ("src/util.ts", "export const u = 1;"),
        ("src/util.d.ts", "export declare const u: number;"),
    ];
    let d = tree(&files);
    assert_eq!(route_in(&d, "src/main.ts", "./sub"), file("src/sub.ts"));
    assert_eq!(route_in(&d, "src/main.ts", "./util"), file("src/util.ts"));
}

// F-unindexed: a candidate that exists but is not indexed still competes.
#[test]
fn f_an_unindexed_candidate_competes() {
    let files = [
        ("src/main.ts", "import { u } from './util';"),
        ("src/util.ts", "export const u = 1;"),
        ("src/util.js", "export const u = 2;"),
    ];
    let d = tree(&files);
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref().unwrap();
    let indexed: BTreeSet<String> = repo
        .files
        .keys()
        .filter(|f| *f != "src/util.js")
        .cloned()
        .collect();
    let router = JsModuleRouter::new(&inputs.js_paths_snapshot, &indexed);
    assert_eq!(
        router.js_module_route("src/main.ts", "./util"),
        unknown(UnknownReason::RouteAmbiguous)
    );
    assert_eq!(
        router.js_module_route("src/main.ts", "./util.js"),
        unknown(UnknownReason::RouteAmbiguous)
    );
}

// N-classic: TypeScript Classic binds `src/util-lib.ts` (also from a deeper importer).
#[test]
fn n_a_classic_candidate_is_not_external() {
    let files = [
        (
            "package.json",
            r#"{"name":"app","dependencies":{"util-lib":"^1.0.0","fs-x":"^1"}}"#,
        ),
        ("src/main.ts", "import { u } from 'util-lib';"),
        ("src/deep/m.ts", "import { u } from 'util-lib';"),
        ("src/util-lib.ts", "export const u = 1;"),
        ("src/fs.ts", "export const f = 1;"),
    ];
    let d = tree(&files);
    for importer in ["src/main.ts", "src/deep/m.ts"] {
        assert_eq!(
            route_in(&d, importer, "util-lib"),
            unknown(UnknownReason::ClassicCandidate),
            "{importer}"
        );
    }
    // A bare builtin is not external beside a same-named file either; `node:` is.
    assert_eq!(
        route_in(&d, "src/main.ts", "fs"),
        unknown(UnknownReason::ClassicCandidate)
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "node:fs"),
        external(ExternalKind::Builtin)
    );
    assert_eq!(
        route_in(&d, "src/main.ts", "fs-x"),
        external(ExternalKind::Dependency)
    );
}

const W01_PKG: (&str, &str) = (
    "packages/ui/package.json",
    r#"{"name":"ui","exports":{".":"./src/index.ts"}}"#,
);
const W01_WEB: (&str, &str) = (
    "apps/web/package.json",
    r#"{"name":"web","dependencies":{"ui":"workspace:*"}}"#,
);
const W01_MAIN: (&str, &str) = (
    "apps/web/src/main.ts",
    "import { f } from 'ui'; export function main() { return f(); }",
);

fn w01(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![ROOT_WS, W01_PKG, UI_SRC, W01_WEB, W01_MAIN];
    v.extend_from_slice(extra);
    v
}

// P-alias-paths, P-alias-baseurl, P-alias-unreadable: a possible alias claim refuses
// the package route, and certificate A refuses the alias beside the package.
#[test]
fn p_a_possible_alias_claim_refuses_the_package_route() {
    let paths = w01(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"moduleResolution":"bundler","paths":{"ui":["./legacy/ui.ts"]}}}"#,
        ),
        ("legacy/ui.ts", "export function f() { return 1; }"),
    ]);
    let base_url = w01(&[
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":"shadow"}}"#,
        ),
        ("shadow/ui.ts", "export function f() { return 1; }"),
    ]);
    let unreadable = w01(&[("apps/web/tsconfig.json", r#"{"extends":"./missing.json"}"#)]);
    for (files, reason) in [
        (paths, UnknownReason::AliasPackageConflict),
        (base_url, UnknownReason::AliasBaseUrl),
        (unreadable, UnknownReason::AliasConfigUnread),
    ] {
        assert_eq!(
            route(&files, W01_MAIN.0, "ui"),
            unknown(reason),
            "{files:?}"
        );
    }
    assert_eq!(route(&w01(&[]), W01_MAIN.0, "ui"), package("packages/ui"));
}

// P-alias-external-parent: a base config outside the repository is assumed to claim
// nothing; the binding is counted under `alias_external_parent`.
#[test]
fn p_an_external_parent_config_is_counted_not_refused() {
    let files = w01(&[(
        "apps/web/tsconfig.json",
        r#"{"extends":"@tsconfig/node20/tsconfig.json"}"#,
    )]);
    let d = tree(&files);
    assert_eq!(route_in(&d, W01_MAIN.0, "ui"), package("packages/ui"));
    let r = &stats(&d)["js_module_routes"];
    assert_eq!(r["alias_external_parent"], 1, "{r:#}");
}

// P-ambient-exact and P-ambient-pattern.
#[test]
fn p_an_exact_ambient_declaration_refuses_a_pattern_does_not() {
    let exact = w01(&[(
        "apps/web/src/ambient.d.ts",
        "declare module 'ui' { export function f(): string; }",
    )]);
    assert_eq!(
        route(&exact, W01_MAIN.0, "ui"),
        unknown(UnknownReason::AmbientClaim)
    );
    let pattern = w01(&[(
        "apps/web/src/ambient.d.ts",
        "declare module 'u*' { export function f(): string; }",
    )]);
    assert_eq!(route(&pattern, W01_MAIN.0, "ui"), package("packages/ui"));
    // The call graph's table sees the ambient declaration too.
    let d = tree(&exact);
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let cg = crate::call_graph::CallGraph::build_with_scope_graph_inputs(
        &repo.files,
        repo.scope_graph_inputs.as_ref(),
    );
    assert_eq!(
        cg.js_module_route(W01_MAIN.0, "ui"),
        Some(&unknown(UnknownReason::AmbientClaim))
    );
}
