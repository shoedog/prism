//! Parameter counts from the C and C++ syntax trees (#1331).

use super::ParsedFile;
use crate::call_graph::c::macro_census::ArityMacros;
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
    pub(crate) fn cpp_definition<'tree>(
        &self,
        mut node: Node<'tree>,
    ) -> Option<CppDefinition<'tree>> {
        while node.kind() == "template_declaration" {
            let mut cursor = node.walk();
            let inner = node
                .named_children(&mut cursor)
                .find(|c| matches!(c.kind(), "template_declaration" | "function_definition"))?;
            node = inner;
        }
        // The declarator next to the name is the last one: `int (*f(int a))(double)`.
        let mut next = node.child_by_field_name("declarator");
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
            destructor: last_name(name).is_some_and(|(_, destructor)| destructor)
                || (self.language == crate::languages::Language::C && before.ends_with('~')),
            name,
            parameters: list,
        })
    }
}

pub(crate) fn last_name(mut node: Node<'_>) -> Option<(Node<'_>, bool)> {
    loop {
        node = match node.kind() {
            "identifier" | "field_identifier" | "type_identifier" | "operator_name" => {
                return Some((node, false))
            }
            "field_expression" => node.child_by_field_name("field")?,
            "qualified_identifier" | "template_function" | "template_method" => {
                let mut cursor = node.walk();
                node.children_by_field_name("name", &mut cursor).last()?
            }
            "destructor_name" => return Some((node.named_child(0)?, true)),
            "dependent_name" => node.named_child(0)?,
            _ => return None,
        };
    }
}

pub(crate) fn any_node(node: Node<'_>, predicate: &mut impl FnMut(Node<'_>) -> bool) -> bool {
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
    if list.has_error() || any_node(list, &mut has_directive) {
        return None;
    }
    let mut cursor = list.walk();
    let mut parameters = list
        .children(&mut cursor)
        .filter(|n| !n.is_extra() && (n.is_named() || n.kind() == "..."))
        .peekable();
    let first = parameters.next();
    let lone = first.is_some() && parameters.peek().is_none();
    if macros.changes_list(&source[list.byte_range()], !c_source, !lone) {
        return None;
    }
    let mut count = 0;
    let mut min = 0;
    let mut variadic = false;
    let mut zero_unknown = false;
    for parameter in first.into_iter().chain(parameters) {
        match parameter.kind() {
            "..." | "variadic_parameter" => variadic = true,
            "optional_parameter_declaration" => count += 1,
            "parameter_declaration" => {
                let first = parameter.child(0)?;
                if &source[first.byte_range()] == "this" {
                    return None;
                }
                if lone && parameter.child_by_field_name("declarator").is_none() {
                    let ty = parameter.child_by_field_name("type")?;
                    if &source[ty.byte_range()] == "void" {
                        return Some(Arity {
                            min: 0,
                            max: Some(0),
                            zero_unknown: false,
                        });
                    }
                    zero_unknown = !matches!(ty.kind(), "primitive_type" | "sized_type_specifier");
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
            ("int n, Args&&... args", None),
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
