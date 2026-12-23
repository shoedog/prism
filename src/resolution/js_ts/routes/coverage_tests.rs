//! Rows for the branches of the route table that `tests.rs` does not reach: config
//! `extends` shapes, `${configDir}` substitution, workspace manifest shapes, certificate P
//! link proofs, the inventory's budgets and the counters of unrouted and unattributed
//! bindings. Each row asserts the route (or the counted value), never only that code ran.
use super::manifest::{glob_matches, pnpm_packages, ManifestError, RouteInventory};
use super::tests::{external, package, route, route_in, tree, unknown, NPM_LOCK};
use super::*;

type Files<'a> = &'a [(&'a str, &'a str)];

const ROOT_WS: (&str, &str) = (
    "package.json",
    r#"{"name":"root","private":true,"workspaces":["packages/*","apps/*"]}"#,
);
const UI_PKG: (&str, &str) = (
    "packages/ui/package.json",
    r#"{"name":"@acme/ui","version":"2.0.0","exports":{".":"./src/index.ts"}}"#,
);
const UI_SRC: (&str, &str) = (
    "packages/ui/src/index.ts",
    "export function f(x: number) { return x; }",
);
const MAIN: (&str, &str) = (
    "apps/web/src/main.ts",
    "import { f } from '@acme/ui'; export function main() { return f(1); }",
);
const WEB_DECLARES: (&str, &str) = (
    "apps/web/package.json",
    r#"{"name":"web","dependencies":{"@acme/ui":"workspace:*"}}"#,
);
const PNPM_WS: (&str, &str) = (
    "pnpm-workspace.yaml",
    "packages:\n  - 'packages/*'\n  - 'apps/*'\n",
);

/// The route record (route and link proof) of `spec` imported by `importer`.
fn record_in(d: &tempfile::TempDir, importer: &str, spec: &str) -> RouteRecord {
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref().unwrap();
    let indexed = repo.files.keys().cloned().collect();
    JsModuleRouter::new(&inputs.js_paths_snapshot, &indexed)
        .with_ambient(ambient_names(&repo.files))
        .record(importer, spec)
}

fn link_of(files: Files<'_>) -> (JsModuleRoute, Option<LinkProof>) {
    let r = record_in(&tree(files), MAIN.0, "@acme/ui");
    (r.route, r.link)
}

// ---- config `extends` shapes (configs.rs, manifest.rs `extends_entries`) ----

const DEP_PKG: (&str, &str) = (
    "package.json",
    r#"{"name":"app","dependencies":{"lodash":"^4.0.0"}}"#,
);
const DEP_IMPORTER: (&str, &str) = ("src/a.ts", "import _ from 'lodash';");

/// The route of the declared dependency `lodash` beside `extra` files.
fn lodash(extra: Files<'_>) -> JsModuleRoute {
    let mut files = vec![DEP_PKG, DEP_IMPORTER];
    files.extend_from_slice(extra);
    route(&files, DEP_IMPORTER.0, "lodash")
}

#[test]
fn a_readable_extends_chain_claims_nothing() {
    // The control for the refusals below: a present, empty base claims no name.
    let route = lodash(&[
        ("tsconfig.json", r#"{"extends":"./base.json"}"#),
        ("base.json", "{}"),
    ]);
    assert_eq!(route, external(ExternalKind::Dependency));
}

#[test]
fn an_extends_that_is_not_a_readable_reference_refuses_every_bare_specifier() {
    let cases: [(&str, Files<'_>); 4] = [
        // Not a string and not an array.
        ("number", &[("tsconfig.json", r#"{"extends":5}"#)]),
        // An array entry that is not a string.
        (
            "array entry",
            &[
                ("tsconfig.json", r#"{"extends":["./base.json",3]}"#),
                ("base.json", "{}"),
            ],
        ),
        // An absolute path is no reference to a file under the root.
        (
            "absolute",
            &[("tsconfig.json", r#"{"extends":"/etc/base.json"}"#)],
        ),
        // A package name two in-repo package.json files carry.
        (
            "duplicate package",
            &[
                ("tsconfig.json", r#"{"extends":"@acme/cfg"}"#),
                ("a/package.json", r#"{"name":"@acme/cfg"}"#),
                ("b/package.json", r#"{"name":"@acme/cfg"}"#),
            ],
        ),
    ];
    for (what, extra) in cases {
        assert_eq!(
            lodash(extra),
            unknown(UnknownReason::AliasConfigUnread),
            "{what}"
        );
    }
}

#[test]
fn an_extends_naming_an_in_repo_package_reads_that_packages_config() {
    // `@acme/cfg` is the in-repo package `packages/cfg`; its `tsconfig.json` maps `@lib/*`.
    let cfg = [
        ("packages/cfg/package.json", r#"{"name":"@acme/cfg"}"#),
        (
            "packages/cfg/tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@lib/*":["./lib/*"]}}}"#,
        ),
        (
            "packages/cfg/base.json",
            r#"{"compilerOptions":{"paths":{"@sub/*":["./sub/*"]}}}"#,
        ),
        (
            "src/b.ts",
            "import x from '@lib/x'; import y from '@sub/y';",
        ),
    ];
    let with = |extends: &str| {
        let root = format!(r#"{{"extends":"{extends}"}}"#);
        let mut files: Vec<(&str, &str)> = vec![DEP_PKG, DEP_IMPORTER];
        files.extend_from_slice(&cfg);
        files.push(("tsconfig.json", &root));
        let d = tree(&files);
        (
            route_in(&d, "src/b.ts", "@lib/x"),
            route_in(&d, "src/b.ts", "@sub/y"),
        )
    };
    // The bare package name reads the package's own `tsconfig.json`.
    assert_eq!(
        with("@acme/cfg"),
        (
            unknown(UnknownReason::AliasConfigUnread),
            unknown(UnknownReason::Undeclared)
        )
    );
    // A subpath names a file inside the package directory.
    assert_eq!(
        with("@acme/cfg/base.json"),
        (
            unknown(UnknownReason::Undeclared),
            unknown(UnknownReason::AliasConfigUnread)
        )
    );
}

#[test]
fn an_extends_cycle_or_self_reference_is_unreadable() {
    // `.` names the config's own directory, so its `tsconfig.json`: the config itself.
    assert_eq!(
        lodash(&[("tsconfig.json", r#"{"extends":"."}"#)]),
        unknown(UnknownReason::AliasConfigUnread)
    );
    // Two configs extending each other never reach a base; the chain is bounded.
    assert_eq!(
        lodash(&[
            ("tsconfig.json", r#"{"extends":"./tsconfig.base.json"}"#),
            ("tsconfig.base.json", r#"{"extends":"./tsconfig.json"}"#),
        ]),
        unknown(UnknownReason::AliasConfigUnread)
    );
}

#[test]
fn a_base_url_outside_the_root_is_unreadable() {
    assert_eq!(
        lodash(&[(
            "tsconfig.json",
            r#"{"compilerOptions":{"baseUrl":"../.."}}"#
        )]),
        unknown(UnknownReason::AliasConfigUnread)
    );
    // A base URL inside the root that reaches no file claims nothing.
    assert_eq!(
        lodash(&[("tsconfig.json", r#"{"compilerOptions":{"baseUrl":"src"}}"#)]),
        external(ExternalKind::Dependency)
    );
}

#[test]
fn config_dir_in_a_paths_target_is_the_leaf_configs_directory() {
    let star = |target: &str| {
        let cfg = format!(r#"{{"compilerOptions":{{"paths":{{"*":["{target}"]}}}}}}"#);
        let files = [
            DEP_PKG,
            DEP_IMPORTER,
            ("src/util.ts", "export const u = 1;"),
            ("tsconfig.json", cfg.as_str()),
            ("src/c.ts", "import u from 'util';"),
        ];
        let d = tree(&files);
        (
            route_in(&d, "src/c.ts", "util"),
            route_in(&d, DEP_IMPORTER.0, "lodash"),
        )
    };
    // A bare `*` key claims a specifier only when a target exists: `${configDir}/src/*`
    // reaches `src/util`, and `lodash` has no file there.
    assert_eq!(
        star("${configDir}/src/*"),
        (
            unknown(UnknownReason::AliasSpecifierForm),
            external(ExternalKind::Dependency)
        )
    );
    // A target that climbs out of the root cannot be placed; it is read as the root
    // itself, which exists, so every specifier is (conservatively) claimed.
    assert_eq!(
        star("${configDir}/../../outside/*"),
        (
            unknown(UnknownReason::AliasSpecifierForm),
            unknown(UnknownReason::AliasConfigUnread)
        )
    );
    // A target with no `${configDir}` that matches no file claims nothing either.
    assert_eq!(star("./nowhere/*").1, external(ExternalKind::Dependency));
}

#[test]
fn a_named_paths_key_claims_without_a_target_file() {
    let files = [
        DEP_PKG,
        DEP_IMPORTER,
        (
            "tsconfig.json",
            r#"{"compilerOptions":{"paths":{"@app/*":["${configDir}/src/*"]}}}"#,
        ),
    ];
    assert_eq!(
        route(&files, DEP_IMPORTER.0, "@app/missing"),
        unknown(UnknownReason::AliasConfigUnread)
    );
}

// ---- inventory scan: skipped directories, budgets (manifest.rs) ----

#[test]
fn manifests_inside_skipped_directories_join_the_inventory() {
    let files = [
        DEP_PKG,
        DEP_IMPORTER,
        (".hid/pnpm-workspace.yaml", "packages:\n  - 'x/*'\n"),
        (".hid/sub/package.json", r#"{"name":"nested-hidden"}"#),
        (".hid/sub/deeper/package.json", r#"{"name":"deepest"}"#),
    ];
    let d = tree(&files);
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inv = &repo
        .scope_graph_inputs
        .as_ref()
        .unwrap()
        .js_paths_snapshot
        .module_inventory;
    assert!(inv.complete);
    assert!(inv.pnpm.contains_key(".hid"), "{:?}", inv.pnpm.keys());
    for dir in [".hid/sub", ".hid/sub/deeper"] {
        assert!(inv.packages.contains_key(dir), "{dir}");
    }
    assert_eq!(inv.package_named("deepest"), Ok(Some(".hid/sub/deeper")));
}

#[cfg(unix)]
#[test]
fn an_unreadable_skipped_directory_makes_the_inventory_incomplete() {
    use std::os::unix::fs::PermissionsExt;
    struct Restore(std::path::PathBuf);
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = std::fs::set_permissions(&self.0, std::fs::Permissions::from_mode(0o755));
        }
    }
    let d = tree(&[DEP_PKG, DEP_IMPORTER, (".hid/note.txt", "x")]);
    assert_eq!(
        route_in(&d, DEP_IMPORTER.0, "lodash"),
        external(ExternalKind::Dependency)
    );
    let hid = d.path().join(".hid");
    let _restore = Restore(hid.clone());
    std::fs::set_permissions(&hid, std::fs::Permissions::from_mode(0o000)).unwrap();
    if std::fs::read_dir(&hid).is_ok() {
        return; // permissions are not enforced (running as root): nothing to observe
    }
    assert_eq!(
        route_in(&d, DEP_IMPORTER.0, "lodash"),
        unknown(UnknownReason::InventoryIncomplete)
    );
}

#[test]
fn too_many_extended_configs_make_the_inventory_incomplete() {
    // One config extending 1,001 present files: the read budget is 1,000.
    let n = 1_001;
    let mut owned: Vec<(String, String)> = (0..n)
        .map(|i| (format!("cfg/c{i}.json"), "{}".to_owned()))
        .collect();
    let list: Vec<String> = (0..n).map(|i| format!("\"./cfg/c{i}.json\"")).collect();
    owned.push((
        "tsconfig.json".into(),
        format!(r#"{{"extends":[{}]}}"#, list.join(",")),
    ));
    owned.push((DEP_PKG.0.into(), DEP_PKG.1.into()));
    owned.push((DEP_IMPORTER.0.into(), DEP_IMPORTER.1.into()));
    let files: Vec<(&str, &str)> = owned
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let d = tree(&files);
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inv = &repo
        .scope_graph_inputs
        .as_ref()
        .unwrap()
        .js_paths_snapshot
        .module_inventory;
    assert!(!inv.complete);
    assert_eq!(inv.extends.len(), 1_000);
    // The unread 1,001st parent may claim the name, so the claim check refuses first.
    assert_eq!(
        route_in(&d, DEP_IMPORTER.0, "lodash"),
        unknown(UnknownReason::AliasConfigUnread)
    );
}

// ---- workspace manifests (manifest.rs `manifest_for`, readers) ----

#[test]
fn a_package_without_a_workspace_manifest_is_refused() {
    let files = [WEB_DECLARES, MAIN, UI_PKG, UI_SRC];
    assert_eq!(
        route(&files, MAIN.0, "@acme/ui"),
        unknown(UnknownReason::PkgNoManifest)
    );
}

#[test]
fn a_manifest_that_is_not_data_is_unreadable() {
    let cases: [(&str, (&str, &str)); 4] = [
        (
            "workspaces is a string",
            (
                "package.json",
                r#"{"name":"root","workspaces":"packages/*"}"#,
            ),
        ),
        (
            "workspaces object without packages",
            (
                "package.json",
                r#"{"name":"root","workspaces":{"nohoist":["x"]}}"#,
            ),
        ),
        (
            "workspaces entry is not a string",
            ("package.json", r#"{"name":"root","workspaces":["a",3]}"#),
        ),
        // An anchor is a YAML shape the reader does not know.
        (
            "pnpm anchor",
            ("pnpm-workspace.yaml", "packages: &p\n  - a\n"),
        ),
    ];
    for (what, manifest) in cases {
        let files = [WEB_DECLARES, MAIN, UI_PKG, UI_SRC, manifest];
        assert_eq!(
            route(&files, MAIN.0, "@acme/ui"),
            unknown(UnknownReason::ManifestUnreadable),
            "{what}"
        );
    }
}

#[test]
fn an_npm_and_a_pnpm_manifest_in_one_directory_must_agree() {
    let npm = (
        "package.json",
        r#"{"name":"root","workspaces":["packages/*","apps/*"]}"#,
    );
    let undeclared = ("apps/web/package.json", r#"{"name":"web"}"#);
    // The same list: the manifest is the pnpm one (an undeclared member is refused, where
    // npm hoisting would link it).
    assert_eq!(
        route(
            &[undeclared, MAIN, npm, UI_PKG, UI_SRC, PNPM_WS],
            MAIN.0,
            "@acme/ui"
        ),
        unknown(UnknownReason::PkgUndeclaredPnpm)
    );
    // Different lists in one directory.
    let narrower = ("pnpm-workspace.yaml", "packages:\n  - 'packages/*'\n");
    assert_eq!(
        route(
            &[WEB_DECLARES, MAIN, npm, UI_PKG, UI_SRC, narrower],
            MAIN.0,
            "@acme/ui"
        ),
        unknown(UnknownReason::ManifestAmbiguous)
    );
}

#[test]
fn manifest_for_refuses_an_unread_manifest_file() {
    // `finish` marks such an inventory incomplete, so the router never asks; the method
    // itself still answers `Unreadable` rather than reading past the file.
    let mut npm = RouteInventory::default();
    npm.packages.insert(String::new(), None);
    assert_eq!(npm.manifest_for("a.ts"), Err(ManifestError::Unreadable));
    let mut pnpm = RouteInventory::default();
    pnpm.pnpm.insert(String::new(), None);
    assert_eq!(pnpm.manifest_for("a.ts"), Err(ManifestError::Unreadable));
    assert_eq!(
        RouteInventory::default().manifest_for("a/b.ts"),
        Err(ManifestError::None)
    );
}

#[test]
fn pnpm_reader_refusals_and_tolerances() {
    // Comment-only and blank lines are skipped, a BOM tolerated.
    assert_eq!(
        pnpm_packages(b"\xef\xbb\xbf# top\n\npackages:\n\n  # c\n  - a\n").unwrap(),
        Some(vec!["a".to_owned()])
    );
    // Not UTF-8, a second `packages` key, an item that is not a list entry, an unknown
    // scalar in a flow list, a double-quoted escape and an empty quoted item.
    for bad in [
        &b"\xff\xfe"[..],
        b"packages: [a]\npackages: [b]\n",
        b"packages:\n  a\n",
        b"packages: [&x]\n",
        b"packages: [\"a\\\\b\"]\n",
        b"packages: ['']\n",
        b"packages: a\n",
    ] {
        assert!(
            pnpm_packages(bad).is_err(),
            "{}",
            String::from_utf8_lossy(bad)
        );
    }
}

#[test]
fn a_glob_with_several_stars_in_one_segment() {
    assert_eq!(glob_matches("a*b*c", "aXbYc"), Ok(true));
    assert_eq!(glob_matches("a*b*c", "abc"), Ok(true));
    // The middle fragment must occur between the ends.
    assert_eq!(glob_matches("a*b*c", "aXcYc"), Ok(false));
    assert_eq!(glob_matches("a*b*c", "ac"), Ok(false));
}

#[test]
fn package_name_refuses_a_leading_slash() {
    assert_eq!(super::external::package_name("/x"), None);
    assert_eq!(super::external::package_name("/"), None);
}

// ---- certificate P (identity.rs) ----

#[test]
fn a_manifest_below_the_root_matches_only_packages_beneath_it() {
    let files = [
        (
            "mono/package.json",
            r#"{"name":"mono","workspaces":["packages/*","apps/*"]}"#,
        ),
        (
            "mono/packages/ui/package.json",
            r#"{"name":"@acme/ui","exports":{".":"./src/index.ts"}}"#,
        ),
        ("mono/packages/ui/src/index.ts", "export const f = 1;"),
        (
            "mono/apps/web/package.json",
            r#"{"name":"web","dependencies":{"@acme/ui":"workspace:*","@acme/lib":"1.0.0"}}"#,
        ),
        (
            "mono/apps/web/src/main.ts",
            "import { f } from '@acme/ui'; import { g } from '@acme/lib';",
        ),
        (
            "other/lib/package.json",
            r#"{"name":"@acme/lib","version":"1.0.0"}"#,
        ),
        ("other/lib/index.ts", "export const g = 1;"),
    ];
    let d = tree(&files);
    let importer = "mono/apps/web/src/main.ts";
    assert_eq!(
        route_in(&d, importer, "@acme/ui"),
        package("mono/packages/ui")
    );
    // `other/lib` is outside the manifest's directory.
    assert_eq!(
        route_in(&d, importer, "@acme/lib"),
        unknown(UnknownReason::PkgNotMember)
    );
}

#[test]
fn the_manifest_directory_is_never_a_member_of_its_own_workspace() {
    let files = [
        (
            "package.json",
            r#"{"name":"@acme/root","workspaces":["packages/*","apps/*"]}"#,
        ),
        (
            "apps/web/package.json",
            r#"{"name":"web","dependencies":{"@acme/root":"*"}}"#,
        ),
        ("apps/web/src/main.ts", "import x from '@acme/root';"),
    ];
    assert_eq!(
        route(&files, "apps/web/src/main.ts", "@acme/root"),
        unknown(UnknownReason::PkgNotMember)
    );
}

#[test]
fn the_nearest_package_is_the_one_that_names_or_declares() {
    // An inner `{"type":"module"}` marker neither names nor declares: the declaration in
    // `apps/web/package.json` is the importer's.
    let (route, link) = link_of(&[
        ROOT_WS,
        UI_PKG,
        UI_SRC,
        (
            "apps/web/package.json",
            r#"{"dependencies":{"@acme/ui":"workspace:*"}}"#,
        ),
        ("apps/web/src/package.json", r#"{"type":"module"}"#),
        MAIN,
    ]);
    assert_eq!(route, package("packages/ui"));
    assert_eq!(link, Some(LinkProof::WorkspaceProtocol));
    // Every package.json on the chain a marker: the nearest one stands in; it declares
    // nothing, so npm hoisting links the member.
    let hoist_root = (
        "package.json",
        r#"{"private":true,"workspaces":["packages/*","apps/*"]}"#,
    );
    let (route, link) = link_of(&[
        hoist_root,
        NPM_LOCK,
        UI_PKG,
        UI_SRC,
        ("apps/web/package.json", r#"{"type":"module"}"#),
        MAIN,
    ]);
    assert_eq!(route, package("packages/ui"));
    assert_eq!(link, Some(LinkProof::Hoisted));
    // The same chain under pnpm, which does not hoist.
    let (route, link) = link_of(&[
        ("package.json", r#"{"private":true}"#),
        PNPM_WS,
        UI_PKG,
        UI_SRC,
        ("apps/web/package.json", r#"{"type":"module"}"#),
        MAIN,
    ]);
    assert_eq!(route, unknown(UnknownReason::PkgUndeclaredPnpm));
    assert_eq!(link, None);
}

#[test]
fn an_importer_with_no_package_json_under_pnpm_is_undeclared() {
    // No `package.json` on the importer's chain (the pnpm manifest is the only one).
    let (route, link) = link_of(&[PNPM_WS, UI_PKG, UI_SRC, MAIN]);
    assert_eq!(route, unknown(UnknownReason::PkgUndeclaredPnpm));
    assert_eq!(link, None);
}

#[test]
fn link_proofs_of_star_and_ranges() {
    let declares = |decl: &str| {
        let pkg = format!(r#"{{"name":"web","dependencies":{{"@acme/ui":"{decl}"}}}}"#);
        let files = [
            ("apps/web/package.json", pkg.as_str()),
            MAIN,
            ROOT_WS,
            NPM_LOCK,
            UI_PKG,
            UI_SRC,
        ];
        link_of(&files)
    };
    assert_eq!(
        declares("*"),
        (package("packages/ui"), Some(LinkProof::Star))
    );
    // The member's own version, bare, behind `^` and behind `~`.
    for decl in ["2.0.0", "^2.0.0", "~2.0.0"] {
        assert_eq!(
            declares(decl),
            (package("packages/ui"), Some(LinkProof::Version)),
            "{decl}"
        );
    }
    // A range that is not the member's version links something else.
    assert_eq!(
        declares("~2.1.0"),
        (unknown(UnknownReason::PkgDeclaredElsewhere), None)
    );
}

// ---- counters (stats.rs) ----

fn call_graph(d: &tempfile::TempDir, with_inputs: bool) -> crate::call_graph::CallGraph {
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inputs = repo.scope_graph_inputs.as_ref().filter(|_| with_inputs);
    crate::call_graph::CallGraph::build_with_scope_graph_inputs(&repo.files, inputs)
}

#[test]
fn bindings_of_a_graph_built_without_scope_inputs_are_unrouted() {
    let d = tree(&[
        (
            "package.json",
            r#"{"name":"app","dependencies":{"lodash":"^4"}}"#,
        ),
        (
            "src/a.ts",
            "import _ from 'lodash'; import { u } from './u'; export const x = _(u);",
        ),
        ("src/u.ts", "export const u = 1;"),
    ]);
    let stats = super::route_stats(&call_graph(&d, false)).expect("JS bindings are counted");
    assert_eq!(stats["bindings"], 2, "{stats:#}");
    assert_eq!(stats["unrouted"], 2, "{stats:#}");
    assert_eq!(stats["class"], serde_json::json!({}), "{stats:#}");
    // With the inputs the same bindings are routed.
    let stats = super::route_stats(&call_graph(&d, true)).unwrap();
    assert_eq!(stats["unrouted"], 0, "{stats:#}");
    assert_eq!(stats["class"]["external"], 1, "{stats:#}");
    assert_eq!(stats["class"]["file"], 1, "{stats:#}");
}

#[test]
fn a_type_import_spelled_twice_is_counted_unattributed() {
    // `T` is imported as a type from two modules: neither attribution is certain.
    let d = tree(&[
        (
            "package.json",
            r#"{"name":"app","dependencies":{"pkg-a":"^1","pkg-b":"^1"}}"#,
        ),
        (
            "src/main.ts",
            "import type { T } from 'pkg-a';\nimport type { T } from 'pkg-b';\nimport type { U } from 'pkg-a';\nexport type X = T | U;",
        ),
    ]);
    let stats = super::route_stats(&call_graph(&d, true)).expect("type imports are counted");
    assert_eq!(stats["type_only_unattributed"], 1, "{stats:#}");
    assert_eq!(stats["type_only_bindings"], 1, "{stats:#}");
    assert_eq!(stats["class"]["external"], 1, "{stats:#}");
}

// ---- external.rs: the Classic walk ----

#[test]
fn a_specifier_that_climbs_out_of_the_root_names_no_classic_candidate() {
    // `norm` refuses `pkg/../../x` at the root, so no file above the importer is named.
    let files = [
        (
            "package.json",
            r#"{"name":"app","dependencies":{"pkg":"^1"}}"#,
        ),
        ("a.ts", "import x from 'pkg/../../x';"),
    ];
    assert_eq!(
        route(&files, "a.ts", "pkg/../../x"),
        external(ExternalKind::Dependency)
    );
}

#[test]
fn a_config_whose_bytes_were_not_read_is_unreadable() {
    // `TSConfig.json` is a tsconfig by name but its bytes are read only under the exact
    // lower-case spelling, so the chain cannot be certified claim-free.
    assert_eq!(
        lodash(&[("TSConfig.json", "{}")]),
        unknown(UnknownReason::AliasConfigUnread)
    );
}

#[test]
fn a_package_json_that_is_not_an_object_never_names_or_declares() {
    // The importer's own package.json is not JSON: the root's is the nearest that counts,
    // and it declares nothing, so npm hoisting links the member.
    let (route, link) = link_of(&[
        ROOT_WS,
        NPM_LOCK,
        UI_PKG,
        UI_SRC,
        ("apps/web/package.json", "{ broken"),
        MAIN,
    ]);
    assert_eq!(route, package("packages/ui"));
    assert_eq!(link, Some(LinkProof::Hoisted));
}

#[test]
fn a_cache_directory_in_a_skipped_directory_holds_no_package() {
    let files = [
        DEP_PKG,
        DEP_IMPORTER,
        (
            ".hid/CACHEDIR.TAG",
            "Signature: 8a477f597d28d172789f06886806bc55",
        ),
        (".hid/package.json", r#"{"name":"in-cache"}"#),
        (".hid2/package.json", r#"{"name":"not-cache"}"#),
    ];
    let d = tree(&files);
    let repo = crate::repo_loader::load_repo(d.path()).unwrap();
    let inv = &repo
        .scope_graph_inputs
        .as_ref()
        .unwrap()
        .js_paths_snapshot
        .module_inventory;
    assert!(inv.complete);
    assert_eq!(inv.package_named("in-cache"), Ok(None));
    assert_eq!(inv.package_named("not-cache"), Ok(Some(".hid2")));
}

#[test]
fn only_js_family_bindings_are_counted_and_kinds_are_split() {
    let d = tree(&[
        (
            "package.json",
            r#"{"name":"app","dependencies":{"lodash":"^4"}}"#,
        ),
        ("tools/run.py", "import os\nfrom sys import path\n"),
        (
            "src/main.js",
            "const { pick } = require('lodash');\nimport * as ns from 'lodash';\nimport { named } from 'lodash';\n",
        ),
    ]);
    let stats = super::route_stats(&call_graph(&d, true)).expect("JS bindings are counted");
    let kinds = &stats["by_kind"];
    let total: u64 = kinds
        .as_object()
        .unwrap()
        .values()
        .map(|v| v.as_u64().unwrap())
        .sum();
    // The Python imports are not part of the table.
    assert_eq!(stats["bindings"].as_u64().unwrap(), total, "{stats:#}");
    assert_eq!(kinds["namespace"], 1, "{stats:#}");
    assert_eq!(kinds["esm_member"], 1, "{stats:#}");
    assert!(
        kinds["other_member"].as_u64().unwrap_or(0) >= 1,
        "{stats:#}"
    );
    assert_eq!(stats["unrouted"], 0, "{stats:#}");
}
