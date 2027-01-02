//! Certificate E through the call edge: each form of use of the name, and the `super.m()` walk,
//! which does not take a package row. The trees are those of `entry_tests`.

use super::alias_tests::{exact, graph};
use super::entry_tests::{answer, base, key, tree, Change, F, FORMAT, MAIN, PKG, SPEC, TSX};
use crate::resolution::ResolutionConfidence;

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
    assert_eq!(targets(MAIN, &named, &conflict, "f"), Vec::<String>::new());
    // A hop through a package name is not followed.
    let through = "export { f } from '@acme/ui/other';\n";
    let change = [(FORMAT, through), ("packages/ui/other.ts", F)];
    assert_eq!(targets(MAIN, &named, &change, "f"), Vec::<String>::new());
}

/// The walk to a written member (`Q.f()`, #985) follows relative hops on its own, so an entry of a
/// workspace package proves nothing for it.
#[test]
fn a_member_of_a_package_value_is_not_exact() {
    let value = "export const Q = { f: () => 1 };\n";
    let of = |spec: &str| {
        let main = format!("import {{ Q }} from '{spec}';\nexport function run() {{ Q.f(); }}\n");
        targets(MAIN, &main, &[(FORMAT, value)], "f")
    };
    assert_eq!(of(SPEC), Vec::<String>::new());
    assert_eq!(of("../../../packages/ui/format"), [format!("{FORMAT}#f")]);
}

/// The walk behind an entry has the bound of the alias tables, and the rule about rivals holds at
/// its last step too.
#[test]
fn a_package_entry_reaches_through_the_longer_walk() {
    let named = format!("import {{ f }} from '{SPEC}';\nexport function run() {{ f(); }}\n");
    let (a, b, c) = ("packages/ui/a.ts", "packages/ui/b.ts", "packages/ui/c.ts");
    let (d, e) = ("packages/ui/d.ts", "packages/ui/e.ts");
    let (to_a, to_b) = ("export * from './a';\n", "export { f } from './b';\n");
    let (to_c, to_d) = ("export * from './c';\n", "export { f } from './d';\n");
    let four = [(FORMAT, to_a), (a, to_b), (b, to_c), (c, F)];
    assert_eq!(targets(MAIN, &named, &four, "f"), [format!("{c}#f")]);
    let redirect = r#"module.exports = {moduleNameMapper: {'^\\./c$': '<rootDir>/mock.ts'}};"#;
    let mut change = four.to_vec();
    change.push(("apps/web/jest.config.cjs", redirect));
    assert_eq!(targets(MAIN, &named, &change, "f"), Vec::<String>::new());
    let to_e = "export { f } from './e';\n";
    let six = [
        (FORMAT, to_a),
        (a, to_b),
        (b, to_c),
        (c, to_d),
        (d, to_e),
        (e, F),
    ];
    assert_eq!(targets(MAIN, &named, &six, "f"), Vec::<String>::new());
}

#[test]
fn package_export_hops_require_table_agreement() {
    let main = format!("import {{ f }} from '{SPEC}';\nexport function run() {{ f(); }}");
    let config = "apps/web/jest.config.cjs";
    let sibling = "apps/lib/webpack.config.cjs";
    let impl_file = "packages/ui/impl.ts";
    let export = "export { f } from './impl.ts';";
    let nonmatching =
        r#"module.exports = {moduleNameMapper: {'^\\./other\\.ts$': '<rootDir>/mock.ts'}};"#;
    let same = r#"module.exports = {moduleNameMapper: {'^\\./impl\\.ts$': '<rootDir>/../../packages/ui/impl.ts'}};"#;
    let redirect =
        r#"module.exports = {moduleNameMapper: {'^\\./impl\\.ts$': '<rootDir>/mock.ts'}};"#;
    let unread =
        r#"module.exports = {moduleNameMapper: {'^\\./impl\\.ts$': require('./replacement')}};"#;
    let common = r#"module.exports = {moduleNameMapper: {'^(\\.{1,2}/.*)\\.js$': '$1'}};"#;
    let literal = r#"module.exports = {resolve: {alias: {'./impl.ts': require('node:path').resolve(__dirname, 'mock.ts')}}};"#;
    let mut wrong = Vec::new();
    for (id, path, table, export, keeps) in [
        ("nonmatching mapper", config, nonmatching, export, true),
        ("same file", config, same, export, true),
        ("unrelated extension", config, common, export, true),
        ("redirect", config, redirect, export, false),
        ("unread value", config, unread, export, false),
        ("sibling literal", sibling, literal, export, false),
        (
            "unread capture",
            config,
            common,
            "export { f } from './impl.js';",
            false,
        ),
    ] {
        let change = [
            (FORMAT, export),
            (impl_file, F),
            (path, table),
            ("apps/web/mock.ts", "export function f() { return 2; }"),
            ("apps/lib/mock.ts", "export function f() { return 2; }"),
        ];
        let actual = targets(MAIN, &main, &change, "f");
        let expected = if keeps {
            vec![format!("{impl_file}#f")]
        } else {
            vec![]
        };
        if actual != expected {
            wrong.push(format!("{id}: got {actual:?}, expected {expected:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    let deep = "export { f } from './bridge.ts';";
    let bridge = ("packages/ui/bridge.ts", export);
    for (table, expected) in [(same, vec![format!("{impl_file}#f")]), (redirect, vec![])] {
        let changes = [
            (FORMAT, deep),
            bridge,
            (impl_file, F),
            (config, table),
            ("apps/web/mock.ts", F),
        ];
        assert_eq!(targets(MAIN, &main, &changes, "f"), expected);
    }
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
