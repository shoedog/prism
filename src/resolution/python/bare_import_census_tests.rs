//! The binding census (#1087): each binding form, written in another function than the call. It
//! binds nothing for the call, which reads the module (`name_reads`); only a form that can bind
//! the module's name keeps the ladder's edge.

use super::bare_import_tests::{drops, keeps_main, sources};
use crate::call_graph::CallGraph;
use crate::resolution::{DropReason, ResolutionConfidence, ResolutionKind};

const FORMS: &[(&str, &str)] = &[
    ("assign", "fast = 1"),
    ("annotated", "fast: int = 1"),
    ("annotation-only", "fast: int"),
    ("augmented", "fast += 1"),
    ("unpacking", "a, (fast, *b) = 1, (2, 3)"),
    ("starred", "*fast, a = [1, 2]"),
    ("chained", "a = fast = 1"),
    ("for", "for fast in []:\n        pass"),
    ("comprehension", "return [1 for fast in []]"),
    ("with", "with open('x') as fast:\n        pass"),
    ("with-tuple", "with ctx() as (a, fast):\n        pass"),
    (
        "except",
        "try:\n        pass\n    except E as fast:\n        pass",
    ),
    (
        "except-star",
        "try:\n        pass\n    except* E as fast:\n        pass",
    ),
    ("walrus", "return (fast := 1)"),
    ("import", "import fast"),
    ("import-dotted", "import fast.sub"),
    ("import-as", "import os as fast"),
    ("future", "from __future__ import fast"),
    ("from-dotted-name", "from ext import fast.sub"),
    ("def", "def fast():\n        pass"),
    ("class", "class fast:\n        pass"),
    ("param", "def g(fast):\n        pass"),
    ("default-param", "def g(fast=1):\n        pass"),
    ("typed-param", "def g(fast: int):\n        pass"),
    ("typed-default", "def g(fast: int = 1):\n        pass"),
    ("star-param", "def g(*fast):\n        pass"),
    ("kwargs-param", "def g(**fast):\n        pass"),
    ("lambda-param", "return lambda fast: 0"),
    ("global", "global fast"),
    ("nonlocal", "def g():\n        nonlocal fast"),
    ("del", "del fast"),
    ("type-alias", "type fast = int"),
    ("type-param", "def g[fast]():\n        pass"),
    (
        "match-capture",
        "match 1:\n        case fast:\n            pass",
    ),
    (
        "match-as",
        "match 1:\n        case [1] as fast:\n            pass",
    ),
    (
        "match-star",
        "match 1:\n        case [*fast]:\n            pass",
    ),
    (
        "match-rest",
        "match 1:\n        case {**fast}:\n            pass",
    ),
    ("py2-exec", "exec 'fast = 1'"),
];

fn census() -> std::collections::BTreeMap<String, crate::ast::ParsedFile> {
    let mut rows = vec![(
        "other/speed.py".to_string(),
        "def fast():\n    return 0\n".to_string(),
    )];
    for (form, binding) in FORMS {
        rows.push((
            format!("app/{form}.py"),
            format!(
                "def other():\n    {binding}\n\n\ndef use():\n    return fast()  # row:{form}\n"
            ),
        ));
    }
    rows.push((
        "app/unbound.py".into(),
        "def use():\n    return fast()  # row:unbound\n".into(),
    ));
    let rows: Vec<(&str, &str)> = rows.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    sources(&rows)
}

#[test]
fn a_binding_in_another_function_binds_nothing_for_the_call() {
    let files = census();
    let graph = CallGraph::build(&files);
    let edge = (
        "other/speed.py".to_string(),
        1,
        ResolutionConfidence::NameOnly,
        ResolutionKind::FreeMulti,
    );
    for (form, _) in FORMS {
        let file = format!("app/{form}.py");
        assert!(
            !files[&file].tree.root_node().has_error(),
            "{form} must parse"
        );
        if !matches!(*form, "global" | "py2-exec") {
            let reason = DropReason::UnknownName;
            drops(&graph, &files, &file, "fast()  # row", reason);
            continue;
        }
        let head = keeps_main(&graph, &files, &file, "fast()  # row");
        assert!(
            head.as_ref().is_ok_and(|edges| edges.contains(&edge)),
            "{form}: {head:?}"
        );
    }
    drops(
        &graph,
        &files,
        "app/unbound.py",
        "fast()",
        DropReason::UnknownName,
    );
}

#[test]
fn a_graph_without_binding_facts_makes_no_claim() {
    let files = census();
    let mut graph = CallGraph::build(&files);
    // A graph whose scope facts predate the census (deserialized defaults) makes no claim.
    for facts in graph.python_local_names.values_mut() {
        facts.bare = Default::default();
    }
    graph.python_constructors = Default::default();
    assert!(keeps_main(&graph, &files, "app/unbound.py", "fast()").is_ok());
}
