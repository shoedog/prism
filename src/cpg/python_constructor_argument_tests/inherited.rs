use super::*;
use crate::call_graph::CallGraph;
use crate::cpg::Relation;
use crate::resolution::{ResolutionConfidence, ResolutionKind};

#[derive(serde::Deserialize)]
struct Case {
    id: String,
    files: BTreeMap<String, String>,
    caller: String,
    expression: String,
    target: Option<(String, usize)>,
}

#[test]
fn inherited_constructor_target_matrix() {
    let rows: Vec<Case> = serde_json::from_str(include_str!("inherited_rows.json")).unwrap();
    let mut failures = Vec::new();
    for row in rows {
        let parsed = row
            .files
            .into_iter()
            .map(|(path, source)| {
                let file = ParsedFile::parse(&path, &source, Language::Python).unwrap();
                (path, file)
            })
            .collect::<BTreeMap<_, _>>();
        let graph = CallGraph::build(&parsed);
        let calls = graph
            .calls
            .iter()
            .filter(|(owner, _)| owner.file == row.caller && owner.name == "run")
            .flat_map(|(_, calls)| calls)
            .filter(|call| {
                parsed[&row.caller]
                    .source
                    .get(call.start_byte..call.end_byte)
                    == Some(row.expression.as_str())
            })
            .collect::<Vec<_>>();
        let [site] = calls.as_slice() else {
            panic!("{}: expected one source call, got {calls:?}", row.id);
        };
        let actual = graph
            .resolve_call_site(site)
            .into_iter()
            .filter(|callee| callee.kind == ResolutionKind::PythonConstructorCall)
            .map(|callee| {
                assert_eq!(callee.confidence, ResolutionConfidence::Exact, "{}", row.id);
                (callee.target.file.clone(), callee.target.start_line)
            })
            .collect::<Vec<_>>();
        let expected = row.target.into_iter().collect::<Vec<_>>();
        if actual != expected {
            failures.push(format!("{}: {actual:?} != {expected:?}", row.id));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn inherited_constructor_requires_inventory_and_an_unshadowed_slot() {
    let parsed = files(
        "class A:\n    def __init__(self): self.x = 1\n\
         class Meta(type): pass\n\
         class Plain(A, metaclass=Meta): pass\n\
         class Listed(A):\n    __slots__ = ('__init__',)\n\
         names = ()\n\
         class Unread(A):\n    __slots__ = names\n\
         def plain(): return Plain()\n\
         def listed(): return Listed()\n\
         def unread(): return Unread()\n",
    );
    let links = |graph: &CallGraph| {
        graph
            .python_constructors
            .incoming()
            .map(|(target, site)| (site.caller.name.clone(), target.start_line))
            .collect::<Vec<_>>()
    };
    assert_eq!(links(&CallGraph::build(&parsed)), [("plain".into(), 2)]);
    let mut unlisted = crate::call_graph::ScopeGraphBuildInputs::from_files_convention(&parsed);
    unlisted.repo_root = "/unlisted-fixture".into();
    assert!(links(&CallGraph::build_with_scope_graph_inputs(
        &parsed,
        Some(&unlisted)
    ))
    .is_empty());
}

fn snapshot(cpg: &CodePropertyGraph) -> (Vec<(String, usize)>, BTreeSet<(String, String, String)>) {
    let targets = cpg
        .call_graph
        .python_constructors
        .incoming()
        .filter(|(_, site)| site.caller.name == "run")
        .map(|(id, _)| (id.file.clone(), id.start_line))
        .collect();
    let bindings = cpg
        .graph
        .edge_references()
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            if from.function != "run" || to.function != "__init__" {
                return None;
            }
            cpg.python_constructor_argument_bound(
                cpg.binding_site(edge.source(), edge.target()).ok()?,
                &from,
            )
            .then_some((from.path.base, to.file, to.path.base))
        })
        .collect();
    (targets, bindings)
}

#[test]
fn inherited_constructor_transports_arguments_fields_and_result() {
    let source = "class A:\n    def __init__(self, p, *, q='default'):\n        self.x = p\n        self.z = q\n        print(self.x, self.z)\nclass C(A): pass\n";
    for (call, expected) in [
        ("C(t, q=k)", vec![("t", "p"), ("k", "q")]),
        ("C(p=t)", vec![("t", "p")]),
        ("C(t, bad=k)", vec![]),
    ] {
        let parsed = files(&format!(
            "{source}def run(t, k):\n    y = {call}\n    print(y.x)\n"
        ));
        let cpg = CodePropertyGraph::build(&parsed);
        assert_eq!(
            snapshot(&cpg),
            (
                vec![("app.py".into(), 2)],
                expected
                    .iter()
                    .map(|(actual, formal)| ((*actual).into(), "app.py".into(), (*formal).into()))
                    .collect()
            ),
            "{call}"
        );
        if !expected.is_empty() {
            let t = cpg.all_defs_of("app.py", "t").into_iter().next().unwrap();
            let root = cpg.var_node_for_location(&t).unwrap();
            let view = AstOrderView::new(&cpg, &parsed);
            let proofs =
                WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
            let trace = with_walk_proofs(proofs, || {
                cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
            });
            let field = trace.frontier_by_root[&root]
                .iter()
                .copied()
                .find(|&node| {
                    cpg.to_var_location(node).is_some_and(|loc| {
                        loc.function == "__init__"
                            && loc.path.fields == ["x"]
                            && loc.kind == VarAccessKind::Def
                    })
                })
                .unwrap_or_else(|| panic!("{call}: self.x was not reached"));
            let crossings = trace
                .witness_hops(root, field)
                .into_iter()
                .filter(|hop| hop.2 == Relation::CallDescent)
                .map(|(from, to, relation)| {
                    let site = cpg
                        .ledger_site(from, to, relation, Some(&view))
                        .unwrap()
                        .location;
                    (
                        parsed["app.py"].source.get(site.start_byte..site.end_byte),
                        site.slot,
                    )
                })
                .collect::<Vec<_>>();
            assert_eq!(crossings, [(Some(call), Some(0))]);
            let reached = trace.frontier_by_root[&root]
                .iter()
                .filter_map(|&node| cpg.to_var_location(node))
                .collect::<Vec<_>>();
            assert!(
                reached.iter().any(|loc| loc.function == "run"
                    && loc.path.base == "y"
                    && loc.kind == VarAccessKind::Def),
                "{call}: {reached:?}"
            );
        }
    }
}

#[test]
fn inherited_constructor_does_not_return_initializer_flow_through_a_property_override() {
    let parsed = files(
        "class A:\n    def __init__(self, payload):\n        self._value = payload\n    @property\n    def value(self): return self._value\nclass C(A):\n    @property\n    def value(self): return 'constant'\ndef run(t):\n    y = C(t)\n    print(y.value)\n",
    );
    let cpg = CodePropertyGraph::build(&parsed);
    let t = cpg.all_defs_of("app.py", "t").into_iter().next().unwrap();
    let root = cpg.var_node_for_location(&t).unwrap();
    let view = AstOrderView::new(&cpg, &parsed);
    let proofs = WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
    let trace = with_walk_proofs(proofs, || {
        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
    });
    let reached = &trace.frontier_by_root[&root];
    assert!(reached
        .iter()
        .any(|&node| cpg.to_var_location(node).is_some_and(|loc| {
            loc.function == "__init__"
                && loc.path.fields == ["_value"]
                && loc.kind == VarAccessKind::Def
        })));
    let y = cpg.all_defs_of("app.py", "y").into_iter().next().unwrap();
    let witness = trace.witness_hops(root, cpg.var_node_for_location(&y).unwrap());
    assert!(
        !witness.is_empty(),
        "ordinary assignment propagation reaches y"
    );
    assert!(witness.iter().all(|hop| hop.2 != Relation::ReturnFlow));
    assert!(reached
        .iter()
        .all(|&node| cpg.node_owner(node).is_none_or(|owner| owner.1 != "value")));
}

#[test]
fn known_limit_self_dispatch_in_inherited_initializer_stays_on_the_base_class() {
    // #1266: the base initializer's lexical self target survives a subclass override.
    let parsed = files(
        "class A:\n    def __init__(self, payload): self.prepare(payload)\n    def prepare(self, original): print(original)\nclass C(A):\n    def prepare(self, replacement): print(replacement)\ndef run(t):\n    source = t\n    C(source)\n",
    );
    let cpg = CodePropertyGraph::build(&parsed);
    let source = cpg
        .all_defs_of("app.py", "source")
        .into_iter()
        .next()
        .unwrap();
    let root = cpg.var_node_for_location(&source).unwrap();
    let view = AstOrderView::new(&cpg, &parsed);
    let proofs = WalkProofs::from_parts_real(None, None, Some("return_flow"), false).unwrap();
    let trace = with_walk_proofs(proofs, || {
        cpg.taint_trace_nodes_with_mode(&[root], Some(&view), ReturnFlowMode::On)
    });
    let reached = trace.frontier_by_root[&root]
        .iter()
        .filter_map(|&node| {
            let loc = cpg.to_var_location(node)?;
            (loc.function == "prepare" && loc.kind == VarAccessKind::Def)
                .then_some((loc.line, loc.path.base))
        })
        .collect::<BTreeSet<_>>();
    assert_eq!(reached, BTreeSet::from([(3, "original".to_owned())]));
}

#[test]
fn inherited_constructor_cached_partial_and_scoped_edits_match_cold() {
    use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
    use crate::diff::DiffInput;

    let mut sources = BTreeMap::from([
        ("app.py".into(), "from called import C\ndef run(t): return C(t)\n".into()),
        ("called.py".into(), "from middle import M, N\nclass C(M): pass\n".into()),
        ("middle.py".into(), "from base import A, B\nclass M(A): pass\nclass N(B): pass\n".into()),
        ("base.py".into(), "class A:\n    def __init__(self, p): self.x = p\nclass B:\n    def __init__(self, q): self.x = q\n".into()),
    ]);
    for i in 0..6 {
        sources.insert(format!("extra{i}.py"), "# out of scope\n".into());
    }
    let parse = |sources: &BTreeMap<String, String>| {
        sources
            .iter()
            .map(|(path, text)| {
                (
                    path.clone(),
                    ParsedFile::parse(path, text, Language::Python).unwrap(),
                )
            })
            .collect::<BTreeMap<_, _>>()
    };
    let cache = tempfile::tempdir().unwrap();
    let initial = CodePropertyGraph::build(&parse(&sources));
    save_cache(
        &initial,
        &compute_file_hashes(&sources),
        false,
        cache.path(),
    )
    .unwrap();
    assert_eq!(snapshot(&initial).0, [("base.py".into(), 2)]);
    for (path, before, after, line, parameter) in [
        ("called.py", "C(M)", "C(N)", 4, "q"),
        ("middle.py", "M(A)", "M(B)", 4, "q"),
        (
            "base.py",
            "p): self.x = p",
            "renamed): self.x = renamed",
            2,
            "renamed",
        ),
    ] {
        let mut edited = sources.clone();
        edited.insert(path.into(), edited[path].replace(before, after));
        let hashes = compute_file_hashes(&edited);
        let parsed = parse(&edited);
        let expected = (
            vec![("base.py".into(), line)],
            BTreeSet::from([("t".into(), "base.py".into(), parameter.into())]),
        );
        let cold = CodePropertyGraph::build(&parsed);
        assert_eq!(snapshot(&cold), expected, "{path}: cold");
        let CacheResult::PartialHit {
            cached_call_graph,
            cached_dfg,
            changed_files,
        } = load_cache(&hashes, false, cache.path())
        else {
            panic!("{path}: expected partial hit");
        };
        assert_eq!(changed_files, BTreeSet::from([path.into()]));
        let partial = CodePropertyGraph::build_incremental(
            cached_call_graph,
            cached_dfg,
            &changed_files,
            &parsed,
            None,
        );
        assert_eq!(snapshot(&partial), expected, "{path}: partial");
        let updated_cache = tempfile::tempdir().unwrap();
        save_cache(&partial, &hashes, false, updated_cache.path()).unwrap();
        let CacheResult::Hit(warm) = load_cache(&hashes, false, updated_cache.path()) else {
            panic!("{path}: expected full hit");
        };
        assert_eq!(snapshot(&warm), expected, "{path}: warm");
        let diff = DiffInput::parse_unified_diff(&format!(
            "--- a/{path}\n+++ b/{path}\n@@ -2 +2 @@\n-old\n+new\n"
        ));
        let scoped = crate::cpg::CpgContext::build_scoped(&parsed, &diff, None);
        let scope = scoped.scope.as_ref().expect("expected a scoped build");
        assert!(scope.scoped_files.contains("app.py") && scope.scoped_files.contains("base.py"));
        assert_eq!(snapshot(&scoped.cpg), expected, "{path}: scoped");
    }
}
