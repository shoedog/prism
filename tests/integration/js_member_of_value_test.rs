//! `Q.m()` through an imported value (#985). The functions `m` of a file spelled like the module
//! are a guess (NameOnly, same kind and targets), unless the value itself writes `m`: then that
//! function is the one target, Exact `import_member`.
use super::js_free_single_demotion_test::check;

fn uses(name: &str, provider: &[(&str, &str)], user: (&str, &str), want: &str) {
    let mut files = provider.to_vec();
    files.push(user);
    eprintln!("form: {name}");
    check(&files, user.0, &[want]);
}

const FMT: &str = "export const fmt = {\n  date(x) { return x; },\n};\n";
const DATE: &str = "export function date(x) { return x; }\n";

#[test]
fn a_member_of_an_imported_value_is_name_only_unless_it_is_written() {
    let mock = "export function child() { return 1; }\n";
    uses(
        "default import, the only `child` is a test mock",
        &[
            ("log.ts", "export default make();\n"),
            ("__mocks__/log.ts", mock),
        ],
        (
            "use.ts",
            "import logger from './log';\nexport function run() { return logger.child(); }\n",
        ),
        "L2 child: NameOnly import_qualified __mocks__/log.ts:child@1-1",
    );
    uses(
        "named import of an object literal that writes the member",
        &[("fmt.ts", FMT)],
        (
            "use.ts",
            "import { fmt } from './fmt';\nexport function run() { return fmt.date(1); }\n",
        ),
        "L2 date: Exact import_member fmt.ts:date@2-2",
    );
    uses(
        "renamed import",
        &[("fmt.ts", FMT)],
        (
            "use.ts",
            "import { fmt as F } from './fmt';\nexport function run() { return F.date(1); }\n",
        ),
        "L2 date: Exact import_member fmt.ts:date@2-2",
    );
    uses(
        "value exported again, by the name of the directory",
        &[
            ("lib/fmt.ts", FMT),
            ("lib/index.ts", "export { fmt } from './fmt';\n"),
        ],
        (
            "use.ts",
            "import { fmt } from './lib';\nexport function run() { return fmt.date(1); }\n",
        ),
        "L2 date: Exact import_member lib/fmt.ts:date@2-2",
    );
    uses(
        "static member of a class, beside another function of the file",
        &[(
            "cache.ts",
            "export class Cache {\n  static make = () => 1;\n}\nexport function make() { return 0; }\n",
        )],
        (
            "use.ts",
            "import { Cache } from './cache';\nexport function run() { return Cache.make(); }\n",
        ),
        "L2 make: Exact import_member cache.ts:make@2-2",
    );
    uses(
        "enum, the target is another function of the file",
        &[(
            "color.ts",
            "export enum Color { Red }\nexport function parse() { return 0; }\n",
        )],
        (
            "use.ts",
            "import { Color } from './color';\nexport function run() { return Color.parse(); }\n",
        ),
        "L2 parse: NameOnly import_qualified color.ts:parse@2-2",
    );
    uses(
        "package with the name of a file",
        &[("lib/server.js", "export function json() { return 1; }\n")],
        (
            "use.ts",
            "import { NextResponse } from 'next/server';\nexport function run() { return NextResponse.json(); }\n",
        ),
        "L2 json: NameOnly import_qualified lib/server.js:json@1-1",
    );
    uses(
        "default import of a CommonJS object",
        &[(
            "m.js",
            "function f() { return 1; }\nmodule.exports = { f };\n",
        )],
        (
            "use.js",
            "import m from './m';\nexport function run() { return m.f(); }\n",
        ),
        "L2 f: NameOnly import_qualified m.js:f@1-1",
    );
}

#[test]
fn a_member_element_of_an_imported_value_is_name_only() {
    uses(
        "React context, the target is a component of the file",
        &[(
            "theme.tsx",
            "import { createContext } from 'react';\nexport const Theme = createContext(0);\nexport function Provider() { return null; }\n",
        )],
        (
            "use.tsx",
            "import { Theme } from './theme';\nexport function App() { return <Theme.Provider value={1} />; }\n",
        ),
        "L2 Provider: NameOnly import_qualified theme.tsx:Provider@3-3",
    );
    uses(
        "compound component",
        &[(
            "table.tsx",
            "const Row = () => null;\nexport const Table = () => null;\nTable.Row = Row;\n",
        )],
        (
            "use.tsx",
            "import { Table } from './table';\nexport function App() { return <Table.Row />; }\n",
        ),
        "L2 Row: NameOnly import_qualified table.tsx:Row@1-1",
    );
}

#[test]
fn a_proven_namespace_member_stays_exact() {
    let user = "import * as fmt from './fmt';\nexport function run() { return fmt.date(1); }\n";
    uses(
        "whole-module proof",
        &[("fmt.ts", DATE)],
        ("use.ts", user),
        "L2 date: Exact import_qualified fmt.ts:date@1-1",
    );
    let mixed = "export function date(x) { return x; }\nexport const cfg = make();\n";
    uses(
        "one export of the module is not readable: the proof per export",
        &[("fmt.ts", mixed)],
        ("use.ts", user),
        "L2 date: Exact import_qualified fmt.ts:date@1-1",
    );
    let private = "function date(x) { return x; }\nexport const cfg = make();\n";
    uses(
        "the module does not export the function",
        &[("fmt.ts", private)],
        ("use.ts", user),
        "L2 date: NameOnly import_qualified fmt.ts:date@1-1",
    );
    uses(
        "through a barrel",
        &[
            ("lib/fmt.ts", DATE),
            ("lib/index.ts", "export * from './fmt';\n"),
        ],
        (
            "use.ts",
            "import * as fmt from './lib';\nexport function run() { return fmt.date(1); }\n",
        ),
        "L2 date: Exact import_qualified lib/fmt.ts:date@1-1",
    );
    uses(
        "import with require has no target, as on main",
        &[(
            "fmt.ts",
            "function date(x) { return x; }\nexport = { date };\n",
        )],
        (
            "use.ts",
            "import fmt = require('./fmt');\nexport function run() { return fmt.date(1); }\n",
        ),
        "L2 date: drop UnknownName",
    );
    uses(
        "element of a namespace import",
        &[("ui.tsx", "export function Button() { return null; }\n")],
        (
            "use.tsx",
            "import * as UI from './ui';\nexport function App() { return <UI.Button />; }\n",
        ),
        "L2 Button: Exact import_qualified ui.tsx:Button@1-1",
    );
}

#[test]
fn a_module_qualifier_of_python_stays_exact() {
    uses(
        "python",
        &[("fmt.py", "def date(x):\n    return x\n")],
        ("use.py", "import fmt\ndef run():\n    return fmt.date(1)\n"),
        "L3 date: Exact import_qualified fmt.py:date@1-2",
    );
}

/// The data flow keeps deciding by the binding grade: the argument still reaches the parameter.
#[test]
fn the_binding_grade_of_a_name_guess_is_unchanged() {
    let graph = super::js_wrapped_export_test::graph(&[
        ("fmt.ts", FMT),
        (
            "use.ts",
            "import { fmt } from './fmt';\nexport function run() { return fmt.date(1); }\n",
        ),
    ]);
    let site = graph
        .calls
        .values()
        .flatten()
        .find(|site| site.callee_name == "date")
        .unwrap();
    let cpg = prism::resolution::ResolutionConfidence::Exact;
    assert_eq!(
        graph.resolve_call_site_binding(site).resolved[0].confidence,
        cpg
    );
}

/// `Q.m()` with `import { Q } from './q'`, beside another file `q` with a function `m`.
fn member(form: &str, provider: &str, line: Option<usize>) {
    member_of(form, "{ Q }", provider, line);
}

fn member_of(form: &str, clause: &str, provider: &str, line: Option<usize>) {
    let user = format!("import {clause} from './q';\nexport function run() {{ return Q.m(1); }}\n");
    let decoy = "export function m() { return 0; }\n";
    let files = [("q.ts", provider), ("old/q.ts", decoy), ("use.ts", &user)];
    let graph = super::js_wrapped_export_test::graph(&files);
    let sites = super::js_free_single_demotion_test::sites(&graph, "use.ts");
    let site = sites.iter().find(|s| s.starts_with("L2 m: ")).unwrap();
    match line {
        Some(line) => {
            // The one target, by its place: a quoted key keeps its quotes in the name.
            assert!(
                site.starts_with("L2 m: Exact import_member q.ts:")
                    && site
                        .rsplit('@')
                        .next()
                        .unwrap()
                        .starts_with(&format!("{line}-")),
                "{form}: {site}"
            );
            assert!(!site.contains("old/"), "{form}: {site}");
        }
        None => assert!(!site.contains("Exact"), "{form}: {site}"),
    }
}

#[test]
fn a_member_that_the_value_writes_is_exact() {
    for (form, provider, line) in [
        ("method", "export const Q = { m(x) { return x; } };", 1),
        (
            "async",
            "export const Q = {\n  async m(x) { return x; } };",
            2,
        ),
        (
            "generator",
            "export const Q = {\n  *m(x) { yield x; } };",
            2,
        ),
        ("arrow", "export const Q = {\n  m: (x) => x };", 2),
        (
            "function",
            "export const Q = {\n  m: function (x) { return x; } };",
            2,
        ),
        ("quoted key", "export const Q = {\n  'm': (x) => x };", 2),
        (
            "as const",
            "export const Q = {\n  m: (x) => x } as const;",
            2,
        ),
        (
            "satisfies",
            "export const Q = {\n  m: (x) => x } satisfies T;",
            2,
        ),
        (
            "typed",
            "export const Q: T = {\n  m: (x: number) => x };",
            2,
        ),
        (
            "frozen",
            "export const Q = Object.freeze({\n  m: (x) => x });",
            2,
        ),
        (
            "frozen as const",
            "export const Q = Object.freeze({\n  m: (x) => x } as const);",
            2,
        ),
        (
            "value in parentheses",
            "export const Q = {\n  m: ((x) => x) };",
            2,
        ),
        (
            "spread before",
            "export const Q = { ...base,\n  m: (x) => x };",
            2,
        ),
        (
            "computed key before",
            "export const Q = { [k]: 1,\n  m: (x) => x };",
            2,
        ),
        (
            "comment after",
            "export const Q = {\n  m: (x) => x, // last\n };",
            2,
        ),
        (
            "other function of the name",
            "export const Q = {\n  m: (x) => x };\nfunction m() {}",
            2,
        ),
        (
            "nested member of the name",
            "export const Q = {\n  m: (x) => x, o: {\n m() {} } };",
            2,
        ),
        (
            "exported below",
            "const Q = {\n  m: (x) => x };\nexport { Q };",
            2,
        ),
        (
            "exported below, renamed",
            "const R = {\n  m: (x) => x };\nexport { R as Q };",
            2,
        ),
        (
            "write of another member",
            "export const Q = {\n  m: (x) => x };\nQ.n = 1;",
            2,
        ),
        (
            "static method",
            "export class Q {\n  static m(x) { return x; } }",
            2,
        ),
        (
            "static arrow",
            "export class Q {\n  static m = (x) => x; }",
            2,
        ),
        (
            "abstract",
            "export abstract class Q {\n  static m(x) { return x; } }",
            2,
        ),
        (
            "extends",
            "export class Q extends B {\n  static m(x) { return x; } }",
            2,
        ),
        (
            "overloads",
            "export class Q {\n  static m(x: string);\n  static m(x: any) { return x; } }",
            3,
        ),
        (
            "instance method beside",
            "export class Q {\n  static m(x) { return x; }\n  m() {} }",
            2,
        ),
    ] {
        member(form, provider, Some(line));
    }
    for (form, provider) in [
        (
            "default literal",
            "export default {\n  m(x) { return x; } };",
        ),
        (
            "default name",
            "const R = {\n  m(x) { return x; } };\nexport default R;",
        ),
        (
            "as default",
            "const R = {\n  m(x) { return x; } };\nexport { R as default };",
        ),
        (
            "default class",
            "export default class R {\n  static m(x) { return x; } }",
        ),
        (
            "class without a name",
            "export default class {\n  static m(x) { return x; } }",
        ),
    ] {
        member_of(form, "Q", provider, Some(2));
    }
}

#[test]
fn a_member_that_something_else_can_give_is_not_exact() {
    for (form, provider) in [
        ("spread after", "export const Q = { m: (x) => x, ...rest };"),
        (
            "computed key after",
            "export const Q = { m: (x) => x, [k]: f };",
        ),
        (
            "written twice",
            "export const Q = { m: (x) => x, m: (y) => y };",
        ),
        (
            "getter",
            "export const Q = { get m() { return f; } };\nfunction m() {}",
        ),
        (
            "only a spread",
            "export const Q = { ...rest };\nfunction m() {}",
        ),
        (
            "called value",
            "export const Q = { m: wrap((x) => x) };\nfunction m() {}",
        ),
        ("call", "export const Q = make({ m: (x) => x });"),
        ("choice", "export const Q = c ? { m: (x) => x } : other;"),
        ("let", "export let Q = { m: (x) => x };"),
        ("var", "export var Q = { m: (x) => x };"),
        ("nested only", "export const Q = { o: { m: (x) => x } };"),
        (
            "other value",
            "export const R = { m: (x) => x };\nexport const Q = make();",
        ),
        (
            "inside a function",
            "function f() { const Q = { m: (x) => x }; }\nexport const Q = make();",
        ),
        ("write", "export const Q = { m: (x) => x };\nQ.m = other;"),
        (
            "write in a function",
            "export const Q = { m: (x) => x };\nfunction set() { Q.m = other; }",
        ),
        (
            "computed write",
            "export const Q = { m: (x) => x };\nQ[k] = other;",
        ),
        ("delete", "export const Q = { m: (x) => x };\ndelete Q.m;"),
        (
            "assign",
            "export const Q = { m: (x) => x };\nObject.assign(Q, other);",
        ),
        (
            "property",
            "export const Q = { m: (x) => x };\nObject.defineProperty(Q, 'm', d);",
        ),
        (
            "instance method",
            "export class Q { m(x) { return x; } }\nfunction m() {}",
        ),
        (
            "static getter",
            "export class Q { static get m() { return f; } }\nfunction m() {}",
        ),
        (
            "static of the base",
            "export class Q extends B {}\nclass B { static m(x) { return x; } }",
        ),
        (
            "class written",
            "export class Q { static m(x) { return x; } }\nQ = other;",
        ),
        ("type", "export type Q = { m: (x) => x };\nfunction m() {}"),
    ] {
        member(form, provider, None);
    }
}

/// The name leads through re-exports to one value.
#[test]
fn a_reexported_value_is_followed_to_the_literal() {
    let literal = "export const Q = { m: (x) => x };\n";
    let user = "import { Q } from './lib/q';\nexport function run() { return Q.m(1); }\n";
    let proven = "L2 m: Exact import_member lib/q/value.ts:m@1-1";
    let guess = "L2 m: NameOnly import_qualified lib/q/value.ts:m@1-1";
    for (form, index, want) in [
        ("star", "export * from './value';", proven),
        ("named", "export { Q } from './value';", proven),
        ("renamed", "export { Q } from './names';", proven),
        (
            "through an import",
            "import { Q } from './value';\nexport { Q };",
            proven,
        ),
        (
            "package beside",
            "export * from './value';\nexport * from 'pkg';",
            guess,
        ),
        (
            "own value",
            "export * from './value';\nexport const Q = make();",
            guess,
        ),
        (
            "second value",
            "export * from './value';\nexport * from './second';",
            guess,
        ),
        // The barrel's own `Q` hides the one behind the star.
        (
            "own namespace re-export",
            "export * from './value';\nexport * as Q from './second';",
            guess,
        ),
        (
            "own namespace",
            "export * from './value';\nexport namespace Q { export const z = 1; }",
            guess,
        ),
        (
            "own enum",
            "export * from './value';\nexport enum Q { Red }",
            guess,
        ),
    ] {
        let files = [
            ("lib/q/index.ts", index),
            ("lib/q/value.ts", literal),
            ("lib/q/names.ts", "export { Q } from './value';\n"),
            ("lib/q/second.ts", "export const Q = make();\n"),
            ("use.ts", user),
        ];
        eprintln!("form: {form}");
        check(&files, "use.ts", &[want]);
    }
}

/// A CommonJS file can export another value under the name of the local one.
#[test]
fn a_commonjs_export_that_is_written_twice_is_not_exact() {
    let provider = "const Q = {\n  m: (x) => x };\nexports.Q = Q;\nexports.Q = patched;\n";
    let user = "import { Q } from './q';\nexport function run() { return Q.m(1); }\n";
    let want = "L2 m: NameOnly import_qualified q.js:m@2-2";
    check(&[("q.js", provider), ("use.js", user)], "use.js", &[want]);
}

const USE_Q: (&str, &str) = (
    "use.ts",
    "import { Q } from './q';\nexport function run() { return Q.m(); }\n",
);
const REPLACEMENT: &str = "export function m() { return 'replacement'; }\n";
const CLASS_GUESS: &str = "L2 m: NameOnly import_qualified q.ts:m@1-1";
const CLASS_MEMBER: &str = "L2 m: Exact import_member q.ts:m@2-2";
const LITERAL_GUESS: &str =
    "L2 m: NameOnly import_qualified q.ts:m@1-1, NameOnly import_qualified q.ts:m@2-2";

#[test]
fn js_static_initializers_can_replace_written_methods() {
    for class in [
        "export class Q { static { this.m = m; } static m() {} }",
        "export class Q { static m() {} static {} }",
        "const key = 'm'; export class Q { static [key] = m; static m() {} }",
        r#"export class Q { static "\u006d" = m; static m() {} }"#,
        "export class Q { static m() {} static x = (this.m = m); }",
        "export class Q { static m() {} static x = ((this as typeof Q).m = m); }",
        "function patch(K) { K.m = m; } export class Q { static x = patch(Q); static m() {} }",
        "export const Q = class Self { static x = (Self.m = m); static m() {} };",
        "export class Q { static m() {} x = (this.m = m); }",
    ] {
        let provider = format!("{REPLACEMENT}{class}\n");
        uses(class, &[("q.ts", &provider)], USE_Q, CLASS_GUESS);
    }
    for class in [
        "export class Q { static x = 1; static m() {} }",
        "export class Q { static m() {} static x = this.name; }",
        "export class Q { static m() {} x = (this.other = m); }",
    ] {
        let provider = format!("{REPLACEMENT}{class}\n");
        uses(class, &[("q.ts", &provider)], USE_Q, CLASS_MEMBER);
    }
}

#[test]
fn js_decorated_written_members_are_not_exact() {
    for (class, want) in [
        (
            "function replace(_t, _k, d) { d.value = m; } export class Q { @replace static m() {} }",
            CLASS_GUESS,
        ),
        (
            "function replace(K) { K.m = m; } export @replace class Q { static m() {} }",
            CLASS_GUESS,
        ),
        (
            "function replace(K) { K.m = m; } @replace export class Q { static m() {} }",
            CLASS_GUESS,
        ),
        ("export class Q { static m() {} }", CLASS_MEMBER),
    ] {
        let provider = format!("{REPLACEMENT}{class}\n");
        uses(class, &[("q.ts", &provider)], USE_Q, want);
    }
}

#[test]
fn js_freeze_must_call_the_unwritten_intrinsic() {
    for setup in [
        "const Object = { freeze() { return {m}; } }; ",
        "Object.freeze = () => ({m}); ",
        "globalThis.Object.freeze = () => ({m}); ",
        "Object.assign(globalThis.Object, { freeze: () => ({m}) }); ",
        "",
    ] {
        let new = if setup.is_empty() { "new " } else { "" };
        let provider =
            format!("{REPLACEMENT}{setup}export const Q = {new}Object.freeze({{ m() {{}} }});\n");
        uses(&provider, &[("q.ts", &provider)], USE_Q, LITERAL_GUESS);
    }
    let provider = format!("{REPLACEMENT}export const Q = Object.freeze({{ m() {{}} }});\n");
    uses("native call", &[("q.ts", &provider)], USE_Q, CLASS_MEMBER);
}

#[test]
fn js_conflicted_exports_do_not_prove_written_members() {
    let clean = format!("{REPLACEMENT}export class Q {{ static m() {{}} }}\n");
    uses("one export", &[("q.ts", &clean)], USE_Q, CLASS_MEMBER);
    let conflicted = format!("{clean}export {{ m as Q }};\n");
    uses("conflict", &[("q.ts", &conflicted)], USE_Q, CLASS_GUESS);
}
