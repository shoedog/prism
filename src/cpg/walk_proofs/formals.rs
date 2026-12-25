//! Formal parameters of a function node (a port of the offline classifier's `formals`), for the
//! dispatch proof (receiver and method signatures) and the version proof (parameter versions).

use tree_sitter::Node;

use super::syntax::{children, field, REST};

/// One formal: its binding node (absent for an unnamed Go parameter), declared type node,
/// whether it is a rest/variadic formal, its initializer (JS/TS and Python defaults) and whether
/// it can only be passed by keyword (Python, after `*` or `*args`).
#[derive(Clone, Copy)]
pub(in crate::cpg) struct Formal<'a> {
    pub binding: Option<Node<'a>>,
    pub type_node: Option<Node<'a>>,
    pub rest: bool,
    pub default: Option<Node<'a>>,
    pub keyword_only: bool,
}

/// The formals in declaration order; `None` when the function has no parameter list. A TS `this`
/// parameter and separators are not formals.
pub(in crate::cpg) fn formals(function: Node<'_>) -> Option<Vec<Formal<'_>>> {
    let Some(parameters) = field(Some(function), &["parameters"]) else {
        return field(Some(function), &["parameter"]).map(|bare| {
            vec![Formal {
                binding: Some(bare),
                type_node: None,
                rest: false,
                default: None,
                keyword_only: false,
            }]
        });
    };
    let mut result = Vec::new();
    let mut keyword_only = false;
    for node in children(parameters) {
        let kind = node.kind();
        if kind == "keyword_separator" {
            keyword_only = true;
        }
        if matches!(kind, "positional_separator" | "keyword_separator") {
            continue;
        }
        if matches!(
            kind,
            "parameter_declaration" | "variadic_parameter_declaration"
        ) {
            let mut cursor = node.walk();
            let names: Vec<Option<Node<'_>>> = node
                .children_by_field_name("name", &mut cursor)
                .map(Some)
                .collect();
            for name in if names.is_empty() { vec![None] } else { names } {
                result.push(Formal {
                    binding: name,
                    type_node: field(Some(node), &["type"]),
                    rest: REST.contains(&kind),
                    default: None,
                    keyword_only: false,
                });
            }
            continue;
        }
        let mut binding =
            field(Some(node), &["name", "pattern", "left"]).or_else(|| {
                match children(node).first() {
                    Some(first) if kind == "typed_parameter" => Some(*first),
                    _ => Some(node),
                }
            });
        if binding.is_some_and(|binding| binding.kind() == "this") {
            continue;
        }
        let rest = binding.is_some_and(|binding| REST.contains(&binding.kind()));
        if rest {
            binding = binding.and_then(|binding| children(binding).first().copied());
        }
        result.push(Formal {
            binding,
            type_node: field(Some(node), &["type"]),
            rest,
            default: field(Some(node), &["value", "right"]),
            keyword_only,
        });
        // Python: everything after `*args` is keyword-only.
        keyword_only |= rest && matches!(kind, "list_splat_pattern" | "typed_parameter");
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::ParsedFile;
    use crate::cpg::walk_proofs::syntax::{txt, FUNCTIONS};
    use crate::languages::Language;

    /// `(binding text, rest)` of every formal of the last function in `source`.
    fn bindings(language: Language, ext: &str, source: &str) -> Vec<(String, bool)> {
        let parsed = ParsedFile::parse(&format!("a.{ext}"), source, language).unwrap();
        assert_eq!(parsed.parse_error_count, 0, "{source}");
        let mut last = None;
        let mut stack = vec![parsed.tree.root_node()];
        while let Some(node) = stack.pop() {
            if FUNCTIONS.contains(&node.kind())
                && last.is_none_or(|l: Node<'_>| node.start_byte() > l.start_byte())
            {
                last = Some(node);
            }
            stack.extend(children(node));
        }
        formals(last.unwrap())
            .unwrap_or_default()
            .into_iter()
            .map(|f| (txt(&parsed, f.binding).unwrap_or("").to_owned(), f.rest))
            .collect()
    }

    fn named(items: &[(&str, bool)]) -> Vec<(String, bool)> {
        items.iter().map(|(n, r)| (n.to_string(), *r)).collect()
    }

    #[test]
    fn a_bare_arrow_parameter_is_a_formal() {
        let js = Language::JavaScript;
        assert_eq!(
            bindings(js, "js", "const f = t => { g(t); };"),
            named(&[("t", false)])
        );
        // Control: the parenthesised form.
        assert_eq!(
            bindings(js, "js", "const f = (t) => { g(t); };"),
            named(&[("t", false)])
        );
    }

    #[test]
    fn a_rest_formal_binds_its_inner_name() {
        let js = Language::JavaScript;
        assert_eq!(
            bindings(js, "js", "function f(a, ...t) { g(t); }"),
            named(&[("a", false), ("t", true)])
        );
        assert_eq!(
            bindings(js, "js", "function f(a, t) { g(t); }"),
            named(&[("a", false), ("t", false)])
        );
    }

    #[test]
    fn a_typescript_this_parameter_is_not_a_formal() {
        assert_eq!(
            bindings(
                Language::TypeScript,
                "ts",
                "function f(this: Ctx, t: string) { g(t); }"
            ),
            named(&[("t", false)])
        );
    }

    #[test]
    fn a_typed_python_parameter_is_a_formal_and_separators_are_not() {
        let py = Language::Python;
        assert_eq!(
            bindings(py, "py", "def f(a, /, t: int, *, k=1):\n    g(t)\n"),
            named(&[("a", false), ("t", false), ("k", false)])
        );
        assert_eq!(
            bindings(py, "py", "def f(a, t):\n    g(t)\n"),
            named(&[("a", false), ("t", false)])
        );
    }

    #[test]
    fn go_names_share_one_type_and_an_unnamed_parameter_has_no_binding() {
        let go = Language::Go;
        assert_eq!(
            bindings(go, "go", "package p\nfunc f(a, b string, ns ...int) {}\n"),
            named(&[("a", false), ("b", false), ("ns", true)])
        );
        assert_eq!(
            bindings(go, "go", "package p\nfunc f(string) {}\n"),
            named(&[("", false)])
        );
    }
}
