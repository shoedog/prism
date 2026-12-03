//! Formal parameters of a function node (a port of the offline classifier's `formals`), for the
//! dispatch proof (receiver and method signatures) and the version proof (parameter versions).

use tree_sitter::Node;

use super::syntax::{children, field, REST};

/// One formal: its binding node (absent for an unnamed Go parameter), declared type node, and
/// whether it is a rest/variadic formal.
#[derive(Clone, Copy)]
pub(super) struct Formal<'a> {
    pub binding: Option<Node<'a>>,
    pub type_node: Option<Node<'a>>,
    pub rest: bool,
}

/// The formals in declaration order; `None` when the function has no parameter list. A TS `this`
/// parameter and separators are not formals.
pub(super) fn formals(function: Node<'_>) -> Option<Vec<Formal<'_>>> {
    let Some(parameters) = field(Some(function), &["parameters"]) else {
        return field(Some(function), &["parameter"]).map(|bare| {
            vec![Formal {
                binding: Some(bare),
                type_node: None,
                rest: false,
            }]
        });
    };
    let mut result = Vec::new();
    for node in children(parameters) {
        let kind = node.kind();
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
        });
    }
    Some(result)
}
