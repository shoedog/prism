//! The readers behind certificate A, branch by branch: how each tool matches a key of its alias
//! table, which values are read, and what a package manifest names beside the alias. An answer
//! `src/x.ts` was checked against the rule of the tool named (its source or documentation) and
//! against TypeScript 5.9.3; every other row is a refusal.
use super::alias_tests::{answer, checkout, exact, graph};

const X: &str = "export function f() { return 1; }\n";
const TSCONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@/*":["./src/*"],"app/*":["./src/*"],"@apple/*":["./src/*"]}},"include":["src"]}"#;
const SRC: &str = "src/x.ts";
const CONFLICT: &str = "alias_bundler_conflict";
const UNREAD: &str = "alias_bundler_unread";
const PATH: &str = "import path from 'path';\n";
const REQUIRE: &str = "const path = require('path');\n";
const URL: &str = "import { fileURLToPath } from 'node:url';\n";

/// What the certificate says of `spec` imported by `src/main.ts` beside `files`.
fn says(files: &[(&str, &str)], spec: &str) -> String {
    let main = format!("import {{ f }} from '{spec}';\nexport function run() {{ f(); }}\n");
    let mut tree = vec![
        ("tsconfig.json", TSCONFIG),
        ("src/x.ts", X),
        ("alt/x.ts", X),
        ("src/main.ts", main.as_str()),
    ];
    tree.extend(files);
    let (_d, root) = checkout(&tree);
    let cg = graph(&root);
    let got = answer(&cg, "src/main.ts", spec);
    let edge = exact(&cg, "src/main.ts", "f");
    let want: &[String] = &[format!("{got}#f")];
    let want = if got == SRC { want } else { &[] };
    assert_eq!(edge, [("run".to_owned(), want.to_vec())], "{files:?}");
    got
}

/// Rows of `(configuration file, text, specifier, answer)`.
fn table(rows: &[(&str, String, &str, &str)]) {
    let mut wrong = Vec::new();
    for (name, text, spec, want) in rows {
        let got = says(&[(name, text)], spec);
        if got != *want {
            wrong.push(format!("{name}: {spec} is {got}, want {want}:\n{text}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// `export default { resolve: { alias: <alias> } }` below `head`.
fn vite(head: &str, alias: &str) -> String {
    format!("{head}export default {{ resolve: {{ alias: {alias} }} }};\n")
}

/// One entry `'@': <value>` of a vite configuration.
fn value(head: &str, value: &str) -> String {
    vite(head, &format!("{{ '@': {value} }}"))
}

/// A directory of the repository as a configuration spells it.
fn at(path: &str) -> String {
    format!("path.resolve(__dirname, '{path}')")
}

// The tools disagree on what a key matches and on which of two matching entries wins, so every
// reading counts (the table in `bundler/alias.rs`).
#[test]
fn an_entry_only_some_tools_match_hides_no_other() {
    let (src, alt) = (at("src"), at("alt"));
    let two = |a: &str, x: &str, b: &str, y: &str| {
        vite(PATH, &format!("{{ '{a}': {}, '{b}': {} }}", at(x), at(y)))
    };
    let turbo = |entries: &str| {
        format!("{REQUIRE}module.exports = {{ turbopack: {{ resolveAlias: {{ {entries} }} }} }};\n")
    };
    let babel = |alias: &str| {
        format!("{REQUIRE}module.exports = {{ plugins: [['module-resolver', {{ alias: {alias} }}]] }};\n")
    };
    let find = |f: &str, r: &str| {
        vite(
            &format!("{PATH}{URL}"),
            &format!("[{{ find: {f}, replacement: {r} }}]"),
        )
    };
    let folder = |p: &str| format!("fileURLToPath(new URL('./{p}/', import.meta.url))");
    let v = "vite.config.ts";
    let rows = [
        // Vite compares a string key literally: these first keys are inert there.
        (v, two("@/*", "src/*", "@", "alt"), "@/x", CONFLICT),
        (v, two("@/x$", "src/x", "@", "alt"), "@/x", CONFLICT),
        (v, two("@/", "src", "@", "alt"), "@/x", CONFLICT),
        (v, two("@/*", "src/*", "@", "src"), "@/x", SRC),
        // In webpack they match.
        (
            "webpack.config.js",
            vite(REQUIRE, &format!("{{ '@/*': {} }}", at("src/*"))),
            "@/x",
            SRC,
        ),
        (
            "webpack.config.js",
            vite(REQUIRE, &format!("{{ '@/*': {} }}", at("alt/*"))),
            "@/x",
            CONFLICT,
        ),
        // esbuild takes the longest key, Turbopack reads `@` as that one name.
        (
            "esbuild.config.js",
            format!(
                "{REQUIRE}module.exports = {{ alias: {{ '@': {src}, '@/x': {} }} }};\n",
                at("alt/x")
            ),
            "@/x",
            CONFLICT,
        ),
        (
            "next.config.js",
            turbo(&format!("'@': {src}, '@/*': {}", at("alt/*"))),
            "@/x",
            CONFLICT,
        ),
        // babel's module-resolver reads `^..` and `..$` as regular expressions.
        (
            "babel.config.js",
            babel("{ '^@/(.+)$': './alt/\\\\1' }"),
            "@/x",
            UNREAD,
        ),
        (
            "babel.config.js",
            babel(&format!("{{ 'x$': {} }}", at("alt/x"))),
            "@/x",
            UNREAD,
        ),
        (
            "babel.config.js",
            babel(&format!("{{ '^~(.*)$': './alt', '@': {src} }}")),
            "@/x",
            SRC,
        ),
        (
            "babel.config.js",
            babel(&format!("[{{ '@': {src} }}]")),
            "@/x",
            UNREAD,
        ),
        // An array is read in order by its tools; the contract asks for no order.
        (
            v,
            vite(
                PATH,
                &format!(
                    "[{{ find: '@', replacement: {src} }}, {{ find: '@/x', replacement: {} }}]",
                    at("alt/x")
                ),
            ),
            "@/x",
            CONFLICT,
        ),
        (
            v,
            vite(
                PATH,
                &format!(
                    "[{{ find: '@/x$', replacement: {} }}, {{ find: '@', replacement: {alt} }}]",
                    at("src/x")
                ),
            ),
            "@/x",
            CONFLICT,
        ),
        // A `URL` keeps the final slash that `path.resolve` drops: both joins count.
        (v, find("/^@\\//", &folder("src")), "@/x", SRC),
        (v, find("/^@\\//", &folder("alt")), "@/x", CONFLICT),
        (v, find("/^@/", &at("src")), "@/x", SRC),
        // `String.replace` keeps `$2` as text when there is no second group.
        (v, find("/^@\\/(.*)$/", &at("src/$1$2")), "@/x", UNREAD),
        // `@app` is no prefix of `@apple/x`.
        (v, two("@app", "alt", "@", "alt"), "@apple/x", SRC),
        // The last of two equal keys holds.
        (v, two("@", "src", "@", "alt"), "@/x", CONFLICT),
        (v, two("@", "src", "@", "src"), "@/x", SRC),
    ];
    table(&rows);
}

#[test]
fn a_replacement_is_read_only_through_its_one_binding() {
    let v = "vite.config.ts";
    let src = at("src");
    let rows = [
        (v, vite(PATH, &format!("({{ '@': {src} }} satisfies Record<string, string>)")), "@/x", SRC),
        (v, vite(PATH, &format!("{{ '@': {} }} as Record<string, string>", at("alt"))), "@/x", CONFLICT),
        // `require`, whole and destructured, with and without another local name.
        (v, value(REQUIRE, &src), "@/x", SRC),
        (v, value(REQUIRE, &at("alt")), "@/x", CONFLICT),
        (v, value("const { resolve } = require('path');\n", "resolve(__dirname, 'src')"), "@/x", SRC),
        (v, value("const { resolve } = require('path');\n", "resolve(__dirname, 'alt')"), "@/x", CONFLICT),
        (v, value("const { resolve: to } = require('node:path');\n", "to(__dirname, 'src')"), "@/x", SRC),
        (v, value("const { dirname: resolve } = require('path');\n", "resolve(__dirname, 'src')"), "@/x", UNREAD),
        (v, value("const { resolve } = require('./tools');\n", "resolve(__dirname, 'src')"), "@/x", UNREAD),
        (v, value("", "require('path').resolve(__dirname, 'src')"), "@/x", SRC),
        // A function the file does not bind, binds twice, or gets from a call.
        (v, value("", "resolve(__dirname, 'src')"), "@/x", UNREAD),
        (v, value("", &src), "@/x", UNREAD),
        (v, value("import { resolve } from 'path';\nfunction g(resolve) { return resolve; }\n", "resolve(__dirname, 'src')"), "@/x", UNREAD),
        (v, value("", "require('./paths')('src')"), "@/x", UNREAD),
        (v, format!("export default (path) => ({{ resolve: {{ alias: {{ '@': {src} }} }} }});\n"), "@/x", UNREAD),
        (v, value(&format!("{PATH}const names = ['a'].map(path => path + '/');\n"), &src), "@/x", UNREAD),
        ("vite.config.js", value(&format!("{PATH}function g(path = 'a') {{ return path; }}\n"), &src), "@/x", UNREAD),
        // A base written twice.
        (v, value(&format!("{PATH}let root = '.';\nroot = path.resolve(__dirname, 'alt');\n"), "path.resolve(root, 'src')"), "@/x", UNREAD),
        (v, value(&format!("{PATH}const root = __dirname;\nfunction g() {{ const root = '/'; return root; }}\n"), "path.resolve(root, 'src')"), "@/x", UNREAD),
        // The parts after the base are literals.
        (v, value(PATH, "path.resolve(__dirname, `src`)"), "@/x", SRC),
        (v, value(PATH, "path.resolve(__dirname, process.env.SRC)"), "@/x", UNREAD),
        (v, value(URL, "fileURLToPath(new URL('file:///srv/src'))"), "@/x", UNREAD),
    ];
    table(&rows);
}

#[test]
fn an_entry_is_read_only_in_a_listed_form() {
    let v = "vite.config.ts";
    let (src, alt) = (at("src"), at("alt"));
    let member = |more: &str| {
        vite(
            PATH,
            &format!("[{{ find: '@', replacement: {src}{more} }}]"),
        )
    };
    let app = |p: &str| vite(&format!("{PATH}const app = {};\n", at(p)), "{ app }");
    let test = "const test = process.env.VITEST;\n";
    let rows = [
        (v, format!("{PATH}const alias = {{ '@': {src} }};\nexport default {{ resolve: {{ alias }} }};\n"), "@/x", SRC),
        (v, format!("{PATH}const alias = {{ '@': {alt} }};\nexport default {{ resolve: {{ alias }} }};\n"), "@/x", CONFLICT),
        (v, app("src"), "app/x", SRC),
        (v, app("alt"), "app/x", CONFLICT),
        (v, vite(PATH, &format!("{{ get '@'() {{ return {alt}; }} }}")), "@/x", UNREAD),
        (v, vite(PATH, &format!("{{ ['@']: {src} }}")), "@/x", UNREAD),
        (v, vite(PATH, &format!("{{ 1: {alt}, '@': {src} }}")), "@/x", UNREAD),
        (v, member(""), "@/x", SRC),
        (v, member(", customResolver: () => null"), "@/x", UNREAD),
        ("webpack.config.js", vite(REQUIRE, &format!("[{{ name: '@', alias: {src}, onlyModule: true }}]")), "@/x", UNREAD),
        (v, vite(PATH, &format!("[{{ find: /^@/u, replacement: {src} }}]")), "@/x", UNREAD),
        // Either arm may be the table.
        (v, vite(&format!("{PATH}{test}"), &format!("test ? {{ '@': {alt} }} : {{ '@': {src} }}")), "@/x", CONFLICT),
        (v, vite(&format!("{PATH}{test}"), &format!("test ? {{ '@': {src} }} : {{ '@': {src} }}")), "@/x", SRC),
    ];
    table(&rows);
}

#[test]
fn jest_values_start_at_its_root_dir() {
    let js = |head: &str, more: &str, to: &str| {
        format!("{head}module.exports = {{ {more}moduleNameMapper: {{ '^@/(.*)$': '{to}' }} }};\n")
    };
    let json = |more: &str, to: &str| {
        format!(r#"{{ {more}"moduleNameMapper": {{ "^@/(.*)$": "{to}" }} }}"#)
    };
    let package = |to: &str| format!(r#"{{ "name": "root", "jest": {} }}"#, json("", to));
    let (j, n) = ("jest.config.js", "jest.config.json");
    let rows = [
        (j, js("", "", "<rootDir>/src/$1"), "@/x", SRC),
        (j, js("", "", "<rootDir>/alt/$1"), "@/x", CONFLICT),
        (j, js("", "rootDir: 'src', ", "<rootDir>/$1"), "@/x", SRC),
        (j, js("", "rootDir: 'alt', ", "<rootDir>/$1"), "@/x", CONFLICT),
        (j, js("", "rootDir: __dirname, ", "<rootDir>/src/$1"), "@/x", SRC),
        (j, js("const rootDir = 'alt';\n", "rootDir, ", "<rootDir>/$1"), "@/x", UNREAD),
        (j, js("const base = { rootDir: 'src' };\n", "rootDir: 'alt', ", "<rootDir>/$1"), "@/x", UNREAD),
        (n, json(r#""rootDir": "src", "#, "<rootDir>/$1"), "@/x", SRC),
        (n, json(r#""rootDir": "alt", "#, "<rootDir>/$1"), "@/x", CONFLICT),
        ("package.json", package("<rootDir>/src/$1"), "@/x", SRC),
        ("package.json", package("<rootDir>/alt/$1"), "@/x", CONFLICT),
        // Group 10 of one group is empty in jest; two digits are not read.
        (j, js("", "", "<rootDir>/src/$10"), "@/x", UNREAD),
        // A look-ahead is not read, so it may match.
        (n, r#"{ "moduleNameMapper": { "^@/(?!y)(.*)$": "<rootDir>/alt/$1", "^@/(.*)$": "<rootDir>/src/$1" } }"#.to_owned(), "@/x", UNREAD),
        // The directory itself stands for its `index` or its manifest.
        (j, "module.exports = { moduleNameMapper: { '^@/x$': '<rootDir>' } };\n".to_owned(), "@/x", CONFLICT),
        (j, js("", "", "<rootDir>/node_modules/lodash/$1"), "@/x", UNREAD),
        (n, "{ \"moduleNameMapper\": { ".to_owned(), "@/x", UNREAD),
    ];
    table(&rows);
}

/// `<rootDir>/node_modules/@acme/core` is the workspace package only through its link.
#[cfg(unix)]
#[test]
fn a_jest_value_through_a_workspace_link_names_the_package() {
    let config = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@acme/core/*":["./packages/core/src/*"]}}}"#;
    let answer_of = |to: &str| {
        let jest = format!("module.exports = {{ moduleNameMapper: {{ '^@acme/core/(.*)$': '<rootDir>/node_modules/@acme/core/{to}/$1' }} }};\n");
        let (_d, root) = checkout(&[
            ("tsconfig.json", config),
            ("jest.config.js", &jest),
            (
                "package.json",
                r#"{"name":"root","workspaces":["packages/*"]}"#,
            ),
            ("packages/core/package.json", r#"{"name":"@acme/core"}"#),
            ("packages/core/src/x.ts", X),
            ("packages/core/old/x.ts", X),
            ("node_modules/@acme/.keep", ""),
            ("src/main.ts", "import { f } from '@acme/core/x';\nf();\n"),
        ]);
        let link = root.join("node_modules/@acme/core");
        std::os::unix::fs::symlink("../../packages/core", link).unwrap();
        answer(&graph(&root), "src/main.ts", "@acme/core/x")
    };
    assert_eq!(answer_of("src"), "packages/core/src/x.ts");
    assert_eq!(answer_of("old"), CONFLICT);
}

// The alias `@acme/core/*` -> `packages/core/src/*` beside what the manifest of the package
// `@acme/core` names for the same specifier. A row is a refusal exactly when TypeScript, asked
// without the alias and with the package linked, answers another file.
#[test]
fn a_manifest_that_names_another_file_refuses() {
    let config = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@acme/core/*":["./packages/core/src/*"]}}}"#;
    let (same, other) = ("packages/core/src/x.ts", "alias_package_conflict");
    let rows = [
        (r#""main":"./lib/index.js""#, same),
        // `exports`: exact keys, arrays, `null`, one star, a folder, and a string for `.` alone.
        (r#""exports":{"./x":"./src/x.ts"}"#, same),
        (
            r#""exports":{"./x":{"types":"./src/x.ts","default":"./lib/x.ts"}}"#,
            other,
        ),
        (r#""exports":{"./x":["./lib/x.ts","./src/x.ts"]}"#, other),
        (r#""exports":{"./x":null}"#, same),
        (r#""exports":{"./*":"./src/*.ts"}"#, same),
        (r#""exports":{"./*":"./lib/*.ts"}"#, other),
        (
            r#""exports":{"./*.css":"./lib/*.ts","./*":"./src/*.ts"}"#,
            same,
        ),
        (r#""exports":{"./":"./src/"}"#, same),
        (r#""exports":{"./y/":"./lib/","./*":"./src/*.ts"}"#, same),
        (r#""exports":"./lib/x.ts""#, same),
        // `typesVersions`: an exact path and a star.
        (r#""typesVersions":{"*":{"x":["./src/x.ts"]}}"#, same),
        (r#""typesVersions":{"*":{"x":["./lib/x.ts"]}}"#, other),
        (r#""typesVersions":{"*":{"*":["src/*"]}}"#, same),
        (r#""typesVersions":{"*":{"*":["lib/*"]}}"#, other),
        (r#""typesVersions":{"*":{"y":["./lib/x.ts"]}}"#, same),
    ];
    let mut wrong = Vec::new();
    for importer in ["app/main.ts", "packages/core/src/main.ts"] {
        for (fields, want) in rows {
            let manifest = format!(r#"{{"name":"@acme/core",{fields}}}"#);
            let (_d, root) = checkout(&[
                ("tsconfig.json", config),
                (
                    "package.json",
                    r#"{"name":"root","workspaces":["packages/*"]}"#,
                ),
                ("packages/core/package.json", &manifest),
                ("packages/core/src/x.ts", X),
                ("packages/core/lib/x.ts", X),
                (importer, "import { f } from '@acme/core/x';\nf();\n"),
            ]);
            let got = answer(&graph(&root), importer, "@acme/core/x");
            if got != want {
                wrong.push(format!("{importer}: {got}, want {want}: {fields}"));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    // The plain subpath of a package without `exports`.
    let (_d, root) = checkout(&[
        ("tsconfig.json", config),
        ("packages/core/package.json", r#"{"name":"@acme/core"}"#),
        ("packages/core/src/x.ts", X),
        ("packages/core/x.ts", X),
        ("app/main.ts", "import { f } from '@acme/core/x';\nf();\n"),
    ]);
    assert_eq!(answer(&graph(&root), "app/main.ts", "@acme/core/x"), other);
}

#[test]
fn a_target_is_one_source_below_the_config() {
    let of = |paths: &str, spec: &str, files: &[(&str, &str)]| {
        let config = format!(
            r#"{{"compilerOptions":{{"module":"esnext","moduleResolution":"bundler","paths":{paths}}}}}"#
        );
        let main = format!("import {{ f }} from '{spec}';\nf();\n");
        let mut tree = vec![
            ("tsconfig.json", config.as_str()),
            ("src/x.ts", X),
            ("src/main.ts", main.as_str()),
        ];
        tree.extend(files);
        let (_d, root) = checkout(&tree);
        answer(&graph(&root), "src/main.ts", spec)
    };
    let got = of(r#"{"@/*":["${configDir}/src/*"]}"#, "@/x", &[]);
    assert_eq!(got, "alias_config_unread");
    // The repository root as target: `<root>.ts` beside it is not in the repository.
    let got = of(r#"{"~":["."]}"#, "~", &[("index.ts", X)]);
    assert_eq!(got, "alias_candidate_uncertifiable");
    // `baseUrl` answers for a name that no `paths` key matches.
    let config = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","baseUrl":".","paths":{"@/*":["./src/*"]}}}"#;
    let got = of("{}", "src/x", &[("tsconfig.json", config)]);
    assert_eq!(got, "alias_base_url");
    // An alias on a directory that holds only a declaration or data of the module.
    let vite = value(PATH, &at("types"));
    for file in ["types/x.d.ts", "types/x.json"] {
        let got = of(
            r#"{"@/*":["./src/*"]}"#,
            "@/x",
            &[("vite.config.ts", &vite), (file, "{}")],
        );
        assert_eq!(got, CONFLICT, "{file}");
    }
}

// Known limit 1: the callable behind a certified barrel is an input of a referenced project.
#[test]
fn a_referenced_project_is_counted_by_its_inputs() {
    let options = r#""compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@app/b":["./src/b.ts"]}}"#;
    let composite = r#""compilerOptions":{"composite":true,"outDir":"dist"}"#;
    let count = |references: &str, project: &str| {
        let app = format!(r#"{{{options},"references":{references}}}"#);
        let (_d, root) = checkout(&[
            ("app/tsconfig.json", &app),
            ("app/src/b.ts", "export { f } from '../../ref/src/impl';\n"),
            ("app/src/main.ts", "import { f } from '@app/b';\nf();\n"),
            ("ref/tsconfig.json", project),
            ("ref/src/impl.ts", X),
        ]);
        let v = crate::navigation::queries::call_stats(&graph(&root))["js_module_routes"].clone();
        assert_eq!(v["proof"]["alias"], 1, "{v:#}");
        v["alias_reference_output"].as_u64().unwrap()
    };
    let one = r#"[{"path":"../ref"}]"#;
    let project = |more: &str| format!("{{{composite}{more}}}");
    // Without `files` and `include` a project holds every source below it.
    assert_eq!(count(one, &project("")), 1);
    assert_eq!(count(one, &project(r#","include":["src"]"#)), 1);
    assert_eq!(
        count(
            one,
            &project(r#","include":["src"],"exclude":["src/impl.ts"]"#)
        ),
        0
    );
    assert_eq!(count(one, &project(r#","include":["test"]"#)), 0);
    // A project that is not there, one named twice, and two that name each other.
    assert_eq!(count(r#"[{"path":"../gone"}]"#, &project("")), 0);
    assert_eq!(
        count(
            r#"[{"path":"../ref"},{"path":"../ref/tsconfig.json"}]"#,
            &project("")
        ),
        1
    );
    assert_eq!(
        count(one, &project(r#","references":[{"path":"../app"}]"#)),
        1
    );
}

/// Imported props are bound through a relative import and not through a certified alias.
#[test]
fn props_are_not_matched_through_a_certified_alias() {
    let matches = |spec: &str| {
        let main = format!("import {{ f }} from '{spec}';\nf({{ a: 1 }});\n");
        let (_d, root) = checkout(&[
            ("tsconfig.json", TSCONFIG),
            ("src/x.ts", "export function f(p) { return p.a; }\n"),
            ("src/main.ts", &main),
        ]);
        let repo = crate::repo_loader::load_repo(&root).unwrap();
        let cg = graph(&root);
        let mut sites = cg.calls.values().flatten().filter(|s| s.callee_name == "f");
        let site = sites.next().unwrap();
        let resolved = cg.resolve_call_site_full(site).resolved;
        let [one] = &resolved[..] else {
            panic!("{spec}: {resolved:?}")
        };
        cg.js_ts_props_export_matches(site, one.target, &repo.files["src/x.ts"])
    };
    assert!(matches("./x"));
    assert!(!matches("@/x"));
}

/// The JSX twin: the props of an element are bound through both (#1256).
#[test]
fn props_of_a_jsx_element_are_matched_through_a_certified_alias() {
    let matches = |spec: &str| {
        let main = format!(
            "import {{ F }} from '{spec}';\nexport function run() {{ return <F a={{1}} />; }}\n"
        );
        let (_d, root) = checkout(&[
            ("tsconfig.json", TSCONFIG),
            ("src/x.tsx", "export function F(p) { return p.a; }\n"),
            ("src/main.tsx", &main),
        ]);
        let repo = crate::repo_loader::load_repo(&root).unwrap();
        let cg = graph(&root);
        let mut sites = cg.calls.values().flatten().filter(|s| s.callee_name == "F");
        let site = sites.next().unwrap();
        assert!(site.jsx_element);
        let resolved = cg.resolve_call_site_full(site).resolved;
        let [one] = &resolved[..] else {
            panic!("{spec}: {resolved:?}")
        };
        cg.js_ts_props_export_matches(site, one.target, &repo.files["src/x.tsx"])
    };
    assert!(matches("./x"));
    assert!(matches("@/x"));
}
