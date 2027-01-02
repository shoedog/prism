//! `const Page = lazy(() => import('./Page'))`: the name renders the default export of the module.
use super::js_free_single_demotion_test::sites;
use super::js_wrapped_export_test::graph;

const PAGE: &str =
    "export default function Page() { return null; }\nexport function X() { return null; }\n";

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
    let lazy = "import { lazy } from 'react'; const Page = lazy(() => import('./Page'));";
    assert!(!page(lazy, "export function X() { return null; }\n").contains("Page.tsx"));
}
