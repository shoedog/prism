//! js-modules slice 2a rows (#352): the plain subpath of an in-repo workspace package
//! without `exports` (`DESIGN-slice2-narrow.md` section 2, the round-2 review refusals and
//! the owner-conservative choices: links only by `workspace:*|^|~`, and a binding that a
//! resolution profile resolves to nothing is refused, `cell.subpath.<profile>`).
//!
//! Every row builds a tree with the default layout (root workspace manifest, member
//! `packages/ui` named `@acme/ui`, importer `apps/web/src/main.ts` in package `web`) and
//! asserts the route row (as JSON, so the reasons are names), the call edge of the site and,
//! where the row names one, a `js_module_routes` counter.
use std::collections::BTreeMap;

type Files<'a> = &'a [(&'a str, &'a str)];

pub(super) const MAIN: &str = "apps/web/src/main.ts";
const UI: &str = "packages/ui";

/// Yarn 4 with the node-modules linker (the CAL root's manager evidence).
pub(super) const YARN4: [(&str, &str); 3] = [
    (
        "package.json",
        r#"{"name":"root","private":true,"packageManager":"yarn@4.12.0","workspaces":["packages/*","apps/*"]}"#,
    ),
    (".yarnrc.yml", "nodeLinker: node-modules\n"),
    ("yarn.lock", "__metadata:\n  version: 8\n  cacheKey: 10\n"),
];
pub(super) const UI_PKG: (&str, &str) = ("packages/ui/package.json", r#"{"name":"@acme/ui"}"#);
pub(super) const WEB: (&str, &str) = (
    "apps/web/package.json",
    r#"{"name":"web","dependencies":{"@acme/ui":"workspace:*"}}"#,
);
pub(super) const BUTTON_JS: (&str, &str) = (
    "packages/ui/components/button.js",
    "export function Button(props) { return 'packages/ui/components/button.js'; }\n",
);

pub(super) fn importer(spec: &str) -> String {
    format!("import {{ Button }} from '{spec}';\nexport function main() {{ return Button({{ a: 1 }}); }}\n")
}

pub(super) struct Built {
    _dir: tempfile::TempDir,
    pub(super) cg: crate::call_graph::CallGraph,
}

pub(super) fn write_tree(files: &[(&str, &str)]) -> tempfile::TempDir {
    let d = tempfile::TempDir::new().unwrap();
    for (path, text) in files {
        let full = d.path().join(path);
        std::fs::create_dir_all(full.parent().unwrap()).unwrap();
        std::fs::write(full, text).unwrap();
    }
    d
}

pub(super) fn graph_of(d: &std::path::Path) -> crate::call_graph::CallGraph {
    let repo = crate::repo_loader::load_repo(d).unwrap();
    crate::call_graph::CallGraph::build_with_scope_graph_inputs(
        &repo.files,
        repo.scope_graph_inputs.as_ref(),
    )
}

/// The default tree with `extra` files (a later entry replaces an earlier path) and the
/// importer importing `spec`.
pub(super) fn build(extra: Files<'_>, spec: &str) -> Built {
    let main = importer(spec);
    let mut all: BTreeMap<&str, &str> = BTreeMap::new();
    for (p, t) in YARN4.iter().chain([UI_PKG, WEB, BUTTON_JS].iter()) {
        all.insert(p, t);
    }
    all.insert(MAIN, &main);
    for (p, t) in extra {
        all.insert(p, t);
    }
    let files: Vec<(&str, &str)> = all.into_iter().filter(|(_, t)| !t.is_empty()).collect();
    let d = write_tree(&files);
    let cg = graph_of(d.path());
    Built { _dir: d, cg }
}

impl Built {
    pub(super) fn route(&self, spec: &str) -> serde_json::Value {
        let r = self
            .cg
            .js_module_routes
            .get(&(MAIN.to_owned(), spec.to_owned()))
            .unwrap_or_else(|| panic!("no route row for {spec}"));
        serde_json::to_value(&r.route).unwrap()
    }

    /// `file:<path>` for a `File` route, else the refusal reason of the route.
    pub(super) fn verdict(&self, spec: &str) -> String {
        let r = self.route(spec);
        if let Some(f) = r.get("file") {
            return format!("file:{}", f["file"].as_str().unwrap());
        }
        let (_, inner) = r.as_object().unwrap().iter().next().unwrap();
        inner["reason"].as_str().unwrap_or("?").to_owned()
    }

    /// The resolved targets of the site calling `callee` in the importer, as
    /// `file#name/confidence` (sorted).
    pub(super) fn edges(&self, callee: &str) -> Vec<String> {
        edges_in(&self.cg, MAIN, callee)
    }

    pub(super) fn stats(&self) -> serde_json::Value {
        crate::navigation::queries::call_stats(&self.cg)["js_module_routes"].clone()
    }
}

pub(super) fn edges_in(cg: &crate::call_graph::CallGraph, file: &str, callee: &str) -> Vec<String> {
    let rows = crate::navigation::queries::call_site_dump(cg);
    let row = rows
        .into_iter()
        .find(|r| r["caller"]["file"] == file && r["callee_text"] == callee)
        .unwrap_or_else(|| panic!("no call site {callee} in {file}"));
    let mut out: Vec<String> = row["resolved_targets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            format!(
                "{}#{}/{}",
                t["function_id"]["file"].as_str().unwrap(),
                t["function_id"]["name"].as_str().unwrap(),
                t["confidence"].as_str().unwrap()
            )
        })
        .collect();
    out.sort();
    out
}

const SPEC_JS: &str = "@acme/ui/components/button.js";
const SPEC_BARE: &str = "@acme/ui/components/button";

fn exact(file: &str, name: &str) -> Vec<String> {
    vec![format!("{file}#{name}/exact")]
}

// ---------------------------------------------------------------- admitted (Exact) rows

// N2-js-exact: a JavaScript entry spelled with its own extension is named by every profile
// (Node `import` and `require`, tsc node10, node16, bundler; bundlers by documentation).
#[test]
fn js_subpath_spelled_exactly_is_exact() {
    let b = build(&[], SPEC_JS);
    assert_eq!(
        b.route(SPEC_JS),
        serde_json::json!({"file": {"file": "packages/ui/components/button.js",
            "proof": "package_source", "package": UI}})
    );
    assert_eq!(b.edges("Button"), exact(BUTTON_JS.0, "Button"));
    let s = b.stats();
    assert_eq!(s["file_package"]["subpath"], 1, "{s:#}");
    assert_eq!(s["export_step"]["subpath"]["found"], 1, "{s:#}");
    assert_eq!(s["link"]["workspace_protocol"], 1, "{s:#}");
}

// S-no-project: the tree has no tsconfig anywhere, and an ES-format importer (the web
// package is `type: module`) is answered too (`ts-node16` ES reads the spelled extension).
#[test]
fn js_subpath_without_any_project_and_es_format_importer_is_exact() {
    let b = build(
        &[(
            "apps/web/package.json",
            r#"{"name":"web","type":"module","dependencies":{"@acme/ui":"workspace:^"}}"#,
        )],
        SPEC_JS,
    );
    assert_eq!(b.edges("Button"), exact(BUTTON_JS.0, "Button"));
}

// G-default-call: the default import of a package subpath called as a function.
#[test]
fn default_import_of_a_js_subpath_is_exact() {
    let main = format!(
        "import Button from '{SPEC_JS}';\nexport function main() {{ return Button({{}}); }}\n"
    );
    let b = build(
        &[
            (
                BUTTON_JS.0,
                "export default function Button(props) { return 1; }\n",
            ),
            (MAIN, &main),
        ],
        SPEC_JS,
    );
    assert_eq!(b.edges("Button"), exact(BUTTON_JS.0, "Button"));
}

// P-ambient-pattern: a wildcard `declare module` is used only when resolution fails.
#[test]
fn a_wildcard_ambient_module_is_no_claim() {
    let b = build(
        &[(
            "apps/web/src/ambient.d.ts",
            "declare module '@acme/*' { export function Button(p: unknown): string; }\n",
        )],
        SPEC_JS,
    );
    assert_eq!(b.edges("Button"), exact(BUTTON_JS.0, "Button"));
}

// `workspace:~` is one of the three link forms.
#[test]
fn workspace_tilde_links() {
    let b = build(
        &[(
            "apps/web/package.json",
            r#"{"name":"web","dependencies":{"@acme/ui":"workspace:~"}}"#,
        )],
        SPEC_JS,
    );
    assert_eq!(b.verdict(SPEC_JS), "file:packages/ui/components/button.js");
}

// ------------------------------------------------- refused by a profile cell (owner choice)

// W09: a TypeScript-family entry reached by extension search: tsc names it, Node names
// nothing (no `.tsx` extension search, and `import` searches no extension at all).
#[test]
fn w09_tsx_subpath_is_refused_on_its_node_cells() {
    let tsx = (
        "packages/ui/components/button.tsx",
        "export function Button(props: { a?: number }) { return 1; }\n",
    );
    let b = build(&[tsx, (BUTTON_JS.0, "")], SPEC_BARE);
    assert_eq!(b.verdict(SPEC_BARE), "profile_cell");
    assert!(b.edges("Button").is_empty());
    let s = b.stats();
    assert_eq!(s["cell"]["subpath"]["node_esm"], 1, "{s:#}");
    assert_eq!(s["cell"]["subpath"]["node_cjs"], 1, "{s:#}");
    assert_eq!(s["cell_only"]["subpath"], 1, "{s:#}");
}

// W09b: the file beside a same-family directory index: rule F names the file; the cells
// refuse it as in W09.
#[test]
fn w09b_file_beside_same_family_index_is_refused_on_its_cells() {
    let b = build(
        &[
            (
                "packages/ui/components/button.tsx",
                "export function Button(props: { a?: number }) { return 1; }\n",
            ),
            (
                "packages/ui/components/button/index.ts",
                "export function Button() { return 2; }\n",
            ),
            (BUTTON_JS.0, ""),
        ],
        SPEC_BARE,
    );
    assert_eq!(b.verdict(SPEC_BARE), "profile_cell");
}

// E-js-sub: `ui/lib/util.js` with only `lib/util.ts` (rule F's emitted-name substitution);
// an ES-format importer also adds the `ts_node16` cell for an extension-less subpath.
#[test]
fn e_js_sub_substitution_and_es_importer_cells() {
    let b = build(
        &[(
            "packages/ui/lib/util.ts",
            "export function Button() { return 1; }\n",
        )],
        "@acme/ui/lib/util.js",
    );
    assert_eq!(b.verdict("@acme/ui/lib/util.js"), "profile_cell");
    let es = build(
        &[
            (
                "packages/ui/lib/util.ts",
                "export function Button() { return 1; }\n",
            ),
            (
                "apps/web/package.json",
                r#"{"name":"web","type":"module","dependencies":{"@acme/ui":"workspace:*"}}"#,
            ),
        ],
        "@acme/ui/lib/util",
    );
    let s = es.stats();
    assert_eq!(s["cell"]["subpath"]["ts_node16"], 1, "{s:#}");
}

// N2-dir-index: only `components/button/index.ts` (and the JavaScript index): Node's
// `import` reads no directory index, so both refuse on their cells.
#[test]
fn n2_dir_index_is_refused_on_its_cells() {
    for index in [
        "packages/ui/components/button/index.ts",
        "packages/ui/components/button/index.js",
    ] {
        let b = build(
            &[
                (index, "export function Button() { return 1; }\n"),
                (BUTTON_JS.0, ""),
            ],
            SPEC_BARE,
        );
        assert_eq!(b.verdict(SPEC_BARE), "profile_cell", "{index}");
        assert_eq!(b.stats()["cell"]["subpath"]["node_esm"], 1, "{index}");
    }
}

// -------------------------------------------------------------- entry refusals (2a)

#[test]
fn entry_refusals_by_package_shape() {
    for (pkg, spec, reason) in [
        (
            r#"{"name":"@acme/ui","main":"./components/button.js"}"#,
            "@acme/ui",
            "entry_root_unmodelled",
        ),
        (
            r#"{"name":"@acme/ui","exports":{"./components/*":"./components/*"}}"#,
            SPEC_JS,
            "entry_exports_unmodelled",
        ),
        (
            r#"{"name":"@acme/ui","typesVersions":{"*":{"*":["types/*"]}}}"#,
            SPEC_JS,
            "entry_types_versions",
        ),
        (
            r#"{"name":"@acme/ui","browser":{"./components/button.js":"./b.js"}}"#,
            SPEC_JS,
            "entry_browser_map",
        ),
    ] {
        let b = build(&[(UI_PKG.0, pkg)], spec);
        assert_eq!(b.verdict(spec), reason, "{pkg}");
        assert!(b.edges("Button").is_empty(), "{pkg}");
    }
}

#[test]
fn entry_refusals_by_subpath_spelling() {
    for spec in [
        "@acme/ui/components/../components/button.js",
        "@acme/ui/components//button.js",
        "@acme/ui/./components/button.js",
        "@acme/ui/node_modules/x/button.js",
        "@acme/ui/components/",
        "@acme/ui/components/button%2Ejs",
        "@acme/ui/components/button.js?x",
        "@acme/ui/components/button.js#x",
    ] {
        let b = build(&[], spec);
        assert_eq!(b.verdict(spec), "entry_subpath_invalid", "{spec}");
    }
}

#[test]
fn entry_refusals_by_rule_f() {
    let fx = "export function Button() { return 1; }\n";
    for (extra, spec, reason) in [
        // F-amb-sub: two file candidates.
        (
            vec![("packages/ui/util.ts", fx), ("packages/ui/util.js", fx)],
            "@acme/ui/util",
            "entry_ambiguous",
        ),
        // F-file-dir-mixed: a TypeScript file beside a JavaScript index.
        (
            vec![
                ("packages/ui/components/button.tsx", fx),
                ("packages/ui/components/button/index.js", fx),
                (BUTTON_JS.0, ""),
            ],
            SPEC_BARE,
            "entry_ambiguous",
        ),
        // F-file-dir-manifest: a file beside a directory with a manifest.
        (
            vec![
                ("packages/ui/sub.ts", fx),
                ("packages/ui/sub/package.json", r#"{"main":"./x.ts"}"#),
                ("packages/ui/sub/x.ts", fx),
            ],
            "@acme/ui/sub",
            "entry_ambiguous",
        ),
        // E-dir-main: a directory with a manifest and no file candidate.
        (
            vec![
                ("packages/ui/sub/package.json", r#"{"main":"./lib.ts"}"#),
                ("packages/ui/sub/lib.ts", fx),
            ],
            "@acme/ui/sub",
            "entry_dir_manifest",
        ),
        (vec![], "@acme/ui/components/missing.js", "entry_no_file"),
        (
            vec![(
                "packages/ui/types.d.ts",
                "export declare function Button(): number;\n",
            )],
            "@acme/ui/types",
            "entry_declaration_only",
        ),
    ] {
        let b = build(&extra, spec);
        assert_eq!(b.verdict(spec), reason, "{spec} {extra:?}");
    }
}

// Round-2 review: competitors that Node's CommonJS lookup or tsc's declaration lookup
// would take, and implicit `.mjs`/`.cjs`/`.mts`/`.cts` candidates.
#[test]
fn entry_refusals_by_competitor() {
    let fx = "export function Button() { return 1; }\n";
    for (extra, spec, reason) in [
        // N2-json-beside, `.node` and an extension-less file beside the JavaScript file.
        (
            vec![("packages/ui/sub.js", fx), ("packages/ui/sub.json", "{}")],
            "@acme/ui/sub",
            "entry_node_competitor",
        ),
        (
            vec![("packages/ui/sub.js", fx), ("packages/ui/sub.node", "x")],
            "@acme/ui/sub",
            "entry_node_competitor",
        ),
        (
            vec![("packages/ui/sub.js", fx), ("packages/ui/sub", "x")],
            "@acme/ui/sub",
            "entry_node_competitor",
        ),
        // N2-dir-index with `index.json` / `index.node` beside the index.
        (
            vec![
                ("packages/ui/sub/index.js", fx),
                ("packages/ui/sub/index.json", "{}"),
            ],
            "@acme/ui/sub",
            "entry_node_competitor",
        ),
        (
            vec![
                ("packages/ui/sub/index.js", fx),
                ("packages/ui/sub/index.node", "x"),
            ],
            "@acme/ui/sub",
            "entry_node_competitor",
        ),
        // Implicit `.mjs` / `.cts` candidates (file and index).
        (
            vec![("packages/ui/sub.mjs", fx)],
            "@acme/ui/sub",
            "entry_implicit_extension",
        ),
        (
            vec![("packages/ui/sub.cts", fx)],
            "@acme/ui/sub",
            "entry_implicit_extension",
        ),
        (
            vec![("packages/ui/sub/index.mjs", fx)],
            "@acme/ui/sub",
            "entry_implicit_extension",
        ),
        // A declaration beside a JavaScript winner: tsc takes the declaration.
        (
            vec![(
                "packages/ui/components/button.d.ts",
                "export declare function Button(p: unknown): string;\n",
            )],
            SPEC_JS,
            "entry_declaration_competitor",
        ),
    ] {
        let b = build(&extra, spec);
        assert_eq!(b.verdict(spec), reason, "{spec} {extra:?}");
    }
}

// F-dts-beside: a declaration beside a TypeScript winner does not compete (the cells then
// refuse the TypeScript file).
#[test]
fn f_dts_beside_a_ts_winner_does_not_compete() {
    let b = build(
        &[
            (
                "packages/ui/lib/util.ts",
                "export function Button() { return 1; }\n",
            ),
            (
                "packages/ui/lib/util.d.ts",
                "export declare function Button(): number;\n",
            ),
        ],
        "@acme/ui/lib/util",
    );
    assert_eq!(b.verdict("@acme/ui/lib/util"), "profile_cell");
}

// N2-module-suffixes: a config on the importer's chain sets `moduleSuffixes`.
#[test]
fn module_suffixes_on_the_importer_chain_refuse() {
    let b = build(
        &[(
            "apps/web/tsconfig.json",
            r#"{"compilerOptions":{"moduleSuffixes":[".ios",""]}}"#,
        )],
        SPEC_JS,
    );
    assert_eq!(b.verdict(SPEC_JS), "entry_module_suffixes");
}

// Round-2 review: a webpack/vite alias can win over any certificate; a bundler config on
// the importer's chain is not inspected, so the edge is refused.
#[test]
fn an_uninspected_bundler_config_refuses() {
    for config in [
        "apps/web/webpack.config.js",
        "apps/web/vite.config.ts",
        "next.config.mjs",
    ] {
        let b = build(&[(config, "module.exports = {};\n")], SPEC_JS);
        assert_eq!(b.verdict(SPEC_JS), "bundler_config_uninspected", "{config}");
    }
    // The cells are still counted for a bundler-refused row (what decision 4 would face).
    let tsx = (
        "packages/ui/components/button.tsx",
        "export function Button(props: { a?: number }) { return 1; }\n",
    );
    let b = build(
        &[
            ("apps/web/next.config.js", "module.exports = {};\n"),
            tsx,
            (BUTTON_JS.0, ""),
        ],
        SPEC_BARE,
    );
    assert_eq!(b.verdict(SPEC_BARE), "bundler_config_uninspected");
    let s = b.stats();
    assert_eq!(s["cell"]["subpath"]["node_esm"], 1, "{s:#}");
    assert!(s["cell_only"].get("subpath").is_none(), "{s:#}");
}

// Round-2 review: a named ESM import of a CommonJS producer (Node rejects it under
// `type: module`); the entry must carry ESM export syntax.
#[test]
fn a_commonjs_entry_is_refused() {
    let b = build(
        &[
            (UI_PKG.0, r#"{"name":"@acme/ui","type":"module"}"#),
            (
                BUTTON_JS.0,
                "function Button(props) { return 1; }\nmodule.exports = { Button };\n",
            ),
        ],
        SPEC_JS,
    );
    assert_eq!(b.verdict(SPEC_JS), "entry_not_esm");
    assert!(b.edges("Button").is_empty());
}

// Round-2 review: the export step follows a relative hop with the legacy resolver, which
// can differ from tsc (`./impl.js` beside `impl.ts`): a forwarded name gets no edge
// (G-renamed-forward, G-default-forward, G-unresolved-star, G-ambiguous-star).
#[test]
fn forwarded_names_get_no_edge() {
    let impl_ = (
        "packages/ui/components/impl.js",
        "export function g() { return 1; }\nexport default function h() { return 2; }\nexport function Button() { return 3; }\n",
    );
    for (entry, outcome) in [
        ("export { g as Button } from './impl.js';\n", "forward"),
        (
            "export { default as Button } from './impl.js';\n",
            "forward",
        ),
        ("export { Button } from './impl.js';\n", "forward"),
        (
            "export * from 'not-in-repo';\nexport * from './impl.js';\n",
            "via_unresolved_star",
        ),
    ] {
        let b = build(&[impl_, (BUTTON_JS.0, entry)], SPEC_JS);
        assert_eq!(b.verdict(SPEC_JS), "file:packages/ui/components/button.js");
        assert!(b.edges("Button").is_empty(), "{entry}");
        let s = b.stats();
        assert_eq!(s["export_step"]["subpath"][outcome], 1, "{entry}: {s:#}");
    }
}

// G-wrapped-call: a wrapped export binds only from a JSX site.
#[test]
fn a_wrapped_export_drops_at_a_call_site() {
    let b = build(
        &[(
            BUTTON_JS.0,
            "import { forwardRef } from 'react';\nexport const Button = forwardRef((props, ref) => {\n  return 1;\n});\n",
        )],
        SPEC_JS,
    );
    assert!(b.edges("Button").is_empty());
    let s = b.stats();
    assert_eq!(s["export_step"]["subpath"]["wrapped_non_jsx"], 1, "{s:#}");
}

// ------------------------------------------------------------ link and claim refusals

#[test]
fn link_refusals() {
    let web = |deps: &str| format!(r#"{{"name":"web",{deps}}}"#);
    let rows: Vec<(String, &str)> = vec![
        (
            web(r#""dependencies":{"@acme/ui":"^1.0.0"}"#),
            "link_form_unmodelled",
        ),
        (
            web(r#""dependencies":{"@acme/ui":"*"}"#),
            "link_form_unmodelled",
        ),
        (
            web(r#""dependencies":{"@acme/ui":"workspace:@acme/other@*"}"#),
            "link_form_unmodelled",
        ),
        (
            web(r#""dependencies":{"@acme/ui":"workspace:../../packages/ui"}"#),
            "link_form_unmodelled",
        ),
        (
            web(r#""dependencies":{"@acme/ui":"link:../../packages/ui"}"#),
            "link_form_unmodelled",
        ),
        // W16 under yarn 4 with the node-modules linker: the undeclared form is not built.
        (web(r#""dependencies":{}"#), "link_undeclared_unproven"),
        // Round-2 review: production installs omit `devDependencies`.
        (
            web(r#""devDependencies":{"@acme/ui":"workspace:*"}"#),
            "link_dev_only",
        ),
        (
            web(r#""peerDependencies":{"@acme/ui":"workspace:*"}"#),
            "link_map_unmodelled",
        ),
    ];
    for (pkg, reason) in rows {
        let b = build(&[("apps/web/package.json", &pkg)], SPEC_JS);
        assert_eq!(b.verdict(SPEC_JS), reason, "{pkg}");
        assert!(b.edges("Button").is_empty(), "{pkg}");
    }
}

#[test]
fn undeclared_links_are_counted_by_manager() {
    let undeclared = ("apps/web/package.json", r#"{"name":"web"}"#);
    let root = r#"{"name":"root","private":true,"workspaces":["packages/*","apps/*"]}"#;
    for (extra, manager) in [
        // P-undeclared-yarn-nm (the CAL root).
        (vec![], "yarn_node_modules"),
        // P-undeclared-npm.
        (
            vec![
                ("package.json", root),
                (".yarnrc.yml", ""),
                ("yarn.lock", ""),
                ("package-lock.json", "{\"lockfileVersion\": 3}"),
            ],
            "npm",
        ),
        // P-undeclared-pnp: `.yarnrc.yml` without `nodeLinker`.
        (
            vec![(".yarnrc.yml", "enableGlobalCache: true\n")],
            "yarn_pnp",
        ),
        // Yarn 1: a v1 lock file and no `.yarnrc.yml`.
        (
            vec![
                ("package.json", root),
                (".yarnrc.yml", ""),
                (
                    "yarn.lock",
                    "# THIS IS AN AUTOGENERATED FILE.\n# yarn lockfile v1\n",
                ),
            ],
            "yarn1",
        ),
        // No manager evidence (W16 as built).
        (
            vec![
                ("package.json", root),
                (".yarnrc.yml", ""),
                ("yarn.lock", ""),
            ],
            "unknown",
        ),
    ] {
        let mut files = extra.clone();
        files.push(undeclared);
        let b = build(&files, SPEC_JS);
        assert_eq!(b.verdict(SPEC_JS), "link_undeclared_unproven", "{manager}");
        let s = b.stats();
        assert_eq!(s["undeclared_manager"][manager], 1, "{manager}: {s:#}");
    }
}

// Round-2 review: a root `npm:` alias can occupy `node_modules/@acme/ui` for an importer
// that does not declare the member: refused (the undeclared form is not built).
#[test]
fn a_root_npm_alias_beside_an_undeclared_import_is_refused() {
    let b = build(
        &[
            (
                "package.json",
                r#"{"name":"root","private":true,"packageManager":"yarn@4.12.0","workspaces":["packages/*","apps/*"],"dependencies":{"@acme/ui":"npm:other-ui@1.0.0"}}"#,
            ),
            ("apps/web/package.json", r#"{"name":"web"}"#),
        ],
        SPEC_JS,
    );
    assert_eq!(b.verdict(SPEC_JS), "link_undeclared_unproven");
}

#[test]
fn manager_and_declarer_refusals() {
    // `workspace:*` with no manager evidence: npm and yarn 1 cannot install the protocol.
    let b = build(
        &[
            (
                "package.json",
                r#"{"name":"root","private":true,"workspaces":["packages/*","apps/*"]}"#,
            ),
            (".yarnrc.yml", ""),
            ("yarn.lock", ""),
        ],
        SPEC_JS,
    );
    assert_eq!(b.verdict(SPEC_JS), "link_manager_unproven");
    // N2-overrides: a root `resolutions` key names the package.
    let b = build(
        &[(
            "package.json",
            r#"{"name":"root","private":true,"packageManager":"yarn@4.12.0","workspaces":["packages/*","apps/*"],"resolutions":{"@acme/ui":"1.0.0"}}"#,
        )],
        SPEC_JS,
    );
    assert_eq!(b.verdict(SPEC_JS), "pkg_declared_elsewhere");
}

// N2-declarer-nonmember: the importer's package is not a workspace member, so no installer
// reads its declaration.
#[test]
fn a_declarer_outside_the_workspace_is_refused() {
    let tool = "tools/gen/src/main.ts";
    let d = write_tree(&[
        YARN4[0],
        YARN4[1],
        YARN4[2],
        UI_PKG,
        BUTTON_JS,
        (
            "tools/gen/package.json",
            r#"{"name":"gen","dependencies":{"@acme/ui":"workspace:*"}}"#,
        ),
        (tool, &importer(SPEC_JS)),
    ]);
    let cg = graph_of(d.path());
    let r =
        serde_json::to_value(&cg.js_module_routes[&(tool.to_owned(), SPEC_JS.to_owned())].route)
            .unwrap();
    assert_eq!(r["unknown"]["reason"], "link_declarer_not_member", "{r}");
}

#[test]
fn claim_refusals() {
    for (extra, reason) in [
        // P-alias-external-parent: an installed base config is not inspected.
        (
            vec![("apps/web/tsconfig.json", r#"{"extends":"@tsconfig/node20/tsconfig.json"}"#)],
            "alias_external_parent",
        ),
        // P-alias-paths.
        (
            vec![
                ("apps/web/tsconfig.json", r#"{"compilerOptions":{"paths":{"@acme/ui/*":["./legacy/*"]}}}"#),
                ("apps/web/legacy/components/button.js", "export function Button() {}\n"),
            ],
            "alias_may_claim",
        ),
        // P-ambient-exact.
        (
            vec![(
                "apps/web/src/ambient.d.ts",
                "declare module '@acme/ui/components/button.js' { export function Button(): string; }\n",
            )],
            "ambient_claim",
        ),
        // Round-2 review: Classic substitutes `.ts` for the spelled `.js`.
        (
            vec![("apps/web/@acme/ui/components/button.ts", "export function Button() {}\n")],
            "classic_candidate",
        ),
        (
            vec![("apps/web/src/@acme/ui/components/button.js.ts", "export function Button() {}\n")],
            "classic_candidate",
        ),
    ] {
        let b = build(&extra, SPEC_JS);
        assert_eq!(b.verdict(SPEC_JS), reason, "{extra:?}");
        assert!(b.edges("Button").is_empty(), "{extra:?}");
    }
}

// --------------------------------------------------------------- controls and consumers

// The relative form of the same import is unchanged (W00 control) and a package route
// never replaces a relative answer.
#[test]
fn the_relative_control_is_unchanged() {
    let spec = "../../../packages/ui/components/button.js";
    let b = build(&[], spec);
    assert_eq!(b.edges("Button"), exact(BUTTON_JS.0, "Button"));
}

// Round-2 review (indirect consumers): a local alias of the imported package callable and a
// relative hook returning it answer as their relative forms do.
#[test]
fn indirect_consumers_answer_as_their_relative_forms() {
    let rel = "../../../packages/ui/components/button.js";
    for (shape, main, hook) in [
        (
            "alias",
            "import { Button } from 'SPEC';\nconst B = Button;\nexport function main() { return B({}); }\n",
            None,
        ),
        (
            "hook",
            "import { useB } from './hook';\nexport function main() { const b = useB(); return b({}); }\n",
            Some("import { Button } from 'SPEC';\nexport function useB() { return Button; }\n"),
        ),
    ] {
        let answer = |spec: &str| {
            let m = main.replace("SPEC", spec);
            let h = hook.map(|h| h.replace("SPEC", spec)).unwrap_or_default();
            let b = build(&[(MAIN, &m), ("apps/web/src/hook.ts", &h)], spec);
            b.edges(if shape == "alias" { "B" } else { "b" })
        };
        assert_eq!(answer(rel), exact(BUTTON_JS.0, "Button"), "{shape}");
        assert_eq!(answer(SPEC_JS), answer(rel), "{shape}");
    }
}

// S-warm-manifest (2a variant): adding `typesVersions` to the member's manifest removes the
// edge on cold builds; the cached load misses (the manifest is topology) and rebuilds. An
// unchanged rerun is a full hit and a source-only edit of the entry a partial hit, both
// agreeing with a fresh build.
#[test]
fn s_warm_manifest_cold_full_and_partial_hits_agree() {
    use crate::cpg::{CodePropertyGraph, CpgContext};
    use crate::cpg_cache::{
        compute_topology_key, load_cache_with_topology, save_cache_with_topology, CacheResult,
    };
    let main = importer(SPEC_JS);
    let d = write_tree(&[
        YARN4[0],
        YARN4[1],
        YARN4[2],
        UI_PKG,
        WEB,
        BUTTON_JS,
        (MAIN, &main),
    ]);
    let cache = tempfile::TempDir::new().unwrap();
    let edges = |cg: &crate::call_graph::CallGraph| edges_in(cg, MAIN, "Button");
    let step = |expect: &str| -> Vec<String> {
        let repo = crate::repo_loader::load_repo(d.path()).unwrap();
        let topology = compute_topology_key(&repo.file_hashes, &repo.manifest_hashes);
        let fresh = CpgContext::build_with_scope_graph_inputs(
            &repo.files,
            None,
            repo.scope_graph_inputs.as_ref(),
        );
        let fresh_edges = edges(&fresh.cpg.call_graph);
        let (kind, backed) =
            match load_cache_with_topology(&repo.file_hashes, &topology, false, cache.path()) {
                CacheResult::Hit(hit) => ("hit", Some(edges(&hit.call_graph))),
                CacheResult::PartialHit {
                    cached_call_graph,
                    cached_dfg,
                    changed_files,
                } => {
                    let inc = CodePropertyGraph::build_incremental_with_scope_graph_inputs(
                        cached_call_graph,
                        cached_dfg,
                        &changed_files,
                        &repo.files,
                        None,
                        repo.scope_graph_inputs.as_ref(),
                    );
                    ("partial", Some(edges(&inc.call_graph)))
                }
                CacheResult::Miss => ("miss", None),
            };
        assert_eq!(kind, expect);
        if let Some(backed) = backed {
            assert_eq!(backed, fresh_edges, "{kind}");
        }
        let saved = save_cache_with_topology(
            &fresh.cpg,
            &repo.file_hashes,
            &topology,
            false,
            cache.path(),
        )
        .unwrap();
        assert_eq!(saved, crate::cpg_cache::SaveOutcome::Saved);
        fresh_edges
    };
    assert_eq!(step("miss"), exact(BUTTON_JS.0, "Button"));
    assert_eq!(step("hit"), exact(BUTTON_JS.0, "Button"));
    std::fs::write(
        d.path().join(BUTTON_JS.0),
        "export function Button(props) { return 2; }\nexport function other() {}\n",
    )
    .unwrap();
    assert_eq!(step("partial"), exact(BUTTON_JS.0, "Button"));
    std::fs::write(
        d.path().join(UI_PKG.0),
        r#"{"name":"@acme/ui","typesVersions":{"*":{"*":["t/*"]}}}"#,
    )
    .unwrap();
    assert!(step("miss").is_empty());
    std::fs::write(d.path().join(UI_PKG.0), UI_PKG.1).unwrap();
    assert_eq!(step("miss"), exact(BUTTON_JS.0, "Button"));
    // A manager edit is topology too.
    std::fs::write(d.path().join(".yarnrc.yml"), "nodeLinker: pnp\n").unwrap();
    assert_eq!(step("miss"), exact(BUTTON_JS.0, "Button"));
    // A Node competitor (not an indexed file) is topology too.
    std::fs::write(d.path().join("packages/ui/components/button.json"), "{}").unwrap();
    let _ = step("miss");
}
