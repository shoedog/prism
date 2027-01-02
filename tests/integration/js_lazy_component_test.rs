//! `const Page = lazy(() => import('./Page'))`: the name renders the default export of the module.
use super::js_free_single_demotion_test::sites;
use super::js_wrapped_export_test::graph;

const PAGE: &str =
    "export default function Page() { return null; }\nexport function X() { return null; }\n";
const NO_DEFAULT: &str = "export function X() { return null; }\n";
const LAZY: &str = "import { lazy } from 'react'; const Page = lazy(() => import('./Page'));";

/// What `<Page />` of `app.tsx` links to when `Page` is declared by `head`.
fn page(head: &str, module: &str) -> String {
    let app = format!("{head}\nexport function App() {{ return <Page />; }}\n");
    let graph = graph(&[("Page.tsx", module), ("app.tsx", &app)]);
    let of: Vec<_> = sites(&graph, "app.tsx")
        .into_iter()
        .filter(|site| site.contains(" Page: "))
        .collect();
    assert_eq!(of.len(), 1, "{app}");
    of[0].split_once(": ").unwrap().1.to_string()
}

#[test]
fn a_lazy_component_is_the_default_export_of_its_module() {
    for head in [
        "import { lazy } from 'react'; const Page = lazy(() => import('./Page'));",
        "import { lazy as l } from 'react'; const Page = l(() => import('./Page'));",
        "import React from 'react'; const Page = React.lazy(() => import('./Page'));",
        "import * as React from 'react'; const Page = React.lazy(() => import(/* chunk */ './Page'));",
        "import { lazy } from 'react'; const Page = lazy(async (/* none */) => import('./Page'));",
    ] {
        assert_eq!(
            page(head, PAGE),
            "Exact import_member Page.tsx:Page@1-1",
            "{head}"
        );
    }
}

#[test]
fn any_other_loader_stays_a_name_guess() {
    for head in [
        // Not React's `lazy`.
        "import { lazy } from './lazy'; const Page = lazy(() => import('./Page'));",
        "const Page = lazy(() => import('./Page'));",
        // Another member of the module.
        "import { lazy } from 'react'; const Page = lazy(() => import('./Page').then((m) => ({ default: m.X })));",
        // The path is not one literal.
        "import { lazy } from 'react'; const Page = lazy(() => import(`./${name}`));",
        "import { lazy } from 'react'; const Page = lazy(() => { return import('./Page'); });",
    ] {
        assert_eq!(
            page(head, PAGE),
            "NameOnly local_def app.tsx:Page@1-1",
            "{head}"
        );
    }
}

#[test]
fn a_written_name_or_a_module_without_a_default_export_is_not_followed() {
    let written =
        "import { lazy } from 'react'; let Page = lazy(() => import('./Page')); Page = other;";
    assert!(!page(written, PAGE).contains("Page.tsx"));
    assert!(!page(LAZY, NO_DEFAULT).contains("Page.tsx"));
}

#[test]
fn only_jsx_renders_a_lazy_component() {
    let app = format!(
        "{LAZY}\nexport function App(x: number) {{\n  Page();\n  Page?.();\n  \
         Page<number>(x);\n  return <Page />;\n}}\n"
    );
    let graph = graph(&[("Page.tsx", PAGE), ("app.tsx", &app)]);
    let page_sites: Vec<_> = sites(&graph, "app.tsx")
        .into_iter()
        .filter(|site| site.contains(" Page: "))
        .collect();
    assert_eq!(
        page_sites,
        [
            "L3 Page: NameOnly local_def app.tsx:Page@1-1",
            "L4 Page: NameOnly local_def app.tsx:Page@1-1",
            "L5 Page: NameOnly local_def app.tsx:Page@1-1",
            "L6 Page: Exact import_member Page.tsx:Page@1-1",
        ]
    );
    let stats = prism::navigation::queries::call_stats(&graph);
    assert_eq!(stats["local_binding_may_call"]["may_call"], 3);
}

#[test]
fn a_repository_react_mapping_keeps_its_main_answer() {
    use super::js_paths_common::{config, graph, write};

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "tsconfig.json",
        &config(serde_json::json!({"react": ["shim.ts"]})),
    );
    write(
        root,
        "app.tsx",
        &format!("{LAZY}\nexport function App() {{ return <Page />; }}\n"),
    );
    let mut outcomes = Vec::new();
    for (shim, module) in [
        (
            "function Stub() {}\nexport function lazy() { return Stub; }",
            PAGE,
        ),
        (
            "function Stub() {}\nexport function lazy() { return Stub; }",
            NO_DEFAULT,
        ),
        ("export function lazy() { return {}; }", PAGE),
    ] {
        write(root, "shim.ts", shim);
        write(root, "Page.tsx", module);
        let graph = graph(root);
        let rows = sites(&graph, "app.tsx");
        assert!(
            rows.iter()
                .any(|row| row.starts_with("L1 lazy: Exact import_member shim.ts:lazy@")),
            "{rows:?}"
        );
        outcomes.push(
            rows.into_iter()
                .find(|row| row.starts_with("L2 Page: "))
                .unwrap(),
        );
    }
    assert_eq!(
        outcomes,
        [
            "L2 Page: Exact local_def shim.ts:Stub@1-1",
            "L2 Page: Exact local_def shim.ts:Stub@1-1",
            "L2 Page: NameOnly local_def app.tsx:Page@1-1",
        ]
    );
}

#[test]
fn an_unproved_lazy_default_keeps_the_shadowed_function_possible() {
    let head = "import { lazy } from 'react';\nfunction Page() { return null; }\n\
                { const Page = lazy(() => import('./Page'));";
    let app = format!("{head}\n  function App() {{ return <Page />; }}\n}}\n");
    let graph = graph(&[("Page.tsx", NO_DEFAULT), ("app.tsx", &app)]);
    let rows = sites(&graph, "app.tsx");
    let outcome = rows
        .iter()
        .find(|row| row.starts_with("L4 Page: "))
        .unwrap();
    assert!(
        outcome.contains("NameOnly local_def app.tsx:Page@2-2"),
        "{outcome}"
    );
    assert!(!outcome.contains("Exact"), "{outcome}");
}

#[test]
fn lazy_requires_a_plain_binding_name() {
    let exact: Vec<_> = ["{ Page }", "[Page]", "{ _init: Page }"]
        .into_iter()
        .filter(|pattern| {
            let head = format!(
                "import {{ lazy }} from 'react'; const {pattern} = lazy(() => import('./Page'));"
            );
            page(&head, PAGE).contains("Exact")
        })
        .collect();
    assert!(exact.is_empty(), "certified destructured names: {exact:?}");
}

#[test]
fn lazy_refuses_rebinding_and_optional_calls() {
    let exact: Vec<_> = [
        format!("{LAZY} Page = other;"),
        "import { lazy } from 'react'; const Page = lazy?.(() => import('./Page'));".into(),
        "import React from 'react'; const Page = React?.lazy(() => import('./Page'));".into(),
    ]
    .into_iter()
    .filter(|head| page(head, PAGE).contains("Exact"))
    .collect();
    assert!(exact.is_empty(), "certified refused forms: {exact:?}");
}

#[test]
fn lazy_accepts_an_async_loader_and_multiple_plain_declarators() {
    let app = "import { lazy } from 'react';\n\
               const A = lazy(async () => import('./Page')), B = lazy(() => import('./Other'));\n\
               export function App() { return <><A /><B /></>; }\n";
    let graph = graph(&[
        ("app.tsx", app),
        ("Page.tsx", PAGE),
        ("Other.tsx", "export default function Other() {}"),
    ]);
    let rows: Vec<_> = sites(&graph, "app.tsx")
        .into_iter()
        .filter(|row| row.starts_with("L3 A: ") || row.starts_with("L3 B: "))
        .collect();
    assert_eq!(
        rows,
        [
            "L3 A: Exact import_member Page.tsx:Page@1-1",
            "L3 B: Exact import_member Other.tsx:Other@1-1"
        ]
    );
}

/// What `<Page />` links to when `import('SPEC')` meets these files.
fn rendered(spec: &str, files: &[(&str, &str)]) -> String {
    let app = format!(
        "{}\nexport function App() {{ return <Page />; }}\n",
        LAZY.replace("./Page", spec)
    );
    let mut all = files.to_vec();
    all.push(("app.tsx", &app));
    let rows = sites(&graph(&all), "app.tsx");
    let row = rows.iter().find(|row| row.contains(" Page: ")).unwrap();
    row.split_once(": ").unwrap().1.to_string()
}

#[test]
fn lazy_needs_one_file_for_the_module() {
    const GUESS: &str = "NameOnly local_def app.tsx:Page@1-1";
    const EXACT: &str = "Exact import_member Page.tsx:Page@1-1";
    for (rival, want) in [
        ("Page.js", GUESS),
        ("Page.native.tsx", GUESS),
        ("Page.web.js", GUESS),
        ("Page.test.tsx", EXACT),
        ("Page.stories.tsx", EXACT),
        ("Pages.js", EXACT),
    ] {
        let of = rendered("./Page", &[("Page.tsx", PAGE), (rival, PAGE)]);
        assert_eq!(of, want, "{rival}");
    }
    let index = ("home/index.ts", "export { default } from './Page';\n");
    let page = ("home/Page.tsx", PAGE);
    assert_eq!(
        rendered("./home", &[index, page]),
        "Exact import_member home/Page.tsx:Page@1-1"
    );
    for rival in ["home/Page.native.tsx", "home/Page.js"] {
        let of = rendered("./home", &[index, page, (rival, PAGE)]);
        assert_eq!(of, GUESS, "{rival}");
    }
}

#[test]
fn the_default_of_a_commonjs_module_is_its_exports_object() {
    let member = "exports.default = function Cjs() { return null; };\n";
    let whole = "module.exports = function Cjs() { return null; };\n";
    let barrel = "export { default } from './Page.cjs';\n";
    let guess = "NameOnly local_def app.tsx:Page@1-1";
    let exact = "Exact import_member Page.cjs:Cjs@1-1";
    assert_eq!(rendered("./Page.cjs", &[("Page.cjs", member)]), guess);
    assert_eq!(rendered("./Page.cjs", &[("Page.cjs", whole)]), exact);
    let through = [("Page.cjs", member), ("index.ts", barrel)];
    assert_eq!(rendered("./index", &through), guess);
}

#[test]
fn a_react_of_the_repository_is_not_the_dependency() {
    use super::js_paths_common::{config, graph, write};

    const SHIM: &str = "function Stub() {}\nexport function lazy() { return Stub; }\n";
    const ROOT: &str =
        r#"{"private":true,"workspaces":["packages/*"],"dependencies":{"react":"^18.0.0"}}"#;
    let app = "import * as React from 'react';\nconst Page = React.lazy(() => import('./Page'));\n\
               export function App() { return <Page />; }\n";
    let page = |files: &[(&str, &str)]| {
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), "app.tsx", app);
        write(dir.path(), "Page.tsx", PAGE);
        for (path, text) in files {
            write(dir.path(), path, text);
        }
        let rows = sites(&graph(dir.path()), "app.tsx");
        let row = rows
            .iter()
            .find(|row| row.starts_with("L3 Page: "))
            .unwrap();
        row.split_once(": ").unwrap().1.to_string()
    };
    let mapped = config(serde_json::json!({"react": ["shim.ts"]}));
    let alias = page(&[
        ("tsconfig.json", &mapped),
        ("shim.ts", SHIM),
        ("package.json", ROOT),
    ]);
    assert!(!alias.contains("Page.tsx"), "{alias}");
    let package = page(&[
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/*"],"dependencies":{"react":"*"}}"#,
        ),
        (
            "packages/react/package.json",
            r#"{"name":"react","version":"1.0.0","main":"index.ts"}"#,
        ),
        ("packages/react/index.ts", SHIM),
    ]);
    assert!(!package.contains("Page.tsx"), "{package}");
    // A file that extends the types of `react` hides neither of the two.
    let types = (
        "types.ts",
        "export {};\ndeclare module 'react' { interface Attributes { css?: string } }\n",
    );
    let alias = page(&[
        ("tsconfig.json", &mapped),
        ("shim.ts", SHIM),
        ("package.json", ROOT),
        types,
    ]);
    assert!(!alias.contains("Page.tsx"), "{alias}");
    let package = page(&[
        (
            "package.json",
            r#"{"private":true,"workspaces":["packages/*"],"dependencies":{"react":"*"}}"#,
        ),
        (
            "packages/react/package.json",
            r#"{"name":"react","version":"1.0.0","main":"index.ts"}"#,
        ),
        ("packages/react/index.ts", SHIM),
        types,
    ]);
    assert!(!package.contains("Page.tsx"), "{package}");
    let extended = page(&[("package.json", ROOT), types]);
    assert_eq!(extended, "Exact import_member Page.tsx:Page@1-1");
    let dependency = page(&[("package.json", ROOT)]);
    assert_eq!(dependency, "Exact import_member Page.tsx:Page@1-1");
}
