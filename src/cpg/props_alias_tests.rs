//! #1256: the props of a JSX element whose component is imported through a certified tsconfig
//! `paths` alias (plan 3.1). Every fixture is a real tree loaded by `load_repo`, so the alias
//! certificate runs. An edge is a data-flow edge between two files.

use super::props_generated_tests::{endpoint, Access, Endpoint};
use super::{CodePropertyGraph, CpgEdge, FlowConfidence};
use crate::api::{nav_session, NavOptions};
use crate::cpg_cache::{self, CacheResult, SaveOutcome};
use crate::navigation::queries::{call_stats, dfg_edge_dump};
use crate::navigation::NavigationSession;
use crate::reasoning::{seeds::SeedSpec, taint_reaches::taint_reaches, types::Reachability};
use crate::repo_loader::LoadedRepo;
use crate::resolution::js_ts::routes::alias_tests::{checkout, exact};
use petgraph::visit::EdgeRef;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub(crate) const CONFIG: &str = r#"{"compilerOptions":{"jsx":"react-jsx","module":"esnext","moduleResolution":"bundler","paths":{"@app/*":["./src/*"]}},"include":["src"]}"#;
pub(crate) const CARD: &str = "export function Card({ html }: { html: string }) {\n  return <div dangerouslySetInnerHTML={{ __html: html }} />;\n}\n";
const EDGE: &str = "src/One.tsx:text@2 -> src/Card.tsx:html@1";

/// `src/One.tsx`: the import on line 1, the element on line 2.
pub(crate) fn one(import: &str, tag: &str) -> String {
    format!("{import}\nexport function One({{ text }}: {{ text: string }}) {{ return <{tag} html={{text}} />; }}\n")
}

fn direct() -> String {
    one("import { Card } from \"@app/Card\";", "Card")
}

/// The data-flow edges between two files.
pub(crate) fn cross_edges(cpg: &CodePropertyGraph) -> BTreeSet<String> {
    dfg_edge_dump(cpg)
        .into_iter()
        .filter(|e| e.from.file != e.to.file)
        .map(|e| {
            let (f, t) = (e.from, e.to);
            format!(
                "{}:{}@{} -> {}:{}@{}",
                f.file, f.path, f.line, t.file, t.path, t.line
            )
        })
        .collect()
}

/// The tree with `tsconfig.json` (unless the files bring their own), loaded as a session.
fn session(files: &[(&str, &str)]) -> (tempfile::TempDir, NavigationSession) {
    let mut tree = files.to_vec();
    if !files.iter().any(|(path, _)| *path == "tsconfig.json") {
        tree.insert(0, ("tsconfig.json", CONFIG));
    }
    let (dir, root) = checkout(&tree);
    let options = NavOptions {
        no_cache: true,
        ..Default::default()
    };
    let session = nav_session(&root, &options).unwrap();
    (dir, session)
}

/// Whether the value on `source` line 2 reaches line 2 of `sink`.
fn reached(session: &NavigationSession, source: &str, sink: &str) -> Reachability {
    let at = |file: &str| SeedSpec::Loc {
        file: file.into(),
        line: 2,
    };
    let found = taint_reaches(session, &[at(source)], Some(&[at(sink)])).unwrap();
    found.reasoning.unwrap().reachability.unwrap()
}

/// The `dfg_props` counter `key` of the built graph.
fn counter(session: &NavigationSession, key: &str) -> usize {
    let props = &session.index.cpg.dfg_label_stats.dfg_props;
    props.get(key).copied().unwrap_or(0)
}

/// The Exact callees of the elements and calls of `name` in `src/One.tsx`.
fn callees(session: &NavigationSession, name: &str) -> Vec<String> {
    let sites = exact(&session.index.cpg.call_graph, "src/One.tsx", name);
    sites.into_iter().flat_map(|(_, targets)| targets).collect()
}

struct Admitted {
    name: &'static str,
    files: Vec<(&'static str, String)>,
    /// The file that declares the component.
    target: &'static str,
}

fn admitted() -> Vec<Admitted> {
    let card = |name, files: &[(&'static str, &str)], target| Admitted {
        name,
        files: files.iter().map(|(p, t)| (*p, (*t).to_owned())).collect(),
        target,
    };
    let body = "({ html }: { html: string }) {\n  return <div dangerouslySetInnerHTML={{ __html: html }} />;\n}\n";
    let default_function = format!("export default function Card{body}");
    let default_name = format!("function Card{body}export default Card;\n");
    let barrel = "export { Card } from \"./Card\";\n";
    let default_barrel = "export { default as Card } from \"./Card\";\n";
    let default_import = one("import Card from \"@app/Card\";", "Card");
    let ui = one("import { Card } from \"@app/ui\";", "Card");
    let two = CONFIG.replace("\"include\"", "\"composite\":true,\"include\"");
    vec![
        card(
            "direct",
            &[("src/Card.tsx", CARD), ("src/One.tsx", &direct())],
            "src/Card.tsx",
        ),
        card(
            "export default function",
            &[
                ("src/Card.tsx", &default_function),
                ("src/One.tsx", &default_import),
            ],
            "src/Card.tsx",
        ),
        card(
            "export default name",
            &[
                ("src/Card.tsx", &default_name),
                ("src/One.tsx", &default_import),
            ],
            "src/Card.tsx",
        ),
        card(
            "renamed import",
            &[
                ("src/Card.tsx", CARD),
                (
                    "src/One.tsx",
                    &one("import { Card as K } from \"@app/Card\";", "K"),
                ),
            ],
            "src/Card.tsx",
        ),
        card(
            "directory index owns the export",
            &[("src/Card/index.tsx", CARD), ("src/One.tsx", &direct())],
            "src/Card/index.tsx",
        ),
        card(
            "one named re-export",
            &[
                ("src/ui/index.ts", barrel),
                ("src/ui/Card.tsx", CARD),
                ("src/One.tsx", &ui),
            ],
            "src/ui/Card.tsx",
        ),
        card(
            "default re-exported by name",
            &[
                ("src/ui/index.ts", default_barrel),
                ("src/ui/Card.tsx", &default_function),
                ("src/One.tsx", &ui),
            ],
            "src/ui/Card.tsx",
        ),
        card(
            "two agreeing configurations",
            &[
                ("tsconfig.app.json", &two),
                ("src/Card.tsx", CARD),
                ("src/One.tsx", &direct()),
            ],
            "src/Card.tsx",
        ),
    ]
}

#[test]
fn an_alias_import_binds_the_props_of_its_element() {
    let mut wrong = Vec::new();
    for case in admitted() {
        let files: Vec<_> = case.files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let (_d, session) = session(&files);
        let tag = if case.name == "renamed import" {
            "K"
        } else {
            "Card"
        };
        let called = callees(&session, tag);
        assert_eq!(
            called,
            [format!("{}#Card", case.target)],
            "{}: control, the call",
            case.name
        );
        let edges = cross_edges(&session.index.cpg);
        let want = EDGE.replace("src/Card.tsx", case.target);
        if edges != BTreeSet::from([want]) {
            let refused = counter(&session, "refused_target_identity");
            wrong.push(format!("{}: {edges:?}, refused {refused}", case.name));
            continue;
        }
        // A known limit of the walk, the same through a relative import: it looks a site up
        // by the target's own name, so it does not enter an element written under another.
        let verdict = if case.name == "renamed import" {
            Reachability::BoundaryExited
        } else {
            Reachability::Reached
        };
        let got = reached(&session, "src/One.tsx", case.target);
        if got != verdict {
            wrong.push(format!("{}: {got:?}", case.name));
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// A tree whose element gets no props edge: the verdict of the base, pinned.
struct Refused {
    name: &'static str,
    files: Vec<(&'static str, String)>,
    tag: &'static str,
    /// The Exact callees of the element: empty when the call itself has no target.
    called: &'static [&'static str],
}

fn refused() -> Vec<Refused> {
    fn row(
        name: &'static str,
        files: &[(&'static str, &str)],
        tag: &'static str,
        called: &'static [&'static str],
    ) -> Refused {
        Refused {
            name,
            files: files.iter().map(|(p, t)| (*p, (*t).to_owned())).collect(),
            tag,
            called,
        }
    }
    const UI_CARD: &[&str] = &["src/ui/Card.tsx#Card"];
    const SRC_CARD: &[&str] = &["src/Card.tsx#Card"];
    let ui = one("import { Card } from \"@app/ui\";", "Card");
    let barrel = |name, index: &str, called| {
        row(
            name,
            &[
                ("src/ui/index.ts", index),
                ("src/ui/Card.tsx", CARD),
                ("src/One.tsx", &ui),
            ],
            "Card",
            called,
        )
    };
    let through_mid = |name, index: &str, mid: &str, called| {
        row(
            name,
            &[
                ("src/ui/index.ts", index),
                ("src/ui/mid.ts", mid),
                ("src/ui/Card.tsx", CARD),
                ("src/One.tsx", &ui),
            ],
            "Card",
            called,
        )
    };
    let memo = "import { memo } from \"react\";\nexport const Card = memo(function Card({ html }: { html: string }) {\n  return <div dangerouslySetInnerHTML={{ __html: html }} />;\n});\n";
    let namespace = one("import * as UI from \"@app/Card\";", "UI.Card");
    let object = one("import { UI } from \"@app/ui\";", "UI.Card");
    let type_import = one("import type { Card } from \"@app/Card\";", "Card");
    let shadow = "import { Card } from \"@app/Card\";\nexport function One({ text }: { text: string }) { const Card = (p: { html: string }) => <i>{p.html}</i>; return <Card html={text} />; }\n";
    let other_config = CONFIG.replace("./src/*", "./other/*");
    let webpack = "module.exports = { resolve: { alias: { '@app/Card': require('path').resolve(__dirname, 'shim') } } };\n";
    vec![
        barrel(
            "export type * in the index",
            "export type * from \"./Card\";\n",
            &[],
        ),
        through_mid(
            "a hop to a file with export type *",
            "export { Card } from \"./mid\";\n",
            "export type * from \"./Card\";\n",
            &[],
        ),
        barrel(
            "export type { Card }",
            "export type { Card } from \"./Card\";\n",
            &[],
        ),
        barrel(
            "export { type Card }",
            "export { type Card } from \"./Card\";\n",
            &[],
        ),
        barrel("export *", "export * from \"./Card\";\n", UI_CARD),
        barrel(
            "an import exported again",
            "import { Card } from \"./Card\";\nexport { Card };\n",
            UI_CARD,
        ),
        through_mid(
            "two named hops",
            "export { Card } from \"./mid\";\n",
            "export { Card } from \"./Card\";\n",
            UI_CARD,
        ),
        row(
            "import type",
            &[("src/Card.tsx", CARD), ("src/One.tsx", &type_import)],
            "Card",
            &[],
        ),
        row(
            "a wrapped component",
            &[("src/Card.tsx", memo), ("src/One.tsx", &direct())],
            "Card",
            SRC_CARD,
        ),
        row(
            "a member of a namespace",
            &[("src/Card.tsx", CARD), ("src/One.tsx", &namespace)],
            "Card",
            &[],
        ),
        row(
            "a member of an object",
            &[
                (
                    "src/ui.ts",
                    "import { Card } from \"./Card\";\nexport const UI = { Card };\n",
                ),
                ("src/Card.tsx", CARD),
                ("src/One.tsx", &object),
            ],
            "Card",
            &[],
        ),
        row(
            "a bundler table elsewhere maps the alias to another file",
            &[
                ("docs/webpack.config.js", webpack),
                ("docs/shim.tsx", CARD),
                ("src/Card.tsx", CARD),
                ("src/One.tsx", &direct()),
            ],
            "Card",
            SRC_CARD,
        ),
        row(
            "two disagreeing configurations",
            &[
                ("tsconfig.app.json", &other_config),
                ("other/Card.tsx", CARD),
                ("src/Card.tsx", CARD),
                ("src/One.tsx", &direct()),
            ],
            "Card",
            &[],
        ),
        row(
            "card.js beside card/index.tsx",
            &[
                ("src/card.js", "export function Card() { return null; }\n"),
                ("src/card/index.tsx", CARD),
                (
                    "src/One.tsx",
                    &one("import { Card } from \"@app/card\";", "Card"),
                ),
            ],
            "Card",
            &[],
        ),
        row(
            "a local Card shadows the import",
            &[("src/Card.tsx", CARD), ("src/One.tsx", shadow)],
            "Card",
            &["src/One.tsx#Card"],
        ),
    ]
}

#[test]
fn an_unproven_export_route_binds_no_props() {
    let mut wrong = Vec::new();
    for case in refused() {
        let files: Vec<_> = case.files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let (_d, session) = session(&files);
        let (called, edges) = (callees(&session, case.tag), cross_edges(&session.index.cpg));
        if called != case.called || !edges.is_empty() {
            wrong.push(format!("{}: {called:?}, {edges:?}", case.name));
        }
        if case.name.contains("bundler table") {
            let v = call_stats(&session.index.cpg.call_graph);
            assert_eq!(v["js_module_routes"]["alias_bundler_elsewhere"], 1);
        }
    }
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

// The answers of today. An object literal stays closed; a plain formal has its edge already; the
// other controls do not go through the certificate at all.
#[test]
fn object_literals_and_other_routes_answer_as_before() {
    let run = "import { f } from \"@app/f\";\nexport function run(v: string) { f({ a: v }); }\n";
    let (_d, pattern) = session(&[
        ("src/f.ts", "export function f({ a }) {\n  return a;\n}\n"),
        ("src/One.ts", run),
    ]);
    assert_eq!(cross_edges(&pattern.index.cpg), BTreeSet::new());
    assert_eq!(counter(&pattern, "refused_target_identity"), 1);

    let (_d, plain) = session(&[
        ("src/f.ts", "export function f(o) {\n  return o.a;\n}\n"),
        ("src/One.ts", run),
    ]);
    assert_eq!(
        cross_edges(&plain.index.cpg),
        BTreeSet::from(["src/One.ts:v@2 -> src/f.ts:o.a@2".to_owned()])
    );

    let memo = "import { memo } from \"react\";\nexport const Card = memo(function Card({ html }: { html: string }) {\n  return <div dangerouslySetInnerHTML={{ __html: html }} />;\n});\n";
    let relative = one("import { Card } from \"./Card\";", "Card");
    let (_d, wrapped) = session(&[("src/Card.tsx", memo), ("src/One.tsx", &relative)]);
    assert_eq!(
        cross_edges(&wrapped.index.cpg),
        BTreeSet::from(["src/One.tsx:text@2 -> src/Card.tsx:html@2".to_owned()])
    );

    // `moduleResolution: node`: the merged paths lane answers, not the certificate.
    let node = CONFIG.replace("\"bundler\"", "\"node\"");
    let (_d, project) = session(&[
        ("tsconfig.json", &node),
        ("src/Card.tsx", CARD),
        ("src/One.tsx", &direct()),
    ]);
    assert_eq!(
        cross_edges(&project.index.cpg),
        BTreeSet::from([EDGE.to_owned()])
    );
}

/// Known limit of the call rule: a bundler key that is computed may name another file. The call
/// and the props edge go to the file the tsconfig names, and `bundler_computed_alias` counts it.
#[test]
fn a_computed_bundler_key_is_a_known_limit() {
    let config = CONFIG.replace(r#""@app/*":["./src/*"]"#, r#""@card":["./src/Card"]"#);
    let vite = "import path from 'path';\nexport default { resolve: { alias: { ['@' + 'card']: path.resolve(__dirname, 'src/Other') } } };\n";
    let import = one("import { Card } from \"@card\";", "Card");
    let (_d, session) = session(&[
        ("tsconfig.json", &config),
        ("vite.config.ts", vite),
        ("src/Card.tsx", CARD),
        ("src/Other.tsx", CARD),
        ("src/One.tsx", &import),
    ]);
    assert_eq!(callees(&session, "Card"), ["src/Card.tsx#Card"]);
    assert_eq!(
        cross_edges(&session.index.cpg),
        BTreeSet::from([EDGE.to_owned()])
    );
    let routes = &session.index.cpg.call_graph.js_module_routes;
    let key = ("src/One.tsx".to_owned(), "@card".to_owned());
    assert!(routes.rows[&key].limits.bundler_computed);
}

type Snapshot = (
    Vec<Endpoint>,
    Vec<(Endpoint, Endpoint, FlowConfidence)>,
    BTreeMap<String, usize>,
);

/// The definitions, the data-flow edges with their labels, and the props counters.
fn snapshot(graph: &CodePropertyGraph) -> Snapshot {
    let mut defs: Vec<_> = graph
        .graph
        .node_weights()
        .filter_map(endpoint)
        .filter(|at| at.access == Access::Def)
        .collect();
    let mut edges: Vec<_> = graph
        .graph
        .edge_references()
        .filter_map(|edge| {
            let CpgEdge::DataFlow(label) = *edge.weight() else {
                return None;
            };
            Some((
                endpoint(graph.node(edge.source()))?,
                endpoint(graph.node(edge.target()))?,
                label,
            ))
        })
        .collect();
    defs.sort();
    edges.sort();
    (defs, edges, graph.dfg_label_stats.dfg_props.clone())
}

fn load(root: &Path) -> (LoadedRepo, BTreeMap<String, String>) {
    let repo = crate::repo_loader::load_repo(root).unwrap();
    let topology = cpg_cache::compute_topology_key(&repo.file_hashes, &repo.manifest_hashes);
    (repo, topology)
}

fn cold(repo: &LoadedRepo) -> CodePropertyGraph {
    CodePropertyGraph::build_enriched_with_scope_graph_inputs(
        &repo.files,
        None,
        repo.scope_graph_inputs.as_ref(),
    )
}

/// Cold, warm and partial builds give the same definitions, edges and labels after each change.
#[test]
fn an_alias_props_edge_is_the_same_cold_warm_and_partial() {
    let disagreeing = CONFIG.replace("./src/*", "./other/*");
    let edited_target = CARD.replace("return <div", "const shown = html;\n  return <div");
    let edited_barrel = "export { Card } from \"./Card\";\nexport const version = 2;\n";
    let base = [
        ("tsconfig.json", CONFIG),
        ("src/ui/index.ts", "export { Card } from \"./Card\";\n"),
        ("src/ui/Card.tsx", CARD),
        ("other/ui.tsx", CARD),
    ];
    let one = one("import { Card } from \"@app/ui\";", "Card");
    // (what changes, path, text, whether the edge stays)
    let rows = [
        (
            "the target",
            "src/ui/Card.tsx",
            edited_target.as_str(),
            true,
        ),
        ("the barrel", "src/ui/index.ts", edited_barrel, true),
        (
            "a disagreeing configuration",
            "tsconfig.app.json",
            &disagreeing,
            false,
        ),
    ];
    let edge = "src/One.tsx:text@2 -> src/ui/Card.tsx:html@1";
    for (what, path, text, stays) in rows {
        let mut tree = base.to_vec();
        tree.push(("src/One.tsx", &one));
        let (_d, root) = checkout(&tree);
        let cache = tempfile::tempdir().unwrap();
        let (before, topology) = load(&root);
        let first = cold(&before);
        assert_eq!(cross_edges(&first), BTreeSet::from([edge.to_owned()]));
        let saved = cpg_cache::save_cache_with_topology(
            &first,
            &before.file_hashes,
            &topology,
            false,
            cache.path(),
        );
        assert_eq!(saved.unwrap(), SaveOutcome::Saved);
        let CacheResult::Hit(warm) = cpg_cache::load_cache_with_topology(
            &before.file_hashes,
            &topology,
            false,
            cache.path(),
        ) else {
            panic!("{what}: a full hit before the change");
        };
        assert_eq!(snapshot(&warm), snapshot(&first), "{what}: warm");

        std::fs::write(root.join(path), text).unwrap();
        let (after, topology) = load(&root);
        let expected = cold(&after);
        assert_eq!(
            cross_edges(&expected),
            BTreeSet::from_iter(stays.then(|| edge.to_owned())),
            "{what}: cold"
        );
        let loaded =
            cpg_cache::load_cache_with_topology(&after.file_hashes, &topology, false, cache.path());
        let rebuilt = match loaded {
            CacheResult::PartialHit {
                cached_call_graph,
                cached_dfg,
                changed_files,
            } => CodePropertyGraph::build_incremental_with_scope_graph_inputs(
                cached_call_graph,
                cached_dfg,
                &changed_files,
                &after.files,
                None,
                after.scope_graph_inputs.as_ref(),
            ),
            CacheResult::Miss if !stays => cold(&after),
            CacheResult::Miss => panic!("{what}: a partial hit was expected, got a miss"),
            CacheResult::Hit(_) => panic!("{what}: a changed tree gave a full hit"),
        };
        assert_eq!(snapshot(&rebuilt), snapshot(&expected), "{what}: partial");
    }
}

/// A name three files behind a relative barrel gives the barrel a longer table. The props of the
/// other components that are imported through it keep their edge.
#[test]
fn a_longer_table_of_a_relative_barrel_keeps_the_props() {
    let text = one("import { Card } from \"./ui\";", "Card");
    let barrel = "export * from \"./Card\";\nexport { deep } from \"./a\";\n";
    let user = "import { deep } from \"./ui\";\nexport function use() { return deep(); }\n";
    let base = [
        ("src/Card.tsx", CARD),
        ("src/One.tsx", text.as_str()),
        ("src/ui.ts", barrel),
        ("src/a.ts", "export { deep } from \"./b\";\n"),
        ("src/b.ts", "export { deep } from \"./c\";\n"),
        ("src/c.ts", "export function deep() { return 1; }\n"),
    ];
    for with_user in [false, true] {
        let mut files = base.to_vec();
        if with_user {
            files.push(("src/Use.ts", user));
        }
        let (_dir, session) = session(&files);
        assert_eq!(callees(&session, "Card"), ["src/Card.tsx#Card"]);
        if with_user {
            let sites = exact(&session.index.cpg.call_graph, "src/Use.ts", "deep");
            assert_eq!(sites[0].1, ["src/c.ts#deep"]);
        }
        let edges = cross_edges(&session.index.cpg);
        assert!(edges.contains(EDGE), "user {with_user}: {edges:?}");
    }
}
