//! The programs of the second review round of #1125: a configuration that may send the
//! specifier elsewhere, for a reason the text shows, no longer agrees in silence.
use super::alias_review_tests::{configs, rows};
use super::alias_tests::{answer, checkout, exact, graph};

const PATH: &str = "import path from 'path';\n";
const REQUIRE: &str = "const path = require('path');\n";
const ALT: &str = "path.resolve(__dirname, 'alt')";
const UNREAD: &str = "alias_bundler_unread";
const SRC: &str = "src/x.ts";
const JEST: &str = "jest.config.js";
const MAPPER: &str = "moduleNameMapper: { '^@/(.*)$': '<rootDir>/src/$1' }";

/// `module.exports = { <fields> }` below `head`.
fn exports(head: &str, fields: &str) -> String {
    format!("{head}module.exports = {{ {fields} }};\n")
}

// jest expands `<rootDir>` with the root of the configuration that is in force.
#[test]
fn a_jest_root_is_known_only_when_nothing_unread_sets_it() {
    let base = "const base = require('./base.cjs');\n";
    let named =
        |more: &str| format!("const config = {{ {MAPPER} }};\n{more}\nmodule.exports = config;\n");
    configs(&[
        (JEST, exports("", MAPPER), "@/x", SRC),
        (JEST, exports(base, &format!("...base, {MAPPER}")), "@/x", UNREAD),
        (JEST, exports(base, &format!("{MAPPER}, ...base")), "@/x", UNREAD),
        // The own literal decides after the last spread only.
        (JEST, exports(base, &format!("...base, rootDir: '.', {MAPPER}")), "@/x", SRC),
        (JEST, exports(base, &format!("rootDir: '.', ...base, {MAPPER}")), "@/x", UNREAD),
        // The spread stands around the object with the table.
        (JEST, format!("{base}const own = {{ {MAPPER} }};\nmodule.exports = {{ ...own, ...base }};\n"), "@/x", UNREAD),
        (JEST, format!("{base}const own = {{ rootDir: '.', {MAPPER} }};\nmodule.exports = {{ ...own, ...base }};\n"), "@/x", UNREAD),
        // A spread in another setting says nothing of the root.
        (JEST, exports(base, &format!("transform: {{ ...base.transform }}, {MAPPER}")), "@/x", SRC),
        (JEST, exports("", &format!("projects: ['<rootDir>/a'], {MAPPER}")), "@/x", UNREAD),
        ("jest.config.json", r#"{"projects":["<rootDir>/a"],"moduleNameMapper":{"^@/(.*)$":"<rootDir>/src/$1"}}"#.to_owned(), "@/x", UNREAD),
        (JEST, named("config.rootDir = 'alt';"), "@/x", UNREAD),
        (JEST, named("config['rootDir'] = 'alt';"), "@/x", UNREAD),
        (JEST, named("config[process.env.KEY] = 'alt';"), "@/x", UNREAD),
        (JEST, named("config.testTimeout = 10;"), "@/x", SRC),
        // The root is an own setting of the object that holds the table.
        (JEST, exports("", &format!("globals: {{ rootDir: 'alt' }}, {MAPPER}")), "@/x", UNREAD),
        // A value without `<rootDir>` does not need it.
        (JEST, exports(&format!("{REQUIRE}{base}"), "...base, moduleNameMapper: { '^@/(.*)$': path.join(__dirname, 'src') + '/$1' }"), "@/x", UNREAD),
        (JEST, exports(&format!("{REQUIRE}{base}"), "...base, moduleNameMapper: { '^@/x$': path.join(__dirname, 'src/x') }"), "@/x", SRC),
    ]);
}

// With its own list of extensions a tool may take a file beside the certified one; the order of
// the list is not modelled, and the list alone refuses nothing.
#[test]
fn a_listed_extension_beside_the_file_refuses_an_extensionless_value() {
    let own = |list: &str| exports("", &format!("moduleFileExtensions: {list}, {MAPPER}"));
    let first = own("['js', 'json', 'ts']");
    let last = own("['ts', 'js', 'json']");
    let mock = own("['mock.js', 'ts']");
    let spread = exports(
        "const list = ['mock.js'];\n",
        &format!("moduleFileExtensions: [...list, 'ts'], {MAPPER}"),
    );
    let exact = exports("", "moduleFileExtensions: ['json', 'ts'], moduleNameMapper: { '^@/(.*)$': '<rootDir>/src/$1.ts' }");
    let vite = |more: &str| {
        format!("{PATH}export default {{ resolve: {{ {more} alias: {{ '@': path.resolve(__dirname, 'src') }} }} }};\n")
    };
    let (listed, silent) = (vite("extensions: ['.ts', '.json'],"), vite(""));
    let pushed = format!("{PATH}const config = {{ resolve: {{ alias: {{ '@': path.resolve(__dirname, 'src') }} }} }};\nconfig.resolve.extensions = ['.mock.js', '.ts'];\nexport default config;\n");
    let subscript = pushed.replace(".extensions =", "['extensions'] =");
    let computed = vite("['extensions']: ['.mock.js', '.ts'],");
    let package = r#"{"name":"x","jest":{"moduleFileExtensions":["json","ts"],"moduleNameMapper":{"^@/(.*)$":"<rootDir>/src/$1"}}}"#;
    let json = ("src/x.json", "{}");
    let stub = ("src/x.mock.js", "exports.f = 1;\n");
    let test = ("src/x.test.ts", "export {};\n");
    let types = ("src/x.d.ts", "export {};\n");
    let index = ("src/y/index.ts", "export function f() { return 1; }\n");
    let v = "vite.config.ts";
    rows(&[
        (&[(JEST, &first), json], "@/x", UNREAD),
        (&[(JEST, &last), json], "@/x", UNREAD),
        (&[(JEST, &mock), stub], "@/x", UNREAD),
        (&[(JEST, &spread), stub], "@/x", UNREAD),
        (&[("package.json", package), json], "@/x", UNREAD),
        (&[(v, &listed), json], "@/x", UNREAD),
        (&[(v, &pushed), stub], "@/x", UNREAD),
        // The list alone, a sibling it does not name, and a sibling without a list.
        (&[(JEST, &first)], "@/x", SRC),
        (&[(JEST, &first), test, types], "@/x", SRC),
        (&[(JEST, &last), stub], "@/x", SRC),
        (&[(v, &silent), json], "@/x", SRC),
        (&[(v, &subscript), stub], "@/x", SRC),
        (&[(v, &computed), stub], "@/x", SRC),
        // A value with its extension names one file.
        (&[(JEST, &exact), json], "@/x", SRC),
        // A directory: the file beside it and the ones beside its index.
        (
            &[(JEST, &mock), index, ("src/y.mock.js", "")],
            "@/y",
            UNREAD,
        ),
        (
            &[(JEST, &mock), index, ("src/y/index.mock.js", "")],
            "@/y",
            UNREAD,
        ),
        (&[(JEST, &mock), index], "@/y", "src/y/index.ts"),
    ]);
}

#[test]
fn paths_alias_keeps_its_target_with_esbuild_resolve_extensions() {
    let importer = "apps/web/src/main.ts";
    let mut actual = Vec::new();
    for list in ["['.ts', '.test.ts']", "['.test.ts', '.ts']"] {
        let esbuild = exports(
            REQUIRE,
            &format!("resolveExtensions: {list}, alias: {{ '@app/format': path.resolve(__dirname, 'src/format') }}"),
        );
        let (_d, root) = checkout(&[
            (
                "tsconfig.json",
                r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@app/format":["./src/format"]}}}"#,
            ),
            ("esbuild.config.cjs", &esbuild),
            ("src/format.ts", "export function f() { return 1 }"),
            ("src/format.test.ts", "export function f() { return 2 }"),
            (
                importer,
                "import { f } from '@app/format'\nexport const result = f()",
            ),
        ]);
        let cg = graph(&root);
        let edges: Vec<_> = exact(&cg, importer, "f")
            .into_iter()
            .flat_map(|(_, to)| to)
            .collect();
        actual.push((answer(&cg, importer, "@app/format"), edges));
    }
    let expected = ("src/format.ts".into(), vec!["src/format.ts#f".into()]);
    assert_eq!(actual, [expected.clone(), expected]);
}

// A table the reader did not read completely agrees only when `bundler_computed_alias` counts it.
#[test]
fn a_table_with_a_part_nothing_counts_refuses() {
    let next = |body: &str| {
        exports(
            REQUIRE,
            &format!("webpack(config) {{ {body} return config; }}"),
        )
    };
    let rollup = |head: &str, call: &str| {
        format!("{PATH}import alias from '@rollup/plugin-alias';\n{head}export default {{ plugins: [alias({call})] }};\n")
    };
    let vite = |head: &str, alias: &str| {
        format!("{PATH}{head}export default {{ resolve: {{ alias: {alias} }} }};\n")
    };
    let entries = format!("const entries = {{ '@': {ALT} }};\n");
    let (n, r, v) = ("next.config.js", "rollup.config.js", "vite.config.ts");
    let copy = format!("const m = {{ '@': path.resolve(__dirname, 'src') }};\nconst copy = {{ m }};\ncopy.m['@'] = {ALT};\n");
    let helper = "const { pathsToModuleNameMapper } = require('ts-jest');\nconst { compilerOptions } = require('./tsconfig.json');\n";
    configs(&[
        (n, next(&format!("const aliases = config.resolve.alias; aliases['@'] = {ALT};")), "@/x", UNREAD),
        (n, next(&format!("config.resolve.alias ??= {{ '@': {ALT} }};")), "@/x", UNREAD),
        (n, next("fill(config.resolve.alias);"), "@/x", UNREAD),
        (n, next(&format!("Object.assign(config.resolve.alias, {{ '@': {ALT} }});")), "@/x", UNREAD),
        (r, rollup(&entries, "{ entries }"), "@/x", UNREAD),
        (v, vite("", &format!("{{ '\\x40': {ALT} }}")), "@/x", UNREAD),
        // A constant that escapes through a shorthand property.
        (v, vite(&copy, "m"), "@/x", UNREAD),
        // babel reads `..$` as a regular expression, in a list of tables too.
        (".babelrc", r#"{"plugins":[["module-resolver",{"alias":[{"x$":"./alt/x"}]}]]}"#.to_owned(), "@/x", UNREAD),
        // What the text spells completely says nothing of another name.
        (n, next("config.resolve.alias.canvas = false;"), "@/x", SRC),
        (n, next("config.resolve.alias['canvas'] = false;"), "@/x", SRC),
        (n, next("config.resolve.fallback = { fs: false };"), "@/x", SRC),
        (n, next("config.resolve.alias = { ...config.resolve.alias, canvas: false };"), "@/x", SRC),
        (r, rollup("", &format!("{{ entries: {{ '~': {ALT} }} }}")), "@/x", SRC),
        (v, vite("", &format!("process.env.PROD ? {{ '~': {ALT} }} : {{}}")), "@/x", SRC),
        // ts-jest's helper maps by the tsconfig itself.
        (JEST, exports(helper, "moduleNameMapper: pathsToModuleNameMapper(compilerOptions.paths, { prefix: '<rootDir>/' })"), "@/x", SRC),
    ]);
}

// A manifest that is there and was not read may hold a table.
#[test]
fn an_unread_manifest_above_the_importer_refuses() {
    let malformed = r#"{"jest":{"moduleNameMapper":{"^@/(.*)$":"<rootDir>/alt/$1"}},}"#;
    let large = format!("{{\"name\":\"x\",\"pad\":\"{}\"}}", "x".repeat(300_000));
    rows(&[
        (&[("package.json", malformed)], "@/x", UNREAD),
        (&[("package.json", &large)], "@/x", UNREAD),
        (&[("package.json", r#"{"name":"x"}"#)], "@/x", SRC),
        // One that is not above the importer.
        (&[("alt/package.json", malformed)], "@/x", SRC),
    ]);
}
