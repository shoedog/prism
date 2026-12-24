//! Rows of the round-1 review of slice 0. The answer of each Rule F, Classic, config and
//! ambient row was read from Node 24 and TypeScript 5.9.3 on the same tree; the link rows
//! follow the package managers' documentation. A route is compared in one line of text:
//! `file:<path>`, `package:<dir>`, `external:<kind>` or `unknown:<reason>`. A row marked
//! "control" held before the fold.
use super::tests::{route_in, stats, topology, tree};
use super::JsModuleRoute;

pub(super) type File<'a> = (&'a str, &'a str);

fn text(r: &JsModuleRoute) -> String {
    let v = serde_json::to_value(r).unwrap();
    let (kind, body) = v.as_object().unwrap().iter().next().unwrap();
    let field = |k: &str| body[k].as_str().unwrap().to_owned();
    match kind.as_str() {
        "file" => format!("file:{}", field("file")),
        "in_repo_package" => format!("package:{}", field("dir")),
        "external" => format!("external:{}", field("kind")),
        _ => format!("unknown:{}", field("reason")),
    }
}

pub(super) fn at(files: &[File<'_>], importer: &str, spec: &str) -> String {
    text(&route_in(&tree(files), importer, spec))
}

/// Checks every `(what, files, importer, specifier, expected)` row and reports all misses.
pub(super) fn check(rows: &[(&str, Vec<File<'_>>, &str, &str, &str)]) {
    let misses: Vec<String> = rows
        .iter()
        .filter_map(|(what, files, importer, spec, want)| {
            let got = at(files, importer, spec);
            (got != *want).then(|| format!("{what}: `{spec}` got {got}, want {want}"))
        })
        .collect();
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

pub(super) const M: File<'static> = ("src/main.ts", "import { f } from './x';");
pub(super) const TS: &str = "export const f = 1;";
pub(super) const APP: File<'static> = (
    "package.json",
    r#"{"name":"app","dependencies":{"widget":"^1.0.0"}}"#,
);

// ---- rule F ----

#[test]
fn a_directory_specifier_reads_the_directory() {
    let both = vec![
        M,
        ("src/foo.ts", TS),
        ("src/foo/index.ts", TS),
        ("src/foo/bar.ts", TS),
    ];
    let index = vec![M, ("src/foo/index.ts", TS), ("src/foo/bar.ts", TS)];
    let file = vec![M, ("src/foo.ts", TS)];
    // Node, `node10` and `bundler` read the index; Classic reads `foo.ts` for `./foo/.`.
    let mixed = "unknown:route_ambiguous";
    check(&[
        ("slash", both.clone(), M.0, "./foo/", mixed),
        ("dot", both.clone(), M.0, "./foo/.", mixed),
        ("self", both.clone(), "src/foo/bar.ts", ".", mixed),
        ("self slash", both.clone(), "src/foo/bar.ts", "./", mixed),
        ("no dir", file, M.0, "./foo/", "unknown:no_file"),
        ("control", both, M.0, "./foo", "file:src/foo.ts"),
        (
            "control",
            index.clone(),
            M.0,
            "./foo/",
            "file:src/foo/index.ts",
        ),
        (
            "control",
            index,
            "src/foo/bar.ts",
            ".",
            "file:src/foo/index.ts",
        ),
    ]);
}

#[test]
fn files_node_loads_and_prism_does_not_index_compete() {
    let mixed = "unknown:route_ambiguous";
    let j = "{}";
    check(&[
        (
            "json beside index",
            vec![M, ("src/x.json", j), ("src/x/index.js", TS)],
            M.0,
            "./x",
            mixed,
        ),
        (
            "json beside ts",
            vec![M, ("src/x.ts", TS), ("src/x.json", j)],
            M.0,
            "./x",
            mixed,
        ),
        (
            "index.json beside index.ts",
            vec![M, ("src/x/index.ts", TS), ("src/x/index.json", j)],
            M.0,
            "./x",
            mixed,
        ),
        (
            "bare file beside js",
            vec![M, ("src/x.js", TS), ("src/x", TS)],
            M.0,
            "./x",
            mixed,
        ),
        (
            "platform file",
            vec![M, ("src/x.ts", TS), ("src/x.native.ts", TS)],
            M.0,
            "./x",
            mixed,
        ),
        (
            "control: js before json",
            vec![M, ("src/x.js", TS), ("src/x.json", j)],
            M.0,
            "./x",
            "file:src/x.js",
        ),
        (
            "control: a test file",
            vec![M, ("src/x.ts", TS), ("src/x.test.ts", TS)],
            M.0,
            "./x",
            "file:src/x.ts",
        ),
    ]);
}

#[test]
fn module_suffixes_and_a_browser_map_refuse_a_relative_file() {
    let suffixes = (
        "tsconfig.json",
        r#"{"compilerOptions":{"moduleSuffixes":[".native",""]}}"#,
    );
    let none = (
        "tsconfig.json",
        r#"{"compilerOptions":{"moduleSuffixes":[""]}}"#,
    );
    let browser = (
        "package.json",
        r#"{"name":"app","browser":{"./src/x.js":"./src/x-browser.js"}}"#,
    );
    check(&[
        (
            "suffixes",
            vec![M, suffixes, ("src/x.ts", TS)],
            M.0,
            "./x",
            "unknown:module_suffixes",
        ),
        (
            "browser map",
            vec![M, browser, ("src/x.ts", TS)],
            M.0,
            "./x",
            "unknown:browser_map",
        ),
        (
            "control: empty suffix",
            vec![M, none, ("src/x.ts", TS)],
            M.0,
            "./x",
            "file:src/x.ts",
        ),
        (
            "control: another file",
            vec![M, browser, ("src/y.ts", TS)],
            M.0,
            "./y",
            "file:src/y.ts",
        ),
    ]);
}

// ---- TypeScript Classic ----

#[test]
fn a_classic_candidate_comes_before_a_package_and_after_name_substitution() {
    let deps = (
        "package.json",
        r#"{"name":"app","workspaces":["packages/*"],"dependencies":{"reg":"^1"}}"#,
    );
    let lock = ("package-lock.json", "{}");
    let widget = ("packages/widget/package.json", r#"{"name":"widget"}"#);
    let claim = "unknown:classic_candidate";
    check(&[
        (
            "member",
            vec![M, deps, lock, widget, ("src/widget.ts", TS)],
            M.0,
            "widget",
            claim,
        ),
        (
            "js name",
            vec![M, deps, lock, ("src/reg/sub.ts", TS)],
            M.0,
            "reg/sub.js",
            claim,
        ),
        (
            "declaration for a js name",
            vec![M, deps, lock, ("src/reg/sub.d.ts", TS)],
            M.0,
            "reg/sub.js",
            claim,
        ),
        (
            "control: not in an index",
            vec![M, deps, lock, ("src/reg/index.ts", TS)],
            M.0,
            "reg",
            "external:dependency",
        ),
    ]);
}

// ---- configs and ambient declarations ----

#[test]
fn a_config_that_reaches_the_importer_claims_it() {
    let paths = r#"{"compilerOptions":{"paths":{"widget":["./shim.ts"]}}}"#;
    // A config that only reaches the importer takes no part in certificate A.
    let claim = "unknown:no_file";
    let unread = "unknown:alias_config_unread";
    let external = "external:dependency";
    let cfg = |manifest: &'static str| ("packages/cfg/package.json", manifest);
    let ext = |v: &'static str| ("tsconfig.json", v);
    let absolute = (
        "tsconfig.json",
        r#"{"compilerOptions":{"paths":{"*":["/opt/shim/*"]}}}"#,
    );
    check(&[
        (
            "include outside the config directory",
            vec![
                M,
                APP,
                (
                    "tool/tsconfig.json",
                    r#"{"include":["../src"],"compilerOptions":{"paths":{"widget":["./s.ts"]}}}"#,
                ),
            ],
            M.0,
            "widget",
            claim,
        ),
        (
            "inherited include",
            vec![
                M,
                APP,
                ("tool/tsconfig.json", r#"{"extends":"../cfg/base.json"}"#),
                (
                    "cfg/base.json",
                    r#"{"include":["../src"],"compilerOptions":{"paths":{"widget":["./s.ts"]}}}"#,
                ),
            ],
            M.0,
            "widget",
            claim,
        ),
        (
            "control: include elsewhere",
            vec![
                M,
                APP,
                (
                    "tool/tsconfig.json",
                    r#"{"include":["../lib"],"compilerOptions":{"paths":{"widget":["./s.ts"]}}}"#,
                ),
            ],
            M.0,
            "widget",
            external,
        ),
        (
            "another config name",
            vec![M, APP, ("tsconfig-build.json", paths)],
            M.0,
            "widget",
            unread,
        ),
        (
            "`tsconfig` field of an extended package",
            vec![
                M,
                APP,
                ext(r#"{"extends":"@acme/cfg"}"#),
                cfg(r#"{"name":"@acme/cfg","tsconfig":"presets/base.json"}"#),
                ("packages/cfg/presets/base.json", paths),
                ("packages/cfg/tsconfig.json", "{}"),
            ],
            M.0,
            "widget",
            unread,
        ),
        (
            "`exports` of an extended package",
            vec![
                M,
                APP,
                ext(r#"{"extends":"@acme/cfg/base"}"#),
                cfg(r#"{"name":"@acme/cfg","exports":{"./base":"./presets/base.json"}}"#),
                ("packages/cfg/presets/base.json", paths),
                ("packages/cfg/base.json", "{}"),
            ],
            M.0,
            "widget",
            unread,
        ),
        (
            "absolute target",
            vec![M, APP, absolute],
            M.0,
            "widget",
            "unknown:alias_candidate_uncertifiable",
        ),
        (
            "base URL in a skipped directory",
            vec![
                M,
                APP,
                ext(r#"{"compilerOptions":{"baseUrl":".generated"}}"#),
                (".generated/widget.ts", TS),
            ],
            M.0,
            "widget",
            "unknown:alias_candidate_uncertifiable",
        ),
        (
            "base URL with module suffixes",
            vec![
                M,
                APP,
                ext(r#"{"compilerOptions":{"baseUrl":"compat","moduleSuffixes":[".native",""]}}"#),
                ("compat/widget.native.ts", TS),
            ],
            M.0,
            "widget",
            "unknown:alias_config_option",
        ),
    ]);
}

#[test]
fn a_wildcard_or_unindexed_ambient_module_refuses_the_external_certificate() {
    check(&[
        (
            "wildcard",
            vec![
                M,
                APP,
                (
                    "src/a.d.ts",
                    "declare module 'widget/*' { export const f: 1; }",
                ),
            ],
            M.0,
            "widget/sub",
            "unknown:ambient_claim",
        ),
        (
            "skipped directory",
            vec![
                M,
                APP,
                ("tsconfig.json", "{}"),
                (
                    ".types/a.d.ts",
                    "declare module 'widget' { export const f: 1; }",
                ),
            ],
            M.0,
            "widget",
            "unknown:ambient_claim",
        ),
    ]);
}

// ---- certificate P: the link table ----

pub(super) const WEB: &str = "apps/web/src/main.ts";
pub(super) const UI: File<'static> = (
    "packages/ui/package.json",
    r#"{"name":"ui","version":"2.0.0"}"#,
);
pub(super) const NPM: File<'static> = ("package-lock.json", r#"{"lockfileVersion":3}"#);
pub(super) const PNPM: File<'static> = (
    "pnpm-workspace.yaml",
    "packages:\n  - 'packages/*'\n  - 'apps/*'\n",
);
const YARN1: File<'static> = ("yarn.lock", "# yarn lockfile v1\n");
pub(super) const YARN2: File<'static> = ("yarn.lock", "__metadata:\n  version: 8\n");
pub(super) const NM: File<'static> = (".yarnrc.yml", "nodeLinker: node-modules\n");
pub(super) const PNP: File<'static> = (".yarnrc.yml", "enableGlobalCache: true\n");
pub(super) const WS: &str = r#"{"name":"root","workspaces":["packages/*","apps/*"]}"#;

pub(super) fn web(root: &'static str, declaration: &str, extra: &[File<'static>]) -> String {
    let pkg = if declaration.is_empty() {
        r#"{"name":"web"}"#.to_owned()
    } else {
        format!(r#"{{"name":"web","dependencies":{{"ui":"{declaration}"}}}}"#)
    };
    let mut files = vec![
        (WEB, "import { f } from 'ui';"),
        ("apps/web/package.json", pkg.as_str()),
        UI,
        ("package.json", root),
    ];
    files.extend_from_slice(extra);
    at(&files, WEB, "ui")
}

#[test]
fn the_link_table_is_read_per_package_manager() {
    let link_ws = (".npmrc", "link-workspace-packages=true\n");
    let link_yaml = (
        "pnpm-workspace.yaml",
        "packages:\n  - 'packages/*'\n  - 'apps/*'\nlinkWorkspacePackages: true\n",
    );
    let limits = (
        ".yarnrc.yml",
        "nodeLinker: node-modules\nnmHoistingLimits: workspaces\n",
    );
    let opaque = (
        ".yarnrc.yml",
        "nodeLinker: node-modules\nenableTransparentWorkspaces: false\n",
    );
    let nested = (".npmrc", "install-strategy=nested\n");
    let nohoist =
        r#"{"name":"root","workspaces":{"packages":["packages/*","apps/*"],"nohoist":["**"]}}"#;
    let bare = r#"{"name":"root"}"#;
    let (yes, no) = ("package:packages/ui", "unknown:link_unproven");
    let rows: Vec<(&str, &'static str, &str, Vec<File<'static>>, &str)> = vec![
        ("workspace pnpm", bare, "workspace:*", vec![PNPM], yes),
        ("workspace yarn", WS, "workspace:^", vec![YARN2, NM], yes),
        ("workspace, no manager", WS, "workspace:*", vec![], yes),
        ("workspace npm", WS, "workspace:*", vec![NPM], no),
        ("workspace yarn 1", WS, "workspace:*", vec![YARN1], no),
        (
            "workspace alias",
            bare,
            "workspace:other@*",
            vec![PNPM],
            "unknown:link_alias",
        ),
        ("range npm", WS, "^2.0.0", vec![NPM], yes),
        ("range yarn 1", WS, "2.0.0", vec![YARN1], yes),
        ("range yarn", WS, "^2.0.0", vec![YARN2, NM], yes),
        ("range yarn opaque", WS, "^2.0.0", vec![YARN2, opaque], no),
        ("range pnpm", bare, "^2.0.0", vec![PNPM], no),
        ("range pnpm npmrc", bare, "^2.0.0", vec![PNPM, link_ws], yes),
        ("range pnpm yaml", bare, "*", vec![link_yaml], yes),
        ("range, no manager", WS, "^2.0.0", vec![], no),
        ("undeclared npm", WS, "", vec![NPM], yes),
        ("undeclared yarn 1", WS, "", vec![YARN1], yes),
        ("undeclared yarn", WS, "", vec![YARN2, NM], yes),
        ("undeclared pnp", WS, "", vec![YARN2, PNP], no),
        ("undeclared limits", WS, "", vec![YARN2, limits], no),
        ("undeclared nested", WS, "", vec![NPM, nested], no),
        ("undeclared nohoist", nohoist, "", vec![YARN1], no),
        (
            "undeclared pnpm",
            bare,
            "",
            vec![PNPM],
            "unknown:pkg_undeclared_pnpm",
        ),
        ("undeclared, no manager", WS, "", vec![], no),
        ("two lock files", WS, "", vec![NPM, YARN1], no),
    ];
    let misses: Vec<String> = rows
        .into_iter()
        .filter_map(|(what, root, decl, extra, want)| {
            let got = web(root, decl, &extra);
            (got != want).then(|| format!("{what}: got {got}, want {want}"))
        })
        .collect();
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

#[test]
fn an_override_or_a_farther_declaration_refuses_the_package() {
    let elsewhere = "unknown:pkg_declared_elsewhere";
    let over = r#"{"name":"root","workspaces":["packages/*","apps/*"],"overrides":{"ui":"1.0.0"}}"#;
    let res =
        r#"{"name":"root","workspaces":["packages/*","apps/*"],"resolutions":{"**/ui":"1.0.0"}}"#;
    assert_eq!(web(over, "^2.0.0", &[NPM]), elsewhere);
    assert_eq!(web(res, "^2.0.0", &[YARN1]), elsewhere);
    // Undeclared in `apps/web`, a registry version at the root: npm hoists that version.
    let root =
        r#"{"name":"root","workspaces":["packages/*","apps/*"],"dependencies":{"ui":"^1.0.0"}}"#;
    assert_eq!(web(root, "", &[NPM]), elsewhere);
    // A nested, non-member package.json is not installed by the workspace.
    let files = [
        ("package.json", WS),
        NPM,
        UI,
        ("apps/web/package.json", r#"{"name":"web"}"#),
        (
            "apps/web/fixture/package.json",
            r#"{"name":"fx","dependencies":{"ui":"^2.0.0"}}"#,
        ),
        ("apps/web/fixture/a.ts", "import { f } from 'ui';"),
    ];
    assert_eq!(
        at(&files, "apps/web/fixture/a.ts", "ui"),
        "unknown:link_declarer_not_member"
    );
    // Self-reference needs the package's own manifest as the nearest one.
    let own = (
        "packages/ui/package.json",
        r#"{"name":"ui","exports":{".":"./a.ts"}}"#,
    );
    let marker = ("packages/ui/src/package.json", r#"{"type":"module"}"#);
    let src = ("packages/ui/src/a.ts", "import { f } from 'ui';");
    let root = ("package.json", WS);
    let at_own = |files: &[File<'_>]| at(files, src.0, "ui");
    assert_eq!(at_own(&[root, own, src]), "package:packages/ui"); // control
    assert_eq!(at_own(&[root, own, marker, src]), "unknown:link_unproven");
}

// ---- certificate N ----

#[test]
fn the_nearest_declaration_with_a_registry_range_proves_a_dependency() {
    let app = |deps: &str| format!(r#"{{"name":"app","dependencies":{{{deps}}}}}"#);
    let one = |root: &str, inner: &str| {
        let mut files = vec![
            ("package.json", root),
            ("a/m.ts", "import x from 'widget';"),
        ];
        if !inner.is_empty() {
            files.push(("a/package.json", inner));
        }
        at(&files, "a/m.ts", "widget")
    };
    let registry = app(r#""widget":"^1.0.0""#);
    let local = app(r#""widget":"link:../../elsewhere""#);
    let types = app(r#""@types/widget":"^1.0.0""#);
    let (yes, no) = ("external:dependency", "unknown:dependency_not_registry");
    let mut misses = Vec::new();
    let mut row = |what: &str, got: String, want: &str| {
        if got != want {
            misses.push(format!("{what}: got {got}, want {want}"));
        }
    };
    row("nearest is a link", one(&registry, &local), no);
    row("types beside a link", one(&local, &types), no);
    row("control: nearest is a range", one(&local, &registry), yes);
    row("control: types only", one(&types, ""), yes);
    for (range, want) in [
        ("latest", yes),
        (">=1.2 <3 || ~4.1", yes),
        ("1.x", yes),
        ("npm:other@^1", yes),
        ("catalog:", yes),
        ("", yes),
        ("C:\\\\libs\\\\widget", no),
        ("patch:widget@npm%3A1.0.0#./w.patch", yes),
        ("jsr:^1", no),
        ("~/libs/widget", no),
    ] {
        row(
            range,
            one(&app(&format!(r#""widget":"{range}""#)), ""),
            want,
        );
    }
    let over = r#"{"name":"app","dependencies":{"widget":"^1"},"overrides":{"widget":"file:./w"}}"#;
    row("override to a path", one(over, ""), no);
    let over = r#"{"name":"app","dependencies":{"widget":"^1"},"overrides":{"widget":"^1"}}"#;
    row(
        "control: override to the declared version",
        one(over, ""),
        yes,
    );
    let browser = r#"{"name":"app","dependencies":{"widget":"^1"},"browser":{"widget":"./w.js"}}"#;
    row("browser map", one(browser, ""), "unknown:browser_map");
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

// ---- bundler configurations (owner option (b)) ----

#[test]
fn a_bundler_config_refuses_only_a_package_its_text_aliases() {
    let claim = "unknown:bundler_alias";
    let yes = "external:dependency";
    let one = |config: File<'_>| at(&[M, APP, config], M.0, "widget");
    let sub = |config: File<'_>| at(&[M, APP, config], M.0, "widget/sub");
    let mut misses = Vec::new();
    let mut row = |what: &str, got: String, want: &str| {
        if got != want {
            misses.push(format!("{what}: got {got}, want {want}"));
        }
    };
    let vite = |t: &'static str| ("vite.config.ts", t);
    row(
        "object alias",
        one(vite(
            "export default { resolve: { alias: { widget: './w.ts' } } };",
        )),
        claim,
    );
    row(
        "object alias, subpath",
        sub(vite(
            "export default { resolve: { alias: { widget: './w.ts' } } };",
        )),
        claim,
    );
    row(
        "find entry",
        one(vite(
            "export default { resolve: { alias: [{ find: 'widget', replacement: './w.ts' }] } };",
        )),
        claim,
    );
    row(
        "regular expression",
        one(vite(
            "export default { resolve: { alias: [{ find: /^widget$/, replacement: './w.ts' }] } };",
        )),
        claim,
    );
    row(
        "exact webpack key",
        one((
            "webpack.config.js",
            "module.exports = { resolve: { alias: { 'widget$': './w.js' } } };",
        )),
        claim,
    );
    row(
        "exact webpack key, subpath",
        sub((
            "webpack.config.js",
            "module.exports = { resolve: { alias: { 'widget$': './w.js' } } };",
        )),
        yes,
    );
    row(
        "assignment",
        one((
            "next.config.js",
            "module.exports = { webpack(config) { config.resolve.alias['widget'] = './w.js'; return config; } };",
        )),
        claim,
    );
    row(
        "a table behind a name",
        one(vite(
            "const table = { widget: './w.ts' }; export default { resolve: { alias: table } };",
        )),
        claim,
    );
    row(
        "jest",
        one((
            "jest.config.js",
            "module.exports = { moduleNameMapper: { '^widget$': '<rootDir>/w.js' } };",
        )),
        claim,
    );
    row(
        "jest in package.json",
        at(
            &[
                M,
                (
                    "package.json",
                    r#"{"name":"app","dependencies":{"widget":"^1"},"jest":{"moduleNameMapper":{"^widget$":"<rootDir>/w.js"}}}"#,
                ),
            ],
            M.0,
            "widget",
        ),
        claim,
    );
    row(
        "syntax error",
        one(vite("export default { resolve: { alias: { ")),
        "unknown:bundler_config_unread",
    );
    row(
        "control: another alias",
        one(vite(
            "export default { plugins: ['widget'], resolve: { alias: { '@': './src' } } };",
        )),
        yes,
    );
    row(
        "control: a config beside the importer's chain",
        one((
            "other/vite.config.ts",
            "export default { resolve: { alias: { widget: './w.ts' } } };",
        )),
        yes,
    );
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

#[test]
fn bundler_table_shapes() {
    let (claim, yes) = ("unknown:bundler_alias", "external:dependency");
    let unread = "unknown:bundler_config_unread";
    let long = format!("// {}\nexport default {{}};", "x".repeat(300_000));
    let rows: Vec<(&str, File<'_>, &str)> = vec![
        ("babelrc", (".babelrc", r#"{"plugins":[["module-resolver",{"alias":{"widget":"./w"}}]]}"#), claim),
        ("babelrc, silent", (".babelrc", r#"{"plugins":["widget"]}"#), yes),
        ("babelrc, broken", (".babelrc", "{"), unread),
        ("too long", ("vite.config.js", &long), unread),
        ("star key", ("next.config.js", "module.exports = { turbo: { resolveAlias: { 'wid*': './w' } } };"), claim),
        ("whole table assigned", ("webpack.config.js", "c.resolve.alias = { widget: './w' };"), claim),
        ("property assigned", ("webpack.config.js", "c.resolve.alias.widget = './w';"), claim),
        ("quoted holder", ("webpack.config.js", "c['alias']['widget'] = './w';"), claim),
        ("spread of a table", ("vite.config.js", "const t = { widget: 1 }; export default { resolve: { alias: { ...t } } };"), claim),
        ("array of a call", ("vite.config.js", "export default { resolve: { alias: [make('widget')] } };"), claim),
        ("rollup plugin", ("rollup.config.js", "export default { plugins: [alias({ entries: [{ find: 'widget', replacement: './w' }] })] };"), claim),
        ("rollup entries table", ("rollup.config.js", "export default { plugins: [alias({ entries: { widget: './w' } })] };"), claim),
        ("import of the package", ("vite.config.js", "import widget from 'widget'; export default { resolve: { alias: { ...t } } };"), yes),
        ("unsupported regular expression", ("jest.config.js", "module.exports = { moduleNameMapper: { '^(?!x)y': './w' } };"), claim),
        ("case-insensitive", ("vite.config.js", "export default { resolve: { alias: [{ find: /^WIDGET/i, replacement: './w' }] } };"), claim),
        // Superset's webpack.config.js: a spread in one table, loader tests and chunk names
        // elsewhere. Only the table's own expression declares entries.
        ("the rest of the file", ("webpack.config.js", "const dev = 1; module.exports = { resolve: { fallback: { fs: false, ...(dev ? { buffer: r('buffer/') } : {}) } }, module: { rules: [{ test: /.*/, include: 'widget' }] } };"), yes),
        ("arm of a spread", ("webpack.config.js", "module.exports = { resolve: { fallback: { ...(dev ? { widget: r('w') } : {}) } } };"), claim),
        ("alias of a base config", ("webpack.config.js", "const base = { entry: 'widget' }; module.exports = { resolve: { alias: { ...base.resolve.alias } } };"), yes),
        ("a function of the file", ("vite.config.js", "function t() { return { widget: './w' }; } export default { resolve: { alias: t() } };"), claim),
        ("required table", ("vite.config.js", "const t = require('widget'); module.exports = { resolve: { alias: t } };"), yes),
        ("no table", ("vite.config.js", "export default { resolve: { alias: undefined } };"), yes),
        ("command-line alias", ("vite.config.js", "opt({ alias: 'w' }); x('widget');"), yes),
    ];
    let misses: Vec<String> = rows
        .into_iter()
        .filter_map(|(what, config, want)| {
            let got = at(&[M, APP, config], M.0, "widget");
            (got != want).then(|| format!("{what}: got {got}, want {want}"))
        })
        .collect();
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

#[test]
fn workspace_protocol_shapes_and_the_walk_up() {
    let bare = r#"{"name":"root"}"#;
    let row = |decl: &str| web(bare, decl, &[PNPM]);
    assert_eq!(row("workspace:^2.0.0"), "package:packages/ui");
    assert_eq!(row("workspace:../../packages/ui"), "package:packages/ui");
    assert_eq!(row("workspace:../other"), "unknown:pkg_declared_elsewhere");
    assert_eq!(row("workspace:"), "unknown:link_unproven");
    // The root declares the member and `apps/web` does not: Node walks up to the root's
    // `node_modules`; Plug'n'Play does not.
    let root = r#"{"name":"root","dependencies":{"ui":"workspace:*"}}"#;
    assert_eq!(web(root, "", &[PNPM]), "package:packages/ui");
    let root = r#"{"name":"root","workspaces":["packages/*","apps/*"],"dependencies":{"ui":"workspace:*"}}"#;
    assert_eq!(web(root, "", &[YARN2, PNP]), "unknown:link_unproven");
    // Overrides in the pnpm manifest.
    let over = (
        "pnpm-workspace.yaml",
        "packages:\n  - 'packages/*'\n  - 'apps/*'\noverrides:\n  'a>ui@^2': 1.0.0\n",
    );
    assert_eq!(
        web(bare, "workspace:*", &[over]),
        "unknown:pkg_declared_elsewhere"
    );
}

/// `file:` on the member's own directory is a link only under npm (its `install-links`
/// setting has no effect on workspaces). yarn 1 and Yarn 2+ copy the folder and pnpm
/// hard-links its files, so the installed files are not the workspace's.
#[test]
fn a_file_dependency_links_only_under_npm() {
    let (file, link) = ("file:../../packages/ui", "link:../../packages/ui");
    let portal = "portal:../../packages/ui";
    let (yes, no) = ("package:packages/ui", "unknown:link_unproven");
    let rows: Vec<(&str, &str, &[File<'static>], &str)> = vec![
        ("npm, control", file, &[NPM], yes),
        ("yarn 1", file, &[YARN1], no),
        ("yarn 2+, Plug'n'Play", file, &[YARN2, PNP], no),
        ("yarn 2+, node-modules", file, &[YARN2, NM], no),
        ("pnpm", file, &[PNPM], no),
        ("no manager", file, &[], no),
        // The other two path protocols, where the manager has them.
        ("yarn 1 link, control", link, &[YARN1], yes),
        ("yarn 2+ link, control", link, &[YARN2, NM], yes),
        ("pnpm link, control", link, &[PNPM], yes),
        ("yarn 2+ portal, control", portal, &[YARN2, NM], yes),
        ("npm link", link, &[NPM], no),
        ("npm portal", portal, &[NPM], no),
        ("yarn 1 portal", portal, &[YARN1], no),
        ("pnpm portal", portal, &[PNPM], no),
        // Another directory stays the declaration's own refusal.
        (
            "pnpm, elsewhere",
            "file:../other",
            &[PNPM],
            "unknown:pkg_declared_elsewhere",
        ),
    ];
    let misses: Vec<String> = rows
        .into_iter()
        .filter_map(|(what, decl, extra, want)| {
            let got = web(WS, decl, extra);
            (got != want).then(|| format!("{what}: got {got}, want {want}"))
        })
        .collect();
    assert!(misses.is_empty(), "\n{}", misses.join("\n"));
}

#[test]
fn a_computed_bundler_alias_is_counted_not_refused() {
    let files = [
        M,
        ("src/n.ts", "import w from 'widget'; export const v = w;"),
        APP,
        (
            "webpack.config.js",
            "module.exports = c => { for (const p of list()) { c.resolve.alias[p] = require.resolve(p); } return c; };",
        ),
    ];
    let d = tree(&files);
    assert_eq!(
        text(&route_in(&d, "src/n.ts", "widget")),
        "external:dependency"
    );
    let r = &stats(&d)["js_module_routes"];
    assert!(r["bundler_computed_alias"].as_u64() >= Some(1), "{r:#}");
}

// ---- inventory, topology and the graph's table ----

#[cfg(unix)]
#[test]
fn an_unread_directory_or_a_linked_manifest_makes_the_inventory_incomplete() {
    use std::os::unix::fs::{symlink, PermissionsExt};
    let external = "external:dependency";
    let incomplete = "unknown:inventory_incomplete";
    let d = tree(&[M, APP, ("lib/a.txt", "x"), (".hid/a.txt", "x")]);
    let got = || text(&route_in(&d, M.0, "widget"));
    assert_eq!(got(), external); // control
    let elsewhere = tempfile::TempDir::new().unwrap();
    let manifest = elsewhere.path().join("package.json");
    std::fs::write(&manifest, r#"{"name":"widget"}"#).unwrap();
    symlink(&manifest, d.path().join(".hid/package.json")).unwrap();
    assert_eq!(got(), incomplete, "linked manifest in a skipped directory");
    std::fs::remove_file(d.path().join(".hid/package.json")).unwrap();
    symlink(elsewhere.path(), d.path().join("outside")).unwrap();
    assert_eq!(
        got(),
        incomplete,
        "a directory linked out of the repository"
    );
    std::fs::remove_file(d.path().join("outside")).unwrap();
    assert_eq!(got(), external);
    let lib = d.path().join("lib");
    std::fs::set_permissions(&lib, std::fs::Permissions::from_mode(0o000)).unwrap();
    let enforced = std::fs::read_dir(&lib).is_err();
    let route = got();
    std::fs::set_permissions(&lib, std::fs::Permissions::from_mode(0o755)).unwrap();
    if enforced {
        assert_eq!(route, incomplete, "an unreadable directory");
    }
}

#[test]
fn every_input_of_the_table_joins_the_topology() {
    let files = [M, ("src/x.ts", TS), APP];
    let mut same = Vec::new();
    for (path, body) in [
        ("vite.config.mts", "export default {};"),
        ("yarn.lock", "# yarn lockfile v1\n"),
        (".npmrc", "a=b\n"),
        (".yarnrc.yml", "nodeLinker: pnp\n"),
        ("tsconfig-base.json", "{}"),
    ] {
        let d = tree(&files);
        let before = topology(&d);
        std::fs::write(d.path().join(path), body).unwrap();
        if before == topology(&d) {
            same.push(path);
        }
    }
    // The content of a bundler config is an input too.
    let d = tree(&files);
    std::fs::write(d.path().join("vite.config.mts"), "export default {};").unwrap();
    let before = topology(&d);
    std::fs::write(d.path().join("vite.config.mts"), "export default { a: 1 };").unwrap();
    if before == topology(&d) {
        same.push("vite.config.mts bytes");
    }
    assert!(same.is_empty(), "topology did not change for {same:?}");
    // Control: other names leave the topology alone; the names a route asks about are compared
    // when a cached graph is read (`js_module_routes_current`).
    let before = topology(&d);
    for path in [
        "README.md",
        "src/notes.txt",
        "src/data.json",
        "docs/logo.svg",
    ] {
        let path = d.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(before, topology(&d), "{path:?} is no input");
    }
}

#[test]
fn a_partial_graph_keeps_no_route_table() {
    let build = || {
        let d = tree(&[M, ("src/x.ts", TS), APP]);
        let repo = crate::repo_loader::load_repo(d.path()).unwrap();
        crate::call_graph::CallGraph::build_with_scope_graph_inputs(
            &repo.files,
            repo.scope_graph_inputs.as_ref(),
        )
    };
    let mut cg = build();
    assert!(cg.js_module_route(M.0, "./x").is_some());
    cg.remove_files(&["src/x.ts".to_owned()].into());
    assert!(cg.js_module_route(M.0, "./x").is_none(), "remove_files");
    let mut cg = build();
    cg.merge(build());
    assert!(cg.js_module_route(M.0, "./x").is_none(), "merge");
}

#[test]
fn comment_round1_rollup_alias_argument() {
    let config = (
        "rollup.config.js",
        "export default { plugins: [alias(/* c */ { entries: { widget: './w' } })] };",
    );
    assert_eq!(
        at(&[M, APP, config], M.0, "widget"),
        "unknown:bundler_alias"
    );
}
