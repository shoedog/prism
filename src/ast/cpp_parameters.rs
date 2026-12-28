//! Parameter counts from the C and C++ syntax trees (#1331).

use super::ParsedFile;
use crate::call_graph::c::macro_census::{ArityMacros, MacroReplacement};
use serde::{Deserialize, Serialize};
use tree_sitter::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Arity {
    pub min: usize,
    pub max: Option<usize>,
    pub zero_unknown: bool,
}

pub(crate) struct CppDefinition<'a> {
    pub at: usize,
    pub destructor: bool,
    pub name: Node<'a>,
    pub parameters: Node<'a>,
}

impl ParsedFile {
    /// `node` is a function node of a C or C++ file.
    pub(crate) fn cpp_definition<'tree>(&self, node: Node<'tree>) -> Option<CppDefinition<'tree>> {
        let mut cursor = node.walk();
        let definition = match node.kind() {
            "template_declaration" => node
                .children(&mut cursor)
                .find(|c| c.kind() == "function_definition")?,
            _ => node,
        };
        // The declarator next to the name is the last one: `int (*f(int a))(double)`.
        let mut next = definition.child_by_field_name("declarator");
        let mut found = None;
        while let Some(declarator) = next {
            if declarator.kind() == "function_declarator" {
                found = Some(declarator);
            }
            next = declarator.child_by_field_name("declarator").or_else(|| {
                let mut cursor = declarator.walk();
                let inner = declarator
                    .named_children(&mut cursor)
                    .find(|c| c.kind().ends_with("_declarator"));
                inner
            });
        }
        let found = found?;
        let list = found.child_by_field_name("parameters")?;
        let name = found.child_by_field_name("declarator")?;
        // Parsed as C, the `~` stands before the declarator.
        let before = self.source.get(..found.start_byte())?.trim_end();
        Some(CppDefinition {
            at: found.start_byte(),
            destructor: self.node_text(&name).contains('~') || before.ends_with('~'),
            name,
            parameters: list,
        })
    }
}

pub(crate) fn any_node(node: Node<'_>, predicate: &impl Fn(Node<'_>) -> bool) -> bool {
    if predicate(node) {
        return true;
    }
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .any(|child| any_node(child, predicate));
    found
}

pub(crate) fn has_directive(node: Node<'_>) -> bool {
    node.kind().starts_with("preproc_")
}

pub(crate) fn arity(
    list: Node<'_>,
    source: &str,
    c_source: bool,
    macros: &ArityMacros,
) -> Option<Arity> {
    if list.has_error()
        || any_node(list, &has_directive)
        || macros.changes_list(&source[list.byte_range()], !c_source, true)
    {
        return None;
    }
    let mut cursor = list.walk();
    let mut parameters = list
        .children(&mut cursor)
        .filter(|n| !n.is_extra() && (n.is_named() || n.kind() == "..."))
        .peekable();
    let mut count = 0;
    let mut min = 0;
    let mut variadic = false;
    let mut zero_unknown = false;
    while let Some(parameter) = parameters.next() {
        match parameter.kind() {
            "..." | "variadic_parameter" | "variadic_parameter_declaration" => variadic = true,
            "optional_parameter_declaration" => count += 1,
            "parameter_declaration" => {
                let first = parameter.child(0)?;
                if &source[first.byte_range()] == "this" {
                    return None;
                }
                if count == 0 && !variadic && parameters.peek().is_none() {
                    let mut cursor = parameter.walk();
                    let mut parts = parameter
                        .named_children(&mut cursor)
                        .filter(|n| !n.is_extra());
                    if let Some(ty) = parts
                        .next()
                        .filter(|n| Some(*n) == parameter.child_by_field_name("type"))
                    {
                        let name = &source[ty.byte_range()];
                        let only_type = parts.all(|n| {
                            macros.replacement(&source[n.byte_range()])
                                == Some(MacroReplacement::Empty)
                        });
                        if only_type && macros.replacement(name) == Some(MacroReplacement::Empty) {
                            return None;
                        }
                        if only_type && name == "void" {
                            return Some(Arity {
                                min: 0,
                                max: Some(0),
                                zero_unknown: false,
                            });
                        }
                        zero_unknown = only_type
                            && matches!(ty.kind(), "type_identifier" | "qualified_identifier");
                    }
                }
                count += 1;
                min = count;
            }
            _ => return None,
        }
    }
    if c_source && count == 0 && !variadic {
        return None; // Empty C definition without a prototype.
    }
    Some(Arity {
        min,
        max: (!variadic).then_some(count),
        zero_unknown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arity_of_a_written_list() {
        let table: &[(&str, Option<(usize, Option<usize>)>)] = &[
            ("", Some((0, Some(0)))),
            ("void", Some((0, Some(0)))),
            (" /* a, b */ ", Some((0, Some(0)))),
            ("void* p", Some((1, Some(1)))),
            ("int a, char const* b", Some((2, Some(2)))),
            ("std::map<int, long> m, int b", Some((2, Some(2)))),
            ("void (*f)(int, int), int", Some((2, Some(2)))),
            ("int a, int b = 3, int c = g(1, 2)", Some((1, Some(3)))),
            (
                "char c = ',', const char* s = \"a,\\\"b\"",
                Some((0, Some(2))),
            ),
            ("int a = 1'000, int b = 2'000", Some((0, Some(2)))),
            ("V v = {1, 2}", None),
            ("const char* f, ...", Some((1, None))),
            ("int n, Args&&... args", Some((1, None))),
            (
                "std::function<auto(int) -> int> f, int b",
                Some((2, Some(2))),
            ),
            ("int a, // one, two\n int b", Some((2, Some(2)))),
            ("std::enable_if_t<(N > 3), int> x", Some((1, Some(1)))),
            // A template default is one expression.
            ("M m = std::map<int, int>()", Some((0, Some(1)))),
            ("int a\n#ifdef X\n, int b\n#endif\n", None),
            ("void (*p)(...)", Some((1, Some(1)))),
            ("V<T...>", Some((1, Some(1)))),
            ("this X const& self, int a", None),
            ("const char* s = \")\"", Some((0, Some(1)))),
        ];
        let failures: Vec<_> = table
            .iter()
            .filter_map(|(text, expected)| {
                let source = format!("void f({text}) {{}}");
                let parsed =
                    ParsedFile::parse("a.cpp", &source, crate::languages::Language::Cpp).unwrap();
                let found = parsed
                    .all_functions()
                    .into_iter()
                    .find_map(|node| {
                        let definition = parsed.cpp_definition(node)?;
                        arity(
                            definition.parameters,
                            &source,
                            false,
                            &ArityMacros::default(),
                        )
                    })
                    .map(|a| (a.min, a.max));
                (found != *expected).then(|| format!("{text}: {found:?} != {expected:?}"))
            })
            .collect();
        assert!(failures.is_empty(), "\n{}", failures.join("\n"));
    }
}
