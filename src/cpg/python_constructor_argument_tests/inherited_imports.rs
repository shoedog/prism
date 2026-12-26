use super::*;
use crate::cpg_cache::{compute_file_hashes, load_cache, save_cache, CacheResult};
use petgraph::graph::NodeIndex;

const INIT: &str = "    def __init__(self, a, b=None):\n        print(a, b)\n";

fn flows(cpg: &CodePropertyGraph) -> (BTreeSet<String>, BTreeSet<String>) {
    let keywords = cpg
        .graph
        .edge_references()
        .filter_map(|edge| {
            let from = cpg.to_var_location(edge.source())?;
            let to = cpg.to_var_location(edge.target())?;
            (from.function == "run"
                && from.path.base == "y"
                && to.function == "__init__"
                && cpg.python_constructor_argument_bound(
                    cpg.binding_site(edge.source(), edge.target()).ok()?,
                    &from,
                ))
            .then_some(to.path.base)
        })
        .collect();
    let results = cpg
        .direct_results
        .results
        .values()
        .filter(|result| result.ascent.callee.name == "make")
        .map(|result| {
            assert_eq!(result.descent.callee.name, "__init__");
            assert_eq!(result.descent.site.slot, Some(0));
            cpg.to_var_location(NodeIndex::new(result.formal))
                .unwrap()
                .path
                .base
        })
        .collect();
    (keywords, results)
}

#[test]
fn inherited_imported_constructor_matches_own_initializer() {
    let mut failures = Vec::new();
    for (id, import, call, middle, relay_write, caller_write, keyword, result) in [
        (
            "keyword",
            "from leaf import Leaf",
            "Leaf(x, b=y)",
            false,
            "",
            "",
            true,
            false,
        ),
        (
            "result",
            "from leaf import Leaf",
            "Leaf(make(y))",
            false,
            "",
            "",
            false,
            true,
        ),
        (
            "both",
            "from leaf import Leaf",
            "Leaf(make(y), b=y)",
            false,
            "",
            "",
            true,
            true,
        ),
        (
            "middle",
            "from leaf import Leaf",
            "Leaf(make(y), b=y)",
            true,
            "",
            "",
            true,
            true,
        ),
        (
            "relay",
            "from relay import Leaf",
            "Leaf(make(y), b=y)",
            true,
            "",
            "",
            true,
            true,
        ),
        (
            "alias",
            "from leaf import Leaf as Alias",
            "Alias(make(y), b=y)",
            true,
            "",
            "",
            true,
            true,
        ),
        (
            "alias through relay",
            "from relay import Leaf as Alias",
            "Alias(make(y), b=y)",
            true,
            "",
            "",
            true,
            true,
        ),
        (
            "qualified",
            "import leaf as module",
            "module.Leaf(make(y), b=y)",
            true,
            "",
            "",
            true,
            true,
        ),
        (
            "class local to caller",
            "",
            "Leaf(make(y), b=y)",
            true,
            "",
            "",
            true,
            true,
        ),
        (
            "relay rebound",
            "from relay import Leaf",
            "Leaf(make(y), b=y)",
            true,
            "Leaf = object\n",
            "",
            false,
            false,
        ),
        (
            "relay with competing annotation",
            "from relay import Leaf",
            "Leaf(make(y), b=y)",
            true,
            "Leaf: type\n",
            "",
            false,
            false,
        ),
        (
            "caller rebound",
            "from leaf import Leaf as Alias",
            "Alias(make(y), b=y)",
            true,
            "",
            "Alias = object\n",
            false,
            false,
        ),
    ] {
        let expected = (
            keyword.then(|| "b".to_owned()).into_iter().collect(),
            result.then(|| "a".to_owned()).into_iter().collect(),
        );
        for own in [false, true] {
            let (parent_import, parent) = if middle {
                ("from middle import Middle", "Middle")
            } else {
                ("from base import Base", "Base")
            };
            let body = if own { INIT } else { "    pass\n" };
            let class = format!("{parent_import}\nclass Leaf({parent}):\n{body}");
            let caller_header = if import.is_empty() { &class } else { import };
            let mut sources = BTreeMap::from([
                ("app.py".into(), format!("{caller_header}\n{caller_write}def make(value):\n    return value\ndef run(x, y):\n    {call}\n")),
                ("base.py".into(), format!("class Base:\n{INIT}")),
                ("middle.py".into(), "from base import Base\nclass Middle(Base): pass\n".into()),
            ]);
            if !import.is_empty() {
                sources.insert("leaf.py".into(), class);
                sources.insert(
                    "relay/__init__.py".into(),
                    format!("from leaf import Leaf\n{relay_write}"),
                );
            }
            let parsed = sources
                .iter()
                .map(|(path, text): (&String, &String)| {
                    (
                        path.clone(),
                        ParsedFile::parse(path, text, Language::Python).unwrap(),
                    )
                })
                .collect();
            let cold = CodePropertyGraph::build(&parsed);
            let expected_target = (keyword || result).then_some(if !own {
                "base.py"
            } else if import.is_empty() {
                "app.py"
            } else {
                "leaf.py"
            });
            let targets = cold
                .call_graph
                .python_constructors
                .incoming()
                .map(|(target, _)| target.file.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                targets,
                expected_target.into_iter().collect::<Vec<_>>(),
                "{id}, own={own}"
            );
            let actual = flows(&cold);
            let cache = tempfile::tempdir().unwrap();
            let hashes = compute_file_hashes(&sources);
            save_cache(&cold, &hashes, false, cache.path()).unwrap();
            let CacheResult::Hit(warm) = load_cache(&hashes, false, cache.path()) else {
                panic!("{id}, own={own}: expected cache hit");
            };
            assert_eq!(flows(&warm), actual, "{id}, own={own}: warm versus cold");
            if expected_target.is_some() {
                let (_, site) = cold
                    .call_graph
                    .python_constructors
                    .incoming()
                    .next()
                    .unwrap();
                let called_file = if import.is_empty() {
                    "app.py"
                } else {
                    "leaf.py"
                };
                assert_eq!(
                    warm.call_graph
                        .python_constructors
                        .link(site)
                        .unwrap()
                        .called_class(),
                    (called_file, "Leaf"),
                    "{id}, own={own}: cached class identity"
                );
            }
            if actual != expected {
                failures.push(format!("{id}, own={own}: {actual:?} != {expected:?}"));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
