//! Slice 1a: the fixture trees of `alias/rows_1a.json` (26 admitted, 54 refused, 3 known limits),
//! each through the loader, the route table and the call edge, and the builds the table cannot
//! come from. In a row `tree` maps a path to its text (`null`: a function `f` naming the file),
//! `want` is the certified file, a refusal reason, or `route proved, no edge (..)`.
use crate::call_graph::CallGraph;
use crate::resolution::ResolutionConfidence;
use std::collections::BTreeMap;

#[derive(serde::Deserialize)]
struct Row {
    id: String,
    tree: BTreeMap<String, Option<String>>,
    spec: String,
    want: String,
    importer: String,
    terminal: Option<String>,
}

fn rows() -> Vec<Row> {
    serde_json::from_str(include_str!("alias/rows_1a.json")).unwrap()
}

/// The checkout sits two directories below the temporary one: some rows place files above it.
pub(crate) fn checkout(files: &[(&str, &str)]) -> (tempfile::TempDir, std::path::PathBuf) {
    let d = tempfile::TempDir::new().unwrap();
    let root = d.path().join("w/r");
    std::fs::create_dir_all(&root).unwrap();
    for (path, text) in files {
        put(&root, path, text);
    }
    (d, root)
}

fn put(root: &std::path::Path, path: &str, text: &str) {
    let full = match path.strip_prefix("../") {
        Some(above) => root.parent().unwrap().join(above),
        None => root.join(path),
    };
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(full, text).unwrap();
}

fn write(row: &Row) -> (tempfile::TempDir, std::path::PathBuf) {
    let (d, root) = checkout(&[]);
    let main = format!(
        "import {{ f }} from '{}';\nexport function run() {{ f(); }}\nf();\n",
        row.spec
    );
    put(&root, &row.importer, &main);
    for (path, text) in &row.tree {
        let body = format!("export function f() {{ return '{path}'; }}\n");
        let text = match text.as_deref() {
            Some(t) if *path == row.importer => {
                t.replace("\nf();", "\nexport function run() { f(); }\nf();")
            }
            Some(t) => t.to_owned(),
            None => body,
        };
        put(&root, path, &text);
    }
    (d, root)
}

pub(super) fn graph(root: &std::path::Path) -> CallGraph {
    let repo = crate::repo_loader::load_repo(root).unwrap();
    CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref())
}

fn counters(root: &std::path::Path) -> serde_json::Value {
    crate::navigation::queries::call_stats(&graph(root))["js_module_routes"].clone()
}

/// The Exact targets of every call of `name` in `file`, by caller: one entry per site.
pub(crate) fn exact(cg: &CallGraph, file: &str, name: &str) -> Vec<(String, Vec<String>)> {
    let mut out = Vec::new();
    for site in cg.calls.values().flatten() {
        if site.caller.file == file && site.callee_name == name {
            let targets = cg.resolve_call_site_full(site).resolved;
            let targets = targets
                .iter()
                .filter(|t| t.confidence == ResolutionConfidence::Exact)
                .map(|t| format!("{}#{}", t.target.file, t.target.name))
                .collect();
            out.push((site.caller.name.clone(), targets));
        }
    }
    out.sort();
    out.dedup();
    out
}

/// The route as the row spells it: the file of an alias proof, else the reason.
pub(super) fn answer(cg: &CallGraph, importer: &str, spec: &str) -> String {
    let route = serde_json::to_value(cg.js_module_route(importer, spec).expect("a row")).unwrap();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    if route["file"]["proof"] == "alias" {
        text(&route["file"]["file"])
    } else {
        text(&route["unknown"]["reason"])
    }
}

fn check(prefixes: &[char], count: usize) {
    let rows: Vec<Row> = rows()
        .into_iter()
        .filter(|r| r.id.starts_with(prefixes))
        .collect();
    assert_eq!(rows.len(), count);
    let mut wrong = Vec::new();
    for row in &rows {
        let (_d, root) = write(row);
        let cg = graph(&root);
        let barrel = row.want.starts_with("route proved");
        let want = if barrel {
            "src/lib/index.ts"
        } else {
            row.want.split(" (").next().unwrap()
        };
        let got = answer(&cg, &row.importer, &row.spec);
        if got != want {
            wrong.push(format!("{}: route {got}, want {want}", row.id));
        }
        let sites = exact(&cg, &row.importer, "f");
        assert!(sites.len() >= 2, "{}: {sites:?}", row.id);
        let source = [".ts", ".tsx"].iter().any(|e| want.ends_with(e)) && !barrel;
        let edge: Vec<String> = if source {
            let file = row.terminal.as_deref().unwrap_or(want);
            let name = if row.id.starts_with("A14") { "g" } else { "f" };
            vec![format!("{file}#{name}")]
        } else {
            Vec::new()
        };
        for (caller, targets) in sites {
            if targets != edge {
                wrong.push(format!(
                    "{}: {caller} -> {targets:?}, want {edge:?}",
                    row.id
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn admitted_rows_name_one_file_and_get_the_edge() {
    check(&['A'], 25);
}

#[test]
fn refused_rows_carry_their_reason_and_no_edge() {
    check(&['R'], 55);
}

#[test]
fn known_limit_rows_are_admitted() {
    check(&['K'], 3);
}

pub(super) const PATHS: &str = r#"{"compilerOptions":{"moduleResolution":"bundler","module":"esnext","paths":{"@/*":["./src/*"]}}}"#;
const X: &str = "export function f() { return 1; }\nexport default function d() { return 2; }\n";

// Section 4: an ESM named or default import only.
#[test]
fn require_namespace_and_type_imports_keep_refusing_an_alias() {
    let (_d, root) = checkout(&[
        ("tsconfig.json", PATHS),
        ("src/x.ts", X),
        (
            "src/esm.ts",
            "import d, { f as g } from '@/x';\nexport function run() { d(); g(); }\n",
        ),
        (
            "src/ns.ts",
            "import * as ns from '@/x';\nexport function run() { ns.f(); }\n",
        ),
        (
            "src/req.js",
            "const { f } = require('@/x');\nconst m = require('@/x');\nfunction run() { f(); m.f(); }\n",
        ),
        (
            "src/types.ts",
            "import type { f } from '@/x';\nimport { type f as g } from '@/x';\nexport function run() { f(); g(); }\n",
        ),
        (
            "src/both.ts",
            "import * as ns from '@/x';\nimport { f as g } from '@/x';\nexport function run() { ns.f(); g(); }\nexport const h = () => ns.f();\n",
        ),
    ]);
    let cg = graph(&root);
    let one = |file: &str, name: &str| exact(&cg, file, name);
    let run = |t: &[&str]| {
        vec![(
            "run".to_owned(),
            t.iter().map(|t| (*t).to_owned()).collect::<Vec<_>>(),
        )]
    };
    assert_eq!(one("src/esm.ts", "g"), run(&["src/x.ts#f"]));
    assert_eq!(one("src/esm.ts", "d"), run(&["src/x.ts#d"]));
    assert_eq!(one("src/both.ts", "g"), run(&["src/x.ts#f"]));
    for (file, name) in [
        ("src/ns.ts", "ns.f"),
        ("src/ns.ts", "f"),
        ("src/types.ts", "f"),
        ("src/types.ts", "g"),
        ("src/req.js", "f"),
        ("src/req.js", "m.f"),
        ("src/both.ts", "ns.f"),
        ("src/both.ts", "f"),
    ] {
        let sites = one(file, name);
        assert!(
            sites.iter().all(|(_, t)| t.is_empty()),
            "{file} {name}: {sites:?}"
        );
    }
}

// A component made by an imported factory that takes a loader arrow (`const Modal = lazily(() =>
// import(..))`): `<Modal/>` renders the component the factory returns, never the loader, which
// takes the constant's name.
#[test]
fn a_component_from_an_imported_factory_is_the_one_it_returns() {
    let main = "import { lazily } from '@/lazily';\nconst Modal = lazily(() => import('./modal'));\nexport function Page() { return <Modal />; }\n";
    let (_d, root) = checkout(&[
        ("tsconfig.json", PATHS),
        (
            "src/lazily.tsx",
            "import { forwardRef } from 'react';\nexport function lazily(load: () => Promise<unknown>) {\n  const Lazy = forwardRef(function Lazy(props, ref) { load(); return null; });\n  return Lazy;\n}\n",
        ),
        ("src/modal.tsx", "export default function M() { return null; }\n"),
        ("src/main.tsx", main),
    ]);
    assert_eq!(
        exact(&graph(&root), "src/main.tsx", "Modal"),
        [("Page".to_owned(), vec!["src/lazily.tsx#Lazy".to_owned()])]
    );
}

// Known limit, the rule for anonymous callers and not certificate A's: a module with a re-export
// prism cannot resolve gives them NameOnly, through an alias as through a relative import.
#[test]
fn an_anonymous_caller_of_a_module_with_an_unresolved_reexport_stays_nameonly() {
    let grades = |spec: &str, module: &str| {
        let main =
            format!("import {{ f }} from '{spec}';\nit('x', () => {{ f(); }});\nfunction run() {{ f(); }}\n");
        let (_d, root) = checkout(&[
            ("tsconfig.json", PATHS),
            ("src/x.ts", module),
            ("src/main.ts", &main),
        ]);
        let cg = graph(&root);
        let mut out: Vec<(bool, ResolutionConfidence)> = Vec::new();
        for site in cg.calls.values().flatten() {
            if site.caller.file == "src/main.ts" && site.callee_name == "f" {
                let found = cg.resolve_call_site_full(site).resolved;
                assert_eq!(found.len(), 1, "{spec}");
                out.push((site.caller.name == "run", found[0].confidence));
            }
        }
        out.sort_by_key(|(named, _)| *named);
        out
    };
    use ResolutionConfidence::{Exact, NameOnly};
    let open = format!("{X}export {{ screen }} from 'package';\n");
    for spec in ["@/x", "./x"] {
        assert_eq!(grades(spec, &open), [(false, NameOnly), (true, Exact)]);
        assert_eq!(grades(spec, X), [(false, Exact), (true, Exact)]);
    }
}

// Section 4: a build without scope inputs certifies nothing.
#[test]
fn a_build_without_scope_inputs_gets_no_certified_edge() {
    let (_d, root) = checkout(&[
        ("tsconfig.json", PATHS),
        ("src/x.ts", X),
        (
            "src/main.ts",
            "import { f } from '@/x';\nexport function run() { f(); }\n",
        ),
    ]);
    let repo = crate::repo_loader::load_repo(&root).unwrap();
    let bare = CallGraph::build_with_scope_graph_inputs(&repo.files, None);
    assert_eq!(
        exact(&bare, "src/main.ts", "f"),
        [("run".to_owned(), Vec::new())]
    );
    assert!(bare.js_module_route("src/main.ts", "@/x").is_none());
    assert_eq!(
        exact(&graph(&root), "src/main.ts", "f"),
        [("run".to_owned(), vec!["src/x.ts#f".to_owned()])],
        "control: with the inputs the edge is there"
    );
}

// Section 3A and section 2: the counters of `nav call-stats`.
#[test]
fn call_stats_counts_the_alias_rows() {
    let row = |id: &str| rows().into_iter().find(|r| r.id.starts_with(id)).unwrap();
    let of = |id: &str| {
        let (_d, root) = write(&row(id));
        counters(&root)
    };
    let a01 = of("A01");
    assert_eq!(a01["proof"]["alias"], 1, "{a01:#}");
    for key in [
        "alias_reference_output",
        "alias_bundler_elsewhere",
        "alias_types_uninstalled",
        "alias_merged_refused",
        "bundler_computed_alias",
    ] {
        assert_eq!(a01[key], 0, "{key} {a01:#}");
    }
    for id in ["K01", "K02"] {
        let v = of(id);
        assert_eq!(v["alias_reference_output"], 1, "{id} {v:#}");
    }
    let v = of("A22");
    assert_eq!(v["bundler_computed_alias"], 1, "{v:#}");
    // The limit is per configuration: an entry of jest's table hides no computed webpack table.
    let mut both = row("A22");
    let jest =
        "module.exports = { moduleNameMapper: { '^@acme/core$': '<rootDir>/packages/core/src' } };";
    both.tree.insert("jest.config.js".into(), Some(jest.into()));
    let (_d, root) = write(&both);
    let v = counters(&root);
    assert_eq!(v["proof"]["alias"], 1, "{v:#}");
    assert_eq!(v["bundler_computed_alias"], 1, "{v:#}");
    let v = of("A23");
    assert_eq!(v["alias_bundler_elsewhere"], 1, "{v:#}");
    let v = of("R25");
    assert_eq!(v["unknown"]["alias_bundler_conflict"], 1, "{v:#}");
}

// Limit 4: a declared `@types/*` package that is not installed, read automatically.
#[test]
fn a_declared_type_package_that_is_not_installed_is_counted() {
    let build = |types: &str, installed: bool| {
        let config = PATHS.replace(r#""paths""#, &format!("{types}\"paths\""));
        let mut files = vec![
            (
                "package.json",
                r#"{"name":"r","devDependencies":{"@types/mock":"^1"}}"#,
            ),
            ("tsconfig.json", config.as_str()),
            ("src/x.ts", X),
            (
                "src/main.ts",
                "import { f } from '@/x';\nexport function run() { f(); }\n",
            ),
        ];
        if installed {
            files.push(("node_modules/@types/mock/index.d.ts", "export {};"));
        }
        let (_d, root) = checkout(&files);
        let v = counters(&root);
        assert_eq!(v["proof"]["alias"], 1, "{v:#}");
        v["alias_types_uninstalled"].clone()
    };
    assert_eq!(build("", false), 1);
    assert_eq!(build("", true), 0);
    assert_eq!(build(r#""types":[],"#, false), 0);
}

// The merged paths lane (`moduleResolution: node`) answers first; a row A refuses is counted.
#[test]
fn a_merged_row_stands_and_is_counted_where_the_certificate_refuses() {
    let merged = PATHS.replace("bundler", "node");
    let files = [
        ("tsconfig.json", merged.as_str()),
        ("src/x.ts", X),
        (
            "src/main.ts",
            "import { f } from '@/x';\nexport function run() { f(); }\n",
        ),
        (
            "vite.config.js",
            "export default { resolve: { alias: { '@': process.env.SRC } } };\n",
        ),
    ];
    let (_d, root) = checkout(&files);
    let cg = graph(&root);
    assert_eq!(
        exact(&cg, "src/main.ts", "f"),
        [("run".to_owned(), vec!["src/x.ts#f".to_owned()])]
    );
    let v = counters(&root);
    assert_eq!(v["alias_merged_refused"], 1, "{v:#}");
    assert_eq!(v["unknown"]["alias_bundler_unread"], 1, "{v:#}");
}

/// C7 values and table order beyond the rows file. Each row is a `vite.config.ts` above the
/// importer of `@/x`; the empty reason is the certified `src/x.ts`.
#[test]
fn bundler_values_are_read_from_a_closed_list() {
    const URL: &str = "import { fileURLToPath } from 'node:url';\n";
    const DIRNAME: &str = "import { dirname } from 'path';\n";
    let table = |head: &str, value: &str| {
        format!("{head}export default {{ resolve: {{ alias: {{ '@': {value} }} }} }};\n")
    };
    let unread = "alias_bundler_unread";
    let rows = [
        // `dirname(fileURLToPath(import.meta.url))` is `__dirname` (ruling of 2026-12-22).
        (
            table(
                &format!("{URL}import path from 'path';\nconst root = path.dirname(fileURLToPath(import.meta.url));\n"),
                "path.resolve(root, 'src')",
            ),
            "",
        ),
        (
            table(
                &format!("{URL}{DIRNAME}import * as p from 'node:path';\n"),
                "p.join(dirname(fileURLToPath(import.meta.url)), 'src')",
            ),
            "",
        ),
        (
            table(
                &format!("{URL}import path from 'path';\nconst dirname = (p) => p + '/alt';\n"),
                "path.join(dirname(fileURLToPath(import.meta.url)), 'src')",
            ),
            unread,
        ),
        (
            table(
                &format!("{URL}{DIRNAME}import path from 'path';\nfunction g(dirname) {{ return dirname; }}\n"),
                "path.join(dirname(fileURLToPath(import.meta.url)), 'src')",
            ),
            unread,
        ),
        (
            table(
                &format!("{URL}{DIRNAME}import path from 'path';\n"),
                "path.join(dirname(dirname(fileURLToPath(import.meta.url))), 'src')",
            ),
            unread,
        ),
        // The base is one `const`; a `let` or a rebound `path` is not read.
        (
            table(
                "import path from 'path';\nlet root = __dirname;\n",
                "path.resolve(root, 'src')",
            ),
            unread,
        ),
        (
            table(
                "import path from './path';\n",
                "path.resolve(__dirname, 'src')",
            ),
            unread,
        ),
        // A later assignment to the table, and a table behind its one name.
        (
            "import path from 'path';\nconst c = { resolve: { alias: { '@': path.resolve(__dirname, 'src') } } };\nc.resolve.alias['@'] = '/alt';\nexport default c;\n".to_owned(),
            unread,
        ),
        (
            "import path from 'path';\nconst shared = { '@': path.resolve(__dirname, 'alt') };\nexport default { resolve: { alias: shared } };\n".to_owned(),
            "alias_bundler_conflict",
        ),
        // A regular expression replaces what it matches.
        (
            "import path from 'path';\nexport default { resolve: { alias: [{ find: /^@\\/(.*?)/, replacement: path.resolve(__dirname, 'src/$1') }] } };\n".to_owned(),
            "",
        ),
        (
            "import path from 'path';\nexport default { resolve: { alias: [{ find: /^@\\/(.*)$/, replacement: path.resolve(__dirname, 'alt/$1') }] } };\n".to_owned(),
            "alias_bundler_conflict",
        ),
    ];
    let mut wrong = Vec::new();
    for (config, reason) in rows {
        let (_d, root) = checkout(&[
            ("tsconfig.json", PATHS),
            ("vite.config.ts", &config),
            ("src/x.ts", X),
            ("alt/x.ts", X),
            (
                "src/main.ts",
                "import { f } from '@/x';\nexport function run() { f(); }\n",
            ),
        ]);
        let got = answer(&graph(&root), "src/main.ts", "@/x");
        let want = if reason.is_empty() {
            "src/x.ts"
        } else {
            reason
        };
        if got != want {
            wrong.push(format!("{got}, want {want}:\n{config}"));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
