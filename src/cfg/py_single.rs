//! Python functions whose whole body is one CFG node (#1085).
//!
//! The CFG is line-granular: edges join distinct statement lines. A Python
//! function whose statement universe is a single line (`def f(v):\n    return
//! v`, or one line of `;`-separated simple statements) has no edge to build,
//! and reaching definitions refused it (`RdUnavailable::NoCfgEdges`), labelling
//! every DataFlow edge of the owner `NameOnly(CfgIncomplete)`. This module is
//! the Python sibling of `js_single`: it certifies when that edge-free CFG is
//! complete, so the pass may run on it. It adds no CFG edge and no DataFlow
//! edge; only the label of an existing edge can move.
//!
//! The certificate holds for a `function_definition` owner (directly, or the
//! function of a `decorated_definition`) whose statement universe is exactly
//! one line, whose recorded definitions bind distinct names (as for the JS
//! family: a node cannot order two definitions of one name it contains), and
//! whose function node (parameters and body; decorators run in the enclosing
//! scope and are not read) holds none of these node kinds:
//! - a walrus (`named_expression`): a definition inside an expression;
//! - a comprehension or generator expression, and a `lambda`: their own scopes,
//!   with deferred or iterated evaluation inside the one line;
//! - `del`: a kill the producer records no definition for;
//! - a nested `def` or `class` (its own scope, and a nested function can
//!   `nonlocal` the name), a `global` or `nonlocal` statement;
//! - (beyond the design's list) a `for` or `while` loop: a one-line loop such
//!   as `for x in s: y = h(y)` has a back edge inside the node that the
//!   line-granular CFG does not draw;
//! - (beyond the design's list) an `import` or `from .. import`: it binds a
//!   local name with no recorded definition.
//!
//! Every other language answers `false` here, so its admission is exactly
//! `js_single`'s.
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// Node kinds that refuse the certificate anywhere inside the function node.
const REFUSED_KINDS: &[&str] = &[
    "named_expression",
    "list_comprehension",
    "set_comprehension",
    "dictionary_comprehension",
    "generator_expression",
    "lambda",
    "delete_statement",
    "function_definition",
    "class_definition",
    "decorated_definition",
    "global_statement",
    "nonlocal_statement",
    "for_statement",
    "while_statement",
    "import_statement",
    "import_from_statement",
    "future_import_statement",
];

/// The `function_definition` of a Python owner node: the node itself, or the function a
/// `decorated_definition` wraps.
fn function_of<'a>(owner: &Node<'a>) -> Option<Node<'a>> {
    match owner.kind() {
        "function_definition" => Some(*owner),
        "decorated_definition" => owner
            .child_by_field_name("definition")
            .filter(|definition| definition.kind() == "function_definition"),
        _ => None,
    }
}

/// The first refused node kind strictly inside `function`, if any.
fn first_refused_kind(function: &Node<'_>) -> Option<&'static str> {
    let mut stack = Vec::new();
    let mut cursor = function.walk();
    stack.extend(function.children(&mut cursor));
    while let Some(node) = stack.pop() {
        if let Some(kind) = REFUSED_KINDS.iter().find(|kind| **kind == node.kind()) {
            return Some(kind);
        }
        let mut cursor = node.walk();
        stack.extend(node.children(&mut cursor));
    }
    None
}

/// Whether a Python owner with no CFG edge has a complete, edge-free CFG (see the module doc).
pub(crate) fn single_node_cfg_is_complete(
    parsed: &ParsedFile,
    owner: &Node<'_>,
    statement_lines: usize,
    def_bases: &[&str],
) -> bool {
    if parsed.language != Language::Python || statement_lines != 1 {
        return false;
    }
    let Some(function) = function_of(owner) else {
        return false;
    };
    if first_refused_kind(&function).is_some() {
        return false;
    }
    let mut seen = BTreeSet::new();
    def_bases.iter().all(|base| seen.insert(*base))
}

/// The one-node admission every reaching-definitions seam asks: the JS family's certificate
/// (`js_single`, unchanged) or, for Python, this module's.
pub(crate) fn one_node_cfg_is_complete(
    parsed: &ParsedFile,
    owner: &Node<'_>,
    statement_lines: usize,
    def_bases: &[&str],
) -> bool {
    if parsed.language == Language::Python {
        single_node_cfg_is_complete(parsed, owner, statement_lines, def_bases)
    } else {
        super::js_single::single_node_cfg_is_complete(parsed, statement_lines, def_bases)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn admits(source: &str, bases: &[&str]) -> bool {
        let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
        let owner = parsed.all_functions().into_iter().next().unwrap();
        single_node_cfg_is_complete(&parsed, &owner, 1, bases)
    }

    #[test]
    fn complete_for_one_python_node_with_distinct_names() {
        let source = "def f(a, b):\n    return g(a, b)\n";
        let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
        let owner = parsed.all_functions().into_iter().next().unwrap();
        assert!(single_node_cfg_is_complete(&parsed, &owner, 1, &["a", "b"]));
        assert!(single_node_cfg_is_complete(&parsed, &owner, 1, &[]));
        assert!(!single_node_cfg_is_complete(&parsed, &owner, 0, &["a"]));
        assert!(!single_node_cfg_is_complete(&parsed, &owner, 2, &["a"]));
        assert!(!single_node_cfg_is_complete(
            &parsed,
            &owner,
            1,
            &["a", "a"]
        ));
        assert!(admits("def f(a): return g(a)\n", &["a"]));
        assert!(admits("def f(a):\n    y = g(a); return y\n", &["a", "y"]));
        assert!(admits("async def f(a):\n    return await g(a)\n", &["a"]));
        assert!(admits("def f(a):\n    yield a\n", &["a"]));
        assert!(admits("@d(1)\ndef f(a):\n    return a\n", &["a"]));
        assert!(admits("def f(a):\n    if a: return g(a)\n", &["a"]));
    }

    #[test]
    fn each_refused_kind_refuses() {
        for source in [
            "def f(a):\n    return (y := a) + y\n",
            "def f(a, x):\n    return g(a, [w for w in x])\n",
            "def f(a, x):\n    return g(a, {w for w in x})\n",
            "def f(a, x):\n    return g(a, {w: 1 for w in x})\n",
            "def f(a, x):\n    return g(a, (w for w in x))\n",
            "def f(a):\n    return g(a, lambda: 0)\n",
            "def f(a, w):\n    g(a); del w\n",
            "def f(a):\n    def h(b=a): return b\n",
            "def f(a):\n    class C: pass\n",
            "def f(a):\n    global x; g(a)\n",
            "def o():\n    def f(a):\n        nonlocal x; g(a)\n",
            "def f(a, s):\n    for x in s: g(a, x)\n",
            "def f(a):\n    while g(a): pass\n",
            "def f(a):\n    import os; g(a, os)\n",
            "def f(a):\n    from os import path; g(a, path)\n",
            "def f(a=(y := 1)):\n    return a\n",
        ] {
            let parsed = ParsedFile::parse("a.py", source, Language::Python).unwrap();
            let owner = parsed
                .all_functions()
                .into_iter()
                .find(|f| parsed.dfg_owner_name(f).as_deref() == Some("f"))
                .unwrap();
            assert!(
                !single_node_cfg_is_complete(&parsed, &owner, 1, &["a"]),
                "{source}"
            );
        }
    }

    #[test]
    fn other_languages_answer_as_js_single() {
        let js =
            ParsedFile::parse("a.js", "function f(a) { g(a); }", Language::JavaScript).unwrap();
        let owner = js.all_functions().into_iter().next().unwrap();
        assert!(!single_node_cfg_is_complete(&js, &owner, 1, &["a"]));
        assert!(one_node_cfg_is_complete(&js, &owner, 1, &["a"]));
        assert!(!one_node_cfg_is_complete(&js, &owner, 1, &["a", "a"]));
        let go =
            ParsedFile::parse("a.go", "package p\nfunc f(a int) { g(a) }\n", Language::Go).unwrap();
        let owner = go.all_functions().into_iter().next().unwrap();
        assert!(!one_node_cfg_is_complete(&go, &owner, 1, &["a"]));
        let py = ParsedFile::parse("a.py", "def f(a):\n    g(a)\n", Language::Python).unwrap();
        let owner = py.all_functions().into_iter().next().unwrap();
        assert!(one_node_cfg_is_complete(&py, &owner, 1, &["a"]));
        assert!(!super::super::js_single::single_node_cfg_is_complete(
            &py,
            1,
            &["a"]
        ));
    }
}
