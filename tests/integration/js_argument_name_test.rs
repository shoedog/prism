//! `x()` after `const x = f(() => ..)` is NameOnly, with the same kind and target: `x` holds what
//! `f` returns, not its argument.

/// The last call of `use.tsx` whose callee is `callee`.
fn bound(callee: &str, source: &str, want: &str) {
    let graph = super::js_wrapped_export_test::graph(&[("use.tsx", source)]);
    let sites = super::js_free_single_demotion_test::sites(&graph, "use.tsx");
    let of: Vec<_> = sites
        .iter()
        .filter(|site| site.contains(&format!(" {callee}: ")))
        .collect();
    assert_eq!(of.last().map(|site| site.as_str()), Some(want), "{source}");
}

#[test]
fn a_function_argument_is_not_the_value_of_the_name() {
    for (value, callee) in [
        ("lazy(() => import('./Page'))", "lazy"),
        ("lazy(() => import('./Page').then((m) => m.X))", "lazy then"),
        ("useMemo(() => make(), [])", "memo value"),
        ("debounce(() => 1, 5)", "runs the function later"),
        ("bus.on(() => 1)", "unsubscribe"),
        ("useStore((s) => s.setId)", "selector"),
        ("useCallback(() => 1)", "not imported from react"),
    ] {
        bound(
            "X",
            &format!("const X = {value};\nexport function run() {{ return X(); }}\n"),
            "L2 X: NameOnly local_def use.tsx:X@1-1",
        );
    }
    bound(
        "Page",
        "const Page = load(() => import('./Page'));\nexport function App() { return <Page />; }\n",
        "L2 Page: NameOnly local_def use.tsx:Page@1-1",
    );
    // From inside the function itself.
    bound(
        "poll",
        "const poll = debounce(() => { poll(); });\nexport function run() {}\n",
        "L1 poll: NameOnly local_def use.tsx:poll@1-1",
    );
}

#[test]
fn a_call_result_shadows_other_same_file_functions() {
    for (value, has_inferred_target) in [
        ("make(() => 7)", true),
        ("make(function callback() { return 7; })", false),
        ("(make(function callback() { return 7; }))", false),
        (
            "make(function callback() { return 7; }) as () => number",
            false,
        ),
        ("make((function callback() { return 7; }))", false),
        ("make((() => 7) as () => number)", false),
    ] {
        let source = format!(
            "function x() {{ return 42; }}\n\
             function make(f) {{ return () => f(); }}\n\
             export function run() {{\n\
               const x = {value};\n\
               return x();\n\
             }}\n\
             export function control() {{ return x(); }}\n"
        );
        let graph = super::js_wrapped_export_test::graph(&[("use.tsx", &source)]);
        let sites = super::js_free_single_demotion_test::sites(&graph, "use.tsx");
        let calls: Vec<_> = sites.iter().filter(|site| site.contains(" x: ")).collect();
        assert_eq!(calls.len(), 2, "{source}");
        assert_eq!(calls[1], "L7 x: Exact local_def use.tsx:x@1-1");
        let want = if has_inferred_target {
            "L5 x: NameOnly local_def use.tsx:x@1-1, NameOnly local_def use.tsx:x@4-4"
        } else {
            "L5 x: NameOnly local_def use.tsx:x@1-1"
        };
        assert_eq!(calls[0], want, "{source}");
    }
}

#[test]
fn memo_and_forward_ref_keep_the_first_argument_grade() {
    bound(
        "X",
        "const React = require('react');\nconst wrap = React.memo;\nconst X = wrap(() => null);\nexport function App() { return <X />; }\n",
        "L4 X: NameOnly local_def use.tsx:X@3-3",
    );
    bound(
        "X",
        "const X = memo(existing, () => null);\nexport function App() { return <X />; }\n",
        "L2 X: NameOnly local_def use.tsx:X@1-1",
    );
    bound(
        "X",
        "function X() { return null; }\nexport function App() {\n  const X = memo(() => null);\n  return <X />;\n}\n",
        "L4 X: NameOnly local_def use.tsx:X@1-1, Exact local_def use.tsx:X@3-3",
    );
    bound(
        "x",
        "function memo(callback) { return () => callback() + 1; }\nconst x = memo(() => 7);\nfunction run() { return x(); }\nconsole.log(run());\n",
        "L3 x: Exact local_def use.tsx:x@2-2",
    );
    for (setup, decl) in [
        ("const React = require('react');", "const X = React.memo"),
        ("const { memo } = require('react');", "let X = memo"),
        ("import { memo } from 'react';", "var X = memo"),
        ("const UI = custom;", "const X = UI.forwardRef"),
        ("const forwardRef = custom;", "const X = forwardRef"),
    ] {
        bound(
            "X",
            &format!("{setup}\n{decl}(() => null);\nexport function App() {{ return <X />; }}\n"),
            "L3 X: Exact local_def use.tsx:X@2-2",
        );
    }
}

#[test]
fn a_local_identity_helper_keeps_the_first_argument_grade() {
    for helper in [
        "function defineHandler(p: any) { if (flag) return other; return p; }",
        "function defineHandler(p: any = other) { return p; }",
        "function defineHandler(...p: any[]) { return p; }",
        "function defineHandler({p}: any) { return p; }",
        "function defineHandler(p?: any) { return p; }",
        "async function defineHandler(p: any) { return p; }",
        "import { defineHandler } from './helpers';",
        "function defineHandler(p: any, q = (p = other)) { return p; }",
        "function defineHandler(p: any, q = eval('p = other')) { return p; }",
    ] {
        bound(
            "handle",
            &format!("{helper}\nconst handle = defineHandler((id: number) => id + 1);\nexport function run() {{ return handle(6); }}\n"),
            "L3 handle: NameOnly local_def use.tsx:handle@2-2",
        );
    }
    for helper in [
        "function defineHandler<T extends (...args: any[]) => unknown>(handler: T): T { return handler; }",
        "const defineHandler = p => p;",
        "const defineHandler = (evaluation: any) => evaluation;",
    ] {
        bound(
            "handle",
            &format!("{helper}\nconst handle = defineHandler((id: number) => id + 1);\nexport function run() {{ return handle(6); }}\n"),
            "L3 handle: Exact local_def use.tsx:handle@2-2",
        );
    }
}

#[test]
fn a_proven_value_of_the_name_stays_exact() {
    bound(
        "x",
        "const x = () => 1;\nexport function run() { return x(); }\n",
        "L2 x: Exact local_def use.tsx:x@1-1",
    );
    bound(
        "x",
        "import { useCallback } from 'react';\nexport function run() {\n  const x = useCallback(() => 1, []);\n  return x();\n}\n",
        "L4 x: Exact local_def use.tsx:x@3-3",
    );
    bound(
        "Row",
        "import { memo } from 'react';\nconst Row = memo(() => null);\nexport function App() { return <Row />; }\n",
        "L3 Row: Exact local_def use.tsx:Row@2-2",
    );
    // `wrap` returns its own function: the returned-value route binds that one.
    bound(
        "x",
        "function wrap(f) {\n  const inner = () => f();\n  return inner;\n}\nconst x = wrap(() => 1);\nexport function run() { return x(); }\n",
        "L6 x: Exact local_def use.tsx:inner@2-2",
    );
}

#[test]
fn identity_helper_grade_matrix() {
    let id = "function id<T>(p: T) { return p; }";
    let memo = "const UI = { memo<T>(p: T) { return p; } };";
    let mut failures = Vec::new();
    for (file, helper, callee, grade) in [
        ("use.js", "function id(p) { return (p); }", "id", "Exact"),
        ("use.js", "const id = p => (p);", "id", "Exact"),
        (
            "use.ts",
            "function id<T>(p: T) { return p as T; }",
            "id",
            "Exact",
        ),
        (
            "use.ts",
            "function id<T>(p: T) { return p satisfies T; }",
            "id",
            "Exact",
        ),
        (
            "use.ts",
            "function id<T>(p: T) { return p!; }",
            "id",
            "Exact",
        ),
        (
            "use.ts",
            "function id<T>(p: T) { return <T>p; }",
            "id",
            "Exact",
        ),
        ("use.js", "function id(p) { ; return p;; }", "id", "Exact"),
        (
            "use.js",
            "function id(p) { /* prologue */ 'custom'; 'use strict'; ; return p; }",
            "id",
            "Exact",
        ),
        (
            "use.js",
            "function id(p) { 'use strict'; p = () => 8; return (p); }",
            "id",
            "NameOnly",
        ),
        (
            "use.js",
            "function id(p) { ; 'outside prologue'; return p; }",
            "id",
            "NameOnly",
        ),
        (
            "use.ts",
            "function id<T>(/* receiver */ this: void, p: T) { return p; }",
            "id",
            "Exact",
        ),
        (
            "use.ts",
            "function id(this: void, {p = () => 8}: any) { return p; }",
            "id",
            "NameOnly",
        ),
        (
            "use.ts",
            "function id<T>(p: T, options?: { eval?: boolean }) { return p; }",
            "id",
            "Exact",
        ),
        (
            "use.js",
            "function id(p, /* eval */ q) { return p; }",
            "id",
            "Exact",
        ),
        (
            "use.js",
            "function id(p, q = 'eval') { return p; }",
            "id",
            "Exact",
        ),
        (
            "use.js",
            "function id(p, q = eval('p = () => 8')) { return p; }",
            "id",
            "NameOnly",
        ),
        ("use.ts", id, "(id)", "Exact"),
        ("use.ts", id, "(id as typeof id)", "Exact"),
        ("use.ts", id, "(id satisfies typeof id)", "Exact"),
        ("use.ts", id, "id!", "Exact"),
        ("use.ts", id, "(<typeof id>id)", "Exact"),
        ("use.ts", id, "id?.", "Exact"),
        ("use.js", "function id(p) { return p; }", "id?.", "Exact"),
        (
            "use.ts",
            "function id<T>(p: T) { return p; } const alias = id;",
            "(alias)",
            "NameOnly",
        ),
        ("use.ts", memo, "UI.memo!", "Exact"),
        ("use.ts", memo, "(UI.memo)", "Exact"),
        ("use.ts", memo, "UI?.memo", "NameOnly"),
        (
            "use.js",
            "const UI = { memo(p) { return p; } };",
            "UI?.memo",
            "NameOnly",
        ),
    ] {
        let source =
            format!("{helper}\nconst x = {callee}(() => 7);\nfunction run() {{ return x(); }}\n");
        let graph = super::js_wrapped_export_test::graph(&[(file, &source)]);
        let sites = super::js_free_single_demotion_test::sites(&graph, file);
        let want = format!("L3 x: {grade} local_def {file}:x@2-2");
        let actual = sites.iter().find(|site| site.starts_with("L3 x: "));
        if actual != Some(&want) {
            failures.push(format!("{source}expected {want}, got {actual:?}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The data flow keeps deciding by the binding grade: the argument still reaches the parameter.
#[test]
fn the_binding_grade_is_unchanged() {
    let source = "const x = later((v) => v);\nexport function run() { return x(1); }\n";
    let graph = super::js_wrapped_export_test::graph(&[("use.tsx", source)]);
    let sites: Vec<_> = graph.calls.values().flatten().collect();
    let site = sites.iter().find(|site| site.callee_name == "x").unwrap();
    let exact = prism::resolution::ResolutionConfidence::Exact;
    let binding = graph.resolve_call_site_binding(site);
    assert_eq!(binding.resolved[0].confidence, exact);
}
