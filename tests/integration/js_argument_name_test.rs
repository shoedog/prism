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
    for argument in ["() => 7", "function callback() { return 7; }"] {
        let source = format!(
            "function x() {{ return 42; }}\n\
             function id(f) {{ return f; }}\n\
             export function run() {{\n\
               const x = id({argument});\n\
               return x();\n\
             }}\n\
             export function control() {{ return x(); }}\n"
        );
        let graph = super::js_wrapped_export_test::graph(&[("use.tsx", &source)]);
        let sites = super::js_free_single_demotion_test::sites(&graph, "use.tsx");
        let calls: Vec<_> = sites.iter().filter(|site| site.contains(" x: ")).collect();
        assert_eq!(calls.len(), 2, "{source}");
        assert_eq!(calls[1], "L7 x: Exact local_def use.tsx:x@1-1");
        let want = if argument.starts_with("function") {
            "L5 x: NameOnly local_def use.tsx:x@1-1"
        } else {
            "L5 x: NameOnly local_def use.tsx:x@1-1, NameOnly local_def use.tsx:x@4-4"
        };
        assert_eq!(calls[0], want, "{source}");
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
