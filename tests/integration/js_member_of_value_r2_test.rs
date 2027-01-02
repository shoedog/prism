use super::js_free_single_demotion_test::sites;
use super::js_wrapped_export_test::graph;

const IMPORT: &str = "import { Q } from './q';\nexport function run() { return Q.m(1); }";
const EXACT: &str = "Exact import_member";
const GUESS: &str = "NameOnly import_qualified";
const LITERAL: &str = "export const Q = { m(x) { return x; } };";

fn check_rows(rows: Vec<(&str, Vec<(&str, &str)>, &str, &str)>) {
    let mut failures = Vec::new();
    for (label, mut files, caller, expected) in rows {
        files.push(("q/decoy.ts", "export function m() {}"));
        files.push(("use.tsx", caller));
        let actual = sites(&graph(&files), "use.tsx");
        let call = actual.iter().find(|site| site.contains(" m: "));
        if !call.is_some_and(|site| {
            let targets = site.split_once(": ").unwrap().1;
            targets
                .split(", ")
                .all(|target| target.starts_with(expected))
                && (expected != EXACT || !targets.contains(", "))
        }) {
            failures.push(format!("{label}: expected {expected}, got {call:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn providers(rows: &[(&str, &str, &str)]) {
    check_rows(
        rows.iter()
            .map(|&(label, source, want)| (label, vec![("q.ts", source)], IMPORT, want))
            .collect(),
    );
}

#[test]
fn declaring_binding_only_has_admitted_uses() {
    providers(&[
        ("alias", "export const Q = { m() {} }; const alias = Q; alias.m = m;", GUESS),
        ("computed builtin", "export const Q = { m() {} }; Object[\"assign\"](Q, {m});", GUESS),
        ("reflect receiver", "export const Q = { m() {} }; Reflect.set({}, \"m\", m, Q);", GUESS),
        ("argument", "export const Q = { m() {} }; use(Q);", GUESS),
        ("shorthand", "export const Q = { m() {} }; const x = {Q};", GUESS),
        ("read and unrelated write", "export const Q = { m() {} }; Q.other = Q.m;", EXACT),
        ("shadowing", "export const Q = { m() {} }; function f(Q) { Q.m = m; return {Q}; }", EXACT),
        ("class reads and types", "export class Q { static m() {} } class R extends Q implements Q.Face {} new Q(); x instanceof Q; typeof Q; type T = Q; type U = typeof Q; interface I extends Q.Face {}", EXACT),
    ]);
    check_rows(vec![(
        "JSX tag",
        vec![(
            "q.tsx",
            "export const Q = { m() {} }; const view = <><Q/><Q.m/></>;",
        )],
        IMPORT,
        EXACT,
    )]);
}

#[test]
fn writes_inside_the_value_refuse() {
    providers(&[
        (
            "method replaces itself",
            "export const Q = { m() { this.m = m; } };",
            GUESS,
        ),
        (
            "computed write",
            "export const Q = { m() { this[key] = m; } };",
            GUESS,
        ),
        (
            "unknown key elsewhere in a target",
            "export const Q = { m() { getObject()[key] = m; } };",
            GUESS,
        ),
        (
            "class method replaces itself",
            "export class Q { static m() { this.m = m; } }",
            GUESS,
        ),
        (
            "other key",
            "export const Q = { m() { this.other = m; } };",
            EXACT,
        ),
    ]);
}

#[test]
fn static_initializers_only_read_the_class() {
    providers(&[
        ("super write", "export class Q extends B { static m() {} static slot = (super.update = m); }", GUESS),
        ("this call", "export class Q { static m() {} static slot = this.patch(); }", GUESS),
        ("bare initializer", "export class Q { static m() {} static alias = this; }", GUESS),
        ("write after arrow", "export class Q { static m = (x) => x; static slot = (this.m = m); }", GUESS),
        ("other decorator", "export class Q { static m() {} @dec static other() {} }", GUESS),
        ("static block after arrow", "export class Q { static m = (x) => x; static {} }", GUESS),
        ("unknown key before arrow", "export class Q { static [k] = f; static m = (x) => x; }", GUESS),
        ("member reads", "export class Q extends B { static m() {} static slot = [this.name, super.name, Q.name]; }", EXACT),
        ("deferred body", "export class Q { static m() {} static patch = () => { this.m = m; }; }", EXACT),
    ]);
}

#[test]
fn relative_hops_refuse_js_ts_twins() {
    check_rows(vec![
        ("one file", vec![("q.ts", LITERAL)], IMPORT, EXACT),
        (
            "first hop",
            vec![("q.ts", LITERAL), ("q.js", LITERAL)],
            IMPORT,
            GUESS,
        ),
        (
            "one target",
            vec![
                ("q/index.ts", "export { Q } from './value';"),
                ("q/value.ts", LITERAL),
            ],
            IMPORT,
            EXACT,
        ),
        (
            "re-export hop",
            vec![
                ("q/index.ts", "export { Q } from './value';"),
                ("q/value.ts", LITERAL),
                ("q/value.js", LITERAL),
            ],
            IMPORT,
            GUESS,
        ),
    ]);
}

#[test]
fn relative_hops_obey_the_paths_snapshot() {
    use super::js_paths_common::write;

    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), "package.json", r#"{"type":"module"}"#);
    write(dir.path(), "jsconfig.json", "{}");
    write(dir.path(), "q/value.js", LITERAL);
    for (label, import, q, want) in [
        ("implicit first hop", "./q", LITERAL, GUESS),
        ("explicit first hop", "./q.js", LITERAL, EXACT),
        (
            "implicit re-export",
            "./q.js",
            "export { Q } from './q/value'; export function m() {}",
            GUESS,
        ),
        (
            "explicit re-export",
            "./q.js",
            "export { Q } from './q/value.js'; export function m() {}",
            EXACT,
        ),
    ] {
        write(dir.path(), "q.js", q);
        write(
            dir.path(),
            "use.js",
            &format!("import {{ Q }} from '{import}'; export function run() {{ Q.m(); }}"),
        );
        let repo = prism::repo_loader::load_repo(dir.path()).unwrap();
        let scoped = prism::call_graph::CallGraph::build_with_scope_graph_inputs(
            &repo.files,
            repo.scope_graph_inputs.as_ref(),
        );
        let in_memory = sites(&prism::call_graph::CallGraph::build(&repo.files), "use.js");
        assert!(in_memory[0].contains(EXACT), "{label}: {in_memory:?}");
        let actual = sites(&scoped, "use.js");
        assert!(actual[0].contains(want), "{label}: {actual:?}");
    }
}

#[test]
fn writes_through_imports_refuse_on_the_route() {
    let direct = vec![("q.ts", LITERAL)];
    check_rows(vec![
        ("caller", direct.clone(), "import { Q } from './q'; Q.m = m; export function run() { Q.m(); }", GUESS),
        ("computed write", direct.clone(), "import { Q } from './q'; Q[k] = m; export function run() { Q.m(); }", GUESS),
        ("renamed caller", direct.clone(), "import { Q as R } from './q'; delete R.m; export function run() { R.m(); }", GUESS),
        ("builtin argument", direct.clone(), "import { Q } from './q'; Reflect['set']({}, 'm', m, Q); export function run() { Q.m(); }", GUESS),
        ("other member", direct.clone(), "import { Q } from './q'; Q.other = m; export function run() { Q.m(); }", EXACT),
        ("shadowed import", direct, "import { Q } from './q'; function patch(Q) { Q.m = m; } export function run() { Q.m(); }", EXACT),
        ("barrel", vec![("q/index.ts", "import { Q as R } from './value'; R.m = m; export { R as Q };"), ("q/value.ts", LITERAL)], IMPORT, GUESS),
        ("barrel imports beside a named re-export", vec![("q/index.ts", "import { Q as R } from './value'; R.m = m; export { Q } from './value';"), ("q/value.ts", LITERAL)], IMPORT, GUESS),
        ("barrel imports beside a star", vec![("q/index.ts", "import { Q as R } from './value'; R.m = m; export * from './value';"), ("q/value.ts", LITERAL)], IMPORT, GUESS),
        ("barrel control", vec![("q/index.ts", "import { Q as R } from './value'; R.other = m; export { R as Q };"), ("q/value.ts", LITERAL)], IMPORT, EXACT),
    ]);
}

#[test]
fn stars_ignore_private_bindings_but_require_export_facts() {
    check_rows(vec![
        (
            "clean star",
            vec![
                ("q/index.ts", "export * from './value';"),
                ("q/value.ts", LITERAL),
            ],
            IMPORT,
            EXACT,
        ),
        (
            "private",
            vec![
                ("q/index.ts", "export * from './value'; const Q = {};"),
                ("q/value.ts", LITERAL),
            ],
            IMPORT,
            EXACT,
        ),
        (
            "explicit",
            vec![
                (
                    "q/index.ts",
                    "export * from './value'; export const Q = {};",
                ),
                ("q/value.ts", LITERAL),
            ],
            IMPORT,
            GUESS,
        ),
        (
            "incomplete",
            vec![
                (
                    "q/index.ts",
                    "export * from './value'; export default build();",
                ),
                ("q/value.ts", LITERAL),
            ],
            IMPORT,
            GUESS,
        ),
    ]);
}

#[test]
fn freeze_counts_only_arguments() {
    providers(&[
        (
            "commented argument",
            "export const Q = Object.freeze(/* text */ { m() {} });",
            EXACT,
        ),
        (
            "plain argument",
            "export const Q = Object.freeze({ m() {} });",
            EXACT,
        ),
        (
            "extra argument",
            "export const Q = Object.freeze({ m() {} }, extra);",
            GUESS,
        ),
    ]);
}

#[test]
fn duplicate_export_claims_refuse() {
    let default_import = "import Q from './q'; export function run() { Q.m(); }";
    providers(&[
        (
            "object and list",
            "export const Q = { m() {} }; export { m as Q }; function m() {}",
            GUESS,
        ),
        (
            "class and namespace",
            "export class Q { static m() {} }; export * as Q from './other';",
            GUESS,
        ),
        ("one claim", LITERAL, EXACT),
    ]);
    check_rows(vec![
        (
            "two defaults",
            vec![(
                "q.ts",
                "export default { m() {} };\nexport default { m() {} };",
            )],
            default_import,
            GUESS,
        ),
        (
            "one default",
            vec![("q.ts", "export default { m() {} };")],
            default_import,
            EXACT,
        ),
    ]);
}
