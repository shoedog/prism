//! The programs of the first review round of #1125: each one had an Exact edge to a file some
//! tool does not load, except where the row expects a file.
use super::alias_tests::{answer, checkout, exact, graph};

const X: &str = "export function f() { return 1; }\n";
const CONFIG: &str = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@/*":["./src/*"],"@app":["./src/index.ts"],"@app/*":["./src/*"]}}}"#;
const BASE: [(&str, &str); 3] = [("tsconfig.json", CONFIG), ("src/x.ts", X), ("alt/x.ts", X)];
const PATH: &str = "import path from 'path';\n";
const CONFLICT: &str = "alias_bundler_conflict";
const UNREAD: &str = "alias_bundler_unread";
const AMBIGUOUS: &str = "alias_candidate_ambiguous";
const UNCERTIFIABLE: &str = "alias_candidate_uncertifiable";

/// The answer for `spec` imported by `importer`, and the files `run` has an Exact edge to.
fn ask(files: &[(&str, &str)], importer: &str, spec: &str) -> (String, Vec<String>) {
    let main = format!("import {{ f }} from '{spec}';\nexport function run() {{ f(); }}\n");
    let mut tree = files.to_vec();
    tree.push((importer, &main));
    let (_d, root) = checkout(&tree);
    let cg = graph(&root);
    let edges = exact(&cg, importer, "f").into_iter();
    let to = edges.flat_map(|(_, to)| to).collect();
    (answer(&cg, importer, spec), to)
}

/// Rows of `(files beside BASE, specifier, answer)`; an edge exists exactly for a file.
pub(super) fn rows(rows: &[(&[(&str, &str)], &str, &str)]) {
    let mut wrong = Vec::new();
    for (files, spec, want) in rows {
        let mut tree: Vec<_> = BASE.into_iter().collect();
        tree.retain(|(p, _)| files.iter().all(|(q, _)| p != q));
        tree.extend(*files);
        let (got, to) = ask(&tree, "src/main.ts", spec);
        let edge = if want.contains('/') {
            vec![format!("{want}#f")]
        } else {
            Vec::new()
        };
        if got != *want || to != edge {
            wrong.push(format!("{spec} is {got} {to:?}, want {want}: {files:?}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// Rows of `(configuration, text, specifier, answer)`.
pub(super) fn configs(table: &[(&str, String, &str, &str)]) {
    let files: Vec<_> = table.iter().map(|(n, t, ..)| [(*n, t.as_str())]).collect();
    let table = files
        .iter()
        .zip(table)
        .map(|(f, (_, _, spec, want))| (&f[..], *spec, *want));
    rows(&table.collect::<Vec<_>>());
}

// A configuration agrees only when every alias table of the file is read completely.
#[test]
fn a_table_that_is_not_read_completely_never_agrees() {
    let v = "vite.config.ts";
    let src = "path.resolve(__dirname, 'src')";
    let alt = "path.resolve(__dirname, 'alt')";
    let vite = |head: &str, alias: &str| {
        format!("{PATH}{head}export default {{ resolve: {{ alias: {alias} }} }};\n")
    };
    let own = format!("{{ '@': {src} }}");
    let after = |more: &str| {
        format!("{PATH}const config = {{ resolve: {{ alias: {own} }} }};\n{more}\nexport default config;\n")
    };
    let jest = |more: &str| {
        format!("module.exports = {{ {more} moduleNameMapper: {{ '^@/(.*)$': '<rootDir>/src/$1' }} }};\n")
    };
    configs(&[
        (v, vite("", &own), "@/x", "src/x.ts"),
        // A key that ends in `/`, behind a name.
        (v, vite(&format!("const m = {{ '@/': {alt} + '/' }};\n"), "m"), "@/x", UNREAD),
        (v, vite("", &format!("[{{ find: '@app/', replacement: {src} + '/' }}, {{ find: '@app', replacement: {alt} }}]")), "@app/x", CONFLICT),
        // The arms of a conditional: a name of a literal is read, a call or an import is not.
        (v, vite(&format!("const dev = {{ '@': {alt} }};\n"), &format!("process.env.PROD ? {own} : dev")), "@/x", CONFLICT),
        (v, vite(&format!("const dev = {{ '@': {src} }};\n"), &format!("process.env.PROD ? {own} : dev")), "@/x", "src/x.ts"),
        (v, vite("import { dev } from './dev';\n", &format!("process.env.PROD ? {own} : dev")), "@/x", UNREAD),
        (v, vite("import { dev } from './dev';\n", &format!("process.env.PROD ? {own} : dev()")), "@/x", UNREAD),
        // A spread of something unread, before and after.
        (v, vite("import { dev } from './dev';\n", &format!("{{ ...dev, '@': {src} }}")), "@/x", UNREAD),
        (v, vite("import { dev } from './dev';\n", &format!("{{ '@': {src}, ...dev }}")), "@/x", UNREAD),
        // A change of the table after it, by assignment or through its name.
        (v, after(&format!("config.resolve.alias = {{ '@': {alt} }};")), "@/x", CONFLICT),
        (v, after(&format!("config.resolve.alias['@'] = {alt};")), "@/x", UNREAD),
        (v, after("config.resolve.alias['@'] = target();"), "@/x", UNREAD),
        (v, after("Object.assign(config.resolve.alias, target());"), "@/x", UNREAD),
        (v, vite(&format!("const m = {own};\nObject.assign(m, {{ '@': {alt} }});\n"), "m"), "@/x", UNREAD),
        (v, vite(&format!("const m = {own};\nm['@'] = {alt};\n"), "m"), "@/x", UNREAD),
        // Another table of the file.
        (v, format!("{PATH}export default {{ resolve: {{ alias: {own} }}, test: {{ alias: {{ '@': {alt} }} }} }};\n"), "@/x", CONFLICT),
        (v, format!("{PATH}import {{ alias }} from './dev';\nexport default {{ resolve: {{ alias: {own} }}, test: {{ alias }} }};\n"), "@/x", UNREAD),
        // Names of the other table forms are ordinary aliases in a map.
        (v, vite("", &format!("{{ entries: {alt}, '@': {src} }}")), "@/x", UNREAD),
        (v, vite("", &format!("{{ entries: {alt} }}")), "entries/x", "bundler_alias"),
        // A rootDir of one project is not the root of another.
        ("jest.config.js", jest(""), "@/x", "src/x.ts"),
        ("jest.config.js", jest("projects: [{ rootDir: 'alt' }],"), "@/x", UNREAD),
        ("jest.config.json", r#"{"projects":[{"rootDir":"alt","moduleNameMapper":{"^@/(.*)$":"<rootDir>/../src/$1"}}]}"#.to_owned(), "@/x", UNREAD),
        // Expressions outside the plain shapes: `\w` is not the same class in every engine.
        ("jest.config.js", "module.exports = { moduleNameMapper: { '^@/(\\\\w+)$': '<rootDir>/src/$1' } };\n".to_owned(), "@/x", UNREAD),
        // webpack's exact name says nothing of what is below it.
        ("webpack.config.js", format!("const path = require('path');\nmodule.exports = {{ resolve: {{ alias: {{ '@app$': {alt} }} }} }};\n"), "@app/x", "src/x.ts"),
        // babel's list of tables is not read; a list that does not spell the name says nothing.
        (".babelrc", r#"{"plugins":[["module-resolver",{"alias":[{"@":"./alt"}]}]]}"#.to_owned(), "@/x", UNREAD),
        (".babelrc", r#"{"plugins":[["module-resolver",{"alias":[{"~":"./alt"}]}]]}"#.to_owned(), "@/x", "src/x.ts"),
        // Rollup's plugin: an option beside `entries` may change what they name.
        ("rollup.config.js", format!("{PATH}import alias from '@rollup/plugin-alias';\nexport default {{ plugins: [alias({{ entries: {own} }})] }};\n"), "@/x", "src/x.ts"),
        ("rollup.config.js", format!("{PATH}import alias from '@rollup/plugin-alias';\nexport default {{ plugins: [alias({{ entries: {own}, customResolver }})] }};\n"), "@/x", UNREAD),
        // An unescaped `.` is any character.
        ("jest.config.js", "module.exports = { moduleNameMapper: { '^@.x$': '<rootDir>/src/x' } };\n".to_owned(), "@/x", UNREAD),
        ("jest.config.js", "module.exports = { moduleNameMapper: { '^@\\\\/(.*)$': '<rootDir>/src/$1' } };\n".to_owned(), "@/x", "src/x.ts"),
    ]);
}

// The create-vue form: `URL` imported from the module that defines the global one.
#[test]
fn url_may_be_imported_from_node_url() {
    let text = |import: &str, to: &str| {
        format!("{import}\nexport default {{ resolve: {{ alias: {{ '@': fileURLToPath(new URL('./{to}', import.meta.url)) }} }} }};\n")
    };
    let v = "vite.config.ts";
    let node = "import { fileURLToPath, URL } from 'node:url'";
    configs(&[
        (v, text(node, "src"), "@/x", "src/x.ts"),
        (
            v,
            text("import { fileURLToPath, URL } from 'url'", "src"),
            "@/x",
            "src/x.ts",
        ),
        (v, text(node, "alt"), "@/x", CONFLICT),
        (
            v,
            text(
                "import { fileURLToPath } from 'node:url'\nimport { URL } from './url'",
                "src",
            ),
            "@/x",
            UNREAD,
        ),
        (
            v,
            text(
                "import { fileURLToPath } from 'node:url'\nclass URL {}",
                "src",
            ),
            "@/x",
            UNREAD,
        ),
    ]);
}

#[test]
fn a_target_with_another_reading_refuses() {
    rows(&[
        // TypeScript gives `.mjs` to `.mts` alone, and `.ts` and `.tsx` to themselves.
        (&[("src/u.ts", X)], "@/u.mjs", UNCERTIFIABLE),
        (&[("src/u.ts", X)], "@/u.cjs", UNCERTIFIABLE),
        (&[("src/u.ts", X)], "@/u.jsx", UNCERTIFIABLE),
        (&[("src/u.tsx", X)], "@/u.jsx", "src/u.tsx"),
        (&[("src/u.tsx", X)], "@/u.js", "src/u.tsx"),
        (&[("src/u.ts", X)], "@/u.js", "src/u.ts"),
        // Node reads `config.json` before the directory `config`.
        (
            &[("src/config.json", "{}"), ("src/config/index.ts", X)],
            "@/config",
            AMBIGUOUS,
        ),
        (&[("src/x.json", "{}")], "@/x", "src/x.ts"),
        // A platform bundler takes the variant.
        (&[("src/x.web.ts", X)], "@/x", AMBIGUOUS),
        (&[("src/x.native.tsx", X)], "@/x", AMBIGUOUS),
        (
            &[("src/b/index.tsx", X), ("src/b/index.ios.tsx", X)],
            "@/b",
            AMBIGUOUS,
        ),
        (
            &[("src/b/index.tsx", X), ("src/b.android.js", X)],
            "@/b",
            AMBIGUOUS,
        ),
        (&[("src/x.website.ts", X)], "@/x", "src/x.ts"),
        // A `browser` map replaces the file or the specifier.
        (
            &[("package.json", r#"{"browser":{"./src/x.ts":"./alt/x.ts"}}"#)],
            "@/x",
            "browser_map",
        ),
        (
            &[("package.json", r#"{"browser":{"@/x":"./alt/x.ts"}}"#)],
            "@/x",
            "browser_map",
        ),
        (
            &[("package.json", r#"{"browser":{"./src/y.ts":"./alt/x.ts"}}"#)],
            "@/x",
            "src/x.ts",
        ),
    ]);
}

// C8: the hop of a certified barrel has the same competitors as a target.
#[test]
fn a_hop_with_a_competitor_gives_no_edge() {
    let lib = ("src/lib/index.ts", "export { f } from './impl';\n");
    let hop = |more: &[(&str, &str)]| {
        let mut tree = BASE.to_vec();
        tree.extend([lib, ("src/lib/impl.ts", X)]);
        tree.extend(more);
        let (got, to) = ask(&tree, "src/main.ts", "@/lib");
        assert_eq!(got, "src/lib/index.ts");
        to
    };
    assert_eq!(hop(&[]), ["src/lib/impl.ts#f"]);
    for twin in ["impl.mts", "impl.js", "impl.web.ts", "impl/index.ts"] {
        let twin = format!("src/lib/{twin}");
        assert_eq!(hop(&[(&twin, X)]), [String::new(); 0], "{twin}");
    }
    let map = r#"{"browser":{"./src/lib/impl.ts":"./alt/x.ts"}}"#;
    assert_eq!(hop(&[("package.json", map)]), [String::new(); 0]);
}

// Node falls back to the root `index` when `main` names nothing.
#[test]
fn an_absent_main_leaves_the_root_index() {
    let config = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"ui":["./src/x.ts"]}}}"#;
    let of = |manifest: &str, more: &[(&str, &str)]| {
        let mut tree = vec![
            ("tsconfig.json", config),
            ("package.json", r#"{"name":"r","workspaces":["ui"]}"#),
            ("ui/package.json", manifest),
            ("src/x.ts", X),
        ];
        tree.extend(more);
        ask(&tree, "src/main.ts", "ui").0
    };
    let absent = r#"{"name":"ui","main":"dist/index.js"}"#;
    let index = ("ui/index.js", "export function f() {}\n");
    assert_eq!(of(absent, &[index]), "alias_package_conflict");
    assert_eq!(of(absent, &[]), "src/x.ts");
    let other = r#"{"name":"ui","main":"lib.js"}"#;
    let lib = ("ui/lib.js", "export function f() {}\n");
    assert_eq!(of(other, &[lib]), "alias_package_conflict");
}

// `extends` through a workspace package: what is installed nearer than its link is another
// parent; a checkout without `node_modules` loses nothing.
#[cfg(unix)]
#[test]
fn an_installed_copy_shadows_a_workspace_parent() {
    let base = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler"}}"#;
    let app =
        r#"{"extends":"@acme/tsconfig/base.json","compilerOptions":{"paths":{"@/*":["./src/*"]}}}"#;
    let of = |copy: Option<&str>, link: bool| {
        let main = "import { f } from '@/x';\nf();\n";
        let copied = copy.map(|at| format!("{at}/node_modules/@acme/tsconfig/base.json"));
        let mut tree = vec![
            (
                "package.json",
                r#"{"name":"r","workspaces":["packages/*","apps/*"]}"#,
            ),
            (
                "packages/tsconfig/package.json",
                r#"{"name":"@acme/tsconfig","version":"1.0.0"}"#,
            ),
            ("packages/tsconfig/base.json", base),
            (
                "apps/web/package.json",
                r#"{"name":"web","devDependencies":{"@acme/tsconfig":"*"}}"#,
            ),
            ("apps/web/tsconfig.json", app),
            ("apps/web/src/x.ts", X),
            ("apps/web/src/main.ts", main),
            ("package-lock.json", r#"{"lockfileVersion":3}"#),
        ];
        if let Some(copied) = &copied {
            tree.push((copied, base));
        }
        let (_d, root) = checkout(&tree);
        if link {
            std::fs::create_dir_all(root.join("node_modules/@acme")).unwrap();
            let at = root.join("node_modules/@acme/tsconfig");
            std::os::unix::fs::symlink("../../packages/tsconfig", at).unwrap();
        }
        answer(&graph(&root), "apps/web/src/main.ts", "@/x")
    };
    let same = "apps/web/src/x.ts";
    assert_eq!(of(None, false), same);
    assert_eq!(of(None, true), same);
    assert_eq!(of(Some("apps/web"), true), "alias_config_unread");
    assert_eq!(of(Some("apps/web"), false), "alias_config_unread");
}

// A link to nothing beside the target: what it will name is not known.
#[cfg(unix)]
#[test]
fn a_dangling_link_beside_the_target_refuses() {
    let mut tree = BASE.to_vec();
    tree.push(("src/main.ts", "import { f } from '@/x';\nf();\n"));
    let (_d, root) = checkout(&tree);
    assert_eq!(answer(&graph(&root), "src/main.ts", "@/x"), "src/x.ts");
    std::os::unix::fs::symlink("../dist/x.js", root.join("src/x.js")).unwrap();
    assert_eq!(answer(&graph(&root), "src/main.ts", "@/x"), UNCERTIFIABLE);
}

// A directory linked from outside the checkout may hold the package an alias names.
#[cfg(unix)]
#[test]
fn a_package_directory_outside_the_checkout_may_carry_the_name() {
    let config = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@acme/ui":["./src/x.ts"]}}}"#;
    let mut tree = BASE.to_vec();
    tree[0].1 = config;
    tree.push(("src/main.ts", "import { f } from '@acme/ui';\nf();\n"));
    let (_d, root) = checkout(&tree);
    assert_eq!(answer(&graph(&root), "src/main.ts", "@acme/ui"), "src/x.ts");
    let (_o, outside) = checkout(&[("package.json", r#"{"name":"@acme/ui"}"#)]);
    std::fs::create_dir(root.join("packages")).unwrap();
    std::os::unix::fs::symlink(outside, root.join("packages/ui")).unwrap();
    assert_eq!(
        answer(&graph(&root), "src/main.ts", "@acme/ui"),
        "alias_package_conflict"
    );
}

// Every import the route table answers is asked before the topology is hashed, so a file that
// changes the answer ends a full cache hit whatever the import binds.
#[test]
fn every_import_kind_joins_the_cache_topology() {
    let vite = format!("{PATH}export default {{ resolve: {{ alias: {{ '@/x': path.resolve(__dirname, 'dist/x.svg') }} }} }};\n");
    for import in [
        "import { f } from '@/x';\nf();\n",
        "import * as ns from '@/x';\nns.f();\n",
        "import type { T } from '@/x';\nexport const t: T = 1;\n",
    ] {
        let mut tree = BASE.to_vec();
        tree.extend([
            ("vite.config.ts", vite.as_str()),
            ("src/main.ts", import),
            ("dist/.keep", ""),
        ]);
        let (_d, root) = checkout(&tree);
        let topology = || {
            crate::repo_loader::load_repo(&root)
                .unwrap()
                .manifest_hashes
        };
        let before = topology();
        assert_eq!(before, topology(), "{import}");
        std::fs::write(root.join("dist/x.svg"), "").unwrap();
        assert_ne!(before, topology(), "{import}");
    }
}

// A repository package is the one installed under its name only by the proof of certificate P.
#[test]
fn a_declared_package_needs_the_proof_of_its_link() {
    let config = r#"{"compilerOptions":{"module":"esnext","moduleResolution":"bundler","paths":{"@acme/ui":["../../packages/ui/src/index.ts"]}}}"#;
    let of = |app: &str, more: &[(&str, &str)]| {
        let app = format!(r#"{{"name":"web",{app}}}"#);
        let mut tree = vec![
            ("package.json", r#"{"name":"root","private":true}"#),
            (
                "packages/ui/package.json",
                r#"{"name":"@acme/ui","version":"1.0.0"}"#,
            ),
            ("packages/ui/src/index.ts", X),
            ("apps/web/package.json", app.as_str()),
            ("apps/web/tsconfig.json", config),
        ];
        tree.extend(more);
        ask(&tree, "apps/web/src/main.ts", "@acme/ui").0
    };
    let pnpm = [
        (
            "pnpm-workspace.yaml",
            "packages:\n  - 'packages/*'\n  - 'apps/*'\n",
        ),
        ("pnpm-lock.yaml", "lockfileVersion: '9.0'\n"),
    ];
    let (same, refused) = ("packages/ui/src/index.ts", "alias_declared_dependency");
    // pnpm links `workspace:` ranges; a plain range comes from the registry.
    assert_eq!(
        of(r#""dependencies":{"@acme/ui":"workspace:*"}"#, &pnpm),
        same
    );
    assert_eq!(
        of(r#""dependencies":{"@acme/ui":"^1.0.0"}"#, &pnpm),
        refused
    );
    // No lock file and no workspace: the manager is not known.
    assert_eq!(
        of(r#""devDependencies":{"@acme/ui":"^1.0.0"}"#, &[]),
        refused
    );
    // Nothing declares the name: only an installed copy in reach is another file.
    assert_eq!(of(r#""private":true"#, &pnpm), same);
    let copy = (
        "node_modules/@acme/ui/package.json",
        r#"{"name":"@acme/ui"}"#,
    );
    let copied = [pnpm[0], pnpm[1], copy];
    assert_eq!(of(r#""private":true"#, &copied), "alias_package_conflict");
}

// Each listed form, with what node gives `specifier.replace(find, replacement)` (Vite) and the
// expanded value that jest takes as the whole path.
#[test]
fn a_listed_expression_is_expanded_as_its_tool_does() {
    let vite = |find: &str, to: &str| {
        let find = find.replace('/', "\\/");
        format!("{PATH}export default {{ resolve: {{ alias: [{{ find: /{find}/, replacement: path.resolve(__dirname, '{to}') }}] }} }};\n")
    };
    let jest = |find: &str, to: &str| {
        format!("module.exports = {{ moduleNameMapper: {{ '{find}': '<rootDir>/{to}' }} }};\n")
    };
    // (expression, replacement below the repository, specifier, Vite's path, jest's path)
    let forms = [
        (
            "^@/(.*)$",
            "alt/$1",
            "@/a/x",
            Some("alt/a/x"),
            Some("alt/a/x"),
        ),
        (
            "^@/(.*?)$",
            "alt/$1",
            "@/a/x",
            Some("alt/a/x"),
            Some("alt/a/x"),
        ),
        // An unanchored lazy group is empty: the rest stays behind Vite's replacement, and
        // jest drops it.
        ("^@/(.*?)", "alt/$1", "@/a/x", Some("alt/a/x"), Some("alt")),
        ("^@/(.*?)", "alt$1", "@/a/x", Some("alta/x"), Some("alt")),
        (
            "^@/(.+)$",
            "alt/$1",
            "@/a/x",
            Some("alt/a/x"),
            Some("alt/a/x"),
        ),
        ("^@/([^/]+)$", "alt/$1", "@/x", Some("alt/x"), Some("alt/x")),
        ("^@/([^/]+)$", "alt/$1", "@/a/x", None, None),
        (
            "^@/([^/]+)",
            "alt/$1",
            "@/a/x",
            Some("alt/a/x"),
            Some("alt/a"),
        ),
        (
            "^@/([^/]+)/(.*)$",
            "alt/$1/$2",
            "@/a/x",
            Some("alt/a/x"),
            Some("alt/a/x"),
        ),
        ("^@/a", "alt/a", "@/a/x", Some("alt/a/x"), Some("alt/a")),
        // Without `^` jest's value is still the whole path; Vite's form is not read.
        ("@/(.*)", "alt/$1", "@/a/x", None, Some("alt/a/x")),
    ];
    // The table conflicts when another file stands at the path the tool computes.
    let src = [
        ("src/x.ts", X),
        ("src/a/x.ts", X),
        ("tsconfig.json", CONFIG),
    ];
    let mut wrong = Vec::new();
    for (find, to, spec, by_vite, by_jest) in forms {
        for (name, text, path) in [
            ("vite.config.ts", vite(find, to), by_vite),
            ("jest.config.js", jest(find, to), by_jest),
        ] {
            for at in ["alt/x", "alt/a/x", "alta/x", "alt/a", "alt"] {
                let file = format!("{at}.ts");
                let mut tree = src.to_vec();
                tree.extend([(name, text.as_str()), (&file, X)]);
                let got = ask(&tree, "src/main.ts", spec).0;
                // `alt$1`: the reader does not keep whether a value ends in `/`, so the path
                // below `alt` counts beside `alta/x`.
                let also = to == "alt$1" && at == "alt/a/x" && got == CONFLICT;
                if (got == CONFLICT) != (path == Some(at)) && !also {
                    wrong.push(format!("{name} {find} {spec} with {file}: {got}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

// jest searches a key anywhere in the specifier and takes its value as the whole path, so `^` may
// be missing there: the same search decides what a key claims. Other tools keep what stands
// before the match, and such an expression is not read.
#[test]
fn a_jest_key_without_an_anchor_claims_wherever_it_matches() {
    let deep = ("src/src/x.ts", X);
    let jest = |entries: &str| {
        format!("const config = {{ rootDir: '.', moduleNameMapper: {{ {entries} }} }};\nexport default config;\n")
    };
    let vite = format!("{PATH}export default {{ resolve: {{ alias: [{{ find: /src\\/(.*)/, replacement: path.resolve(__dirname, 'src/src/$1') }}] }} }};\n");
    for (name, text, spec, want) in [
        // cal.com, apps/api/v2/jest.config.ts.
        (
            "jest.config.ts",
            jest("'@/(.*)': '<rootDir>/src/$1', 'test/(.*)': '<rootDir>/test/$1'"),
            "@/x",
            "src/x.ts",
        ),
        // The middle of another alias: the key names another file, or the same.
        (
            "jest.config.ts",
            jest("'src/(.*)': '<rootDir>/src/$1'"),
            "@app/src/x",
            CONFLICT,
        ),
        (
            "jest.config.ts",
            jest("'src/(.*)': '<rootDir>/src/src/$1'"),
            "@app/src/x",
            "src/src/x.ts",
        ),
        // No match anywhere: the key says nothing.
        (
            "jest.config.ts",
            jest("'lib/(.*)': '<rootDir>/alt/$1'"),
            "@app/src/x",
            "src/src/x.ts",
        ),
        ("vite.config.ts", vite, "@app/src/x", UNREAD),
    ] {
        rows(&[(&[(name, &text), deep], spec, want)]);
    }
    // ECMAScript's `\W` holds a letter beyond ASCII, this crate's does not.
    let text = format!("{PATH}export default {{ resolve: {{ alias: [{{ find: /^@\\/\\W$/, replacement: path.resolve(__dirname, 'alt/x') }}] }} }};\n");
    let letter = ("src/\u{e9}.ts", X);
    rows(&[(&[("vite.config.ts", &text), letter], "@/\u{e9}", UNREAD)]);
}

// Known limit, as before this lane: a relative import and the merged paths lane (one owning
// `node` config) take their first candidate and do not see these competitors.
#[test]
fn known_limit_older_lanes_ignore_a_competitor() {
    let node = r#"{"compilerOptions":{"module":"commonjs","moduleResolution":"node","paths":{"@/*":["./src/*"]}},"include":["src"]}"#;
    let map = r#"{"browser":{"./src/x.ts":"./alt/x.ts"}}"#;
    for (more, to, file) in [
        (("package.json", map), "x", "src/x.ts"),
        (("src/x.web.ts", X), "x", "src/x.ts"),
        (("src/x.mts", X), "x", "src/x.ts"),
        (("src/config.json", "{}"), "config", "src/config/index.ts"),
    ] {
        let mut tree = BASE.to_vec();
        tree[0].1 = node;
        tree.extend([("src/config/index.ts", X), more]);
        let edge = [format!("{file}#f")];
        for spec in [format!("./{to}"), format!("@/{to}")] {
            assert_eq!(
                ask(&tree, "src/main.ts", &spec).1,
                edge,
                "{spec} {}",
                more.0
            );
        }
    }
}
