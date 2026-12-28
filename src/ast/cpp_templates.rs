//! C++ `template <..>` headers (#529). A template function is one function: the definition inside
//! its headers. A header line belongs to it, and a class template is no function.

use super::{ParsedFile, PathSpan};
use crate::languages::Language;
use std::{collections::BTreeMap, ops::Range};
use tree_sitter::Node;

#[derive(Clone)]
pub(crate) struct TemplateHeader {
    bytes: Range<usize>,
    pub(crate) legacy_wrapper: Option<Range<usize>>,
}

pub(super) type HeaderRanges = BTreeMap<usize, BTreeMap<String, Vec<TemplateHeader>>>;

fn is_wrapper(node: &Node<'_>) -> bool {
    matches!(node.kind(), "template_declaration" | "friend_declaration")
}

impl ParsedFile {
    /// The definition directly inside a C++ template or friend wrapper.
    pub fn cpp_wrapped_function<'a>(&self, mut node: Node<'a>) -> Option<Node<'a>> {
        if self.language != Language::Cpp || !is_wrapper(&node) {
            return None;
        }
        loop {
            let mut cursor = node.walk();
            node = node
                .named_children(&mut cursor)
                .find(|child| child.kind() == "function_definition" || is_wrapper(child))?;
            if node.kind() == "function_definition" {
                return Some(node);
            }
        }
    }

    /// The function together with its own C++ headers.
    pub fn function_extent<'a>(&self, mut node: Node<'a>) -> Node<'a> {
        if self.language == Language::Cpp && node.kind() == "function_definition" {
            while let Some(parent) = node.parent().filter(is_wrapper) {
                node = parent;
            }
        }
        node
    }

    /// The inclusive source lines owned by the function.
    pub fn function_extent_lines(&self, node: &Node<'_>) -> (usize, usize) {
        self.node_line_range(&self.function_extent(*node))
    }

    pub(crate) fn cpp_template_definition(&self, node: Node<'_>) -> bool {
        let outer = self.function_extent(node);
        outer.kind() == "template_declaration"
            || (outer.kind() == "friend_declaration"
                && outer
                    .named_children(&mut outer.walk())
                    .any(|child| child.kind() == "template_declaration"))
    }

    fn cpp_template_headers<'a>(&self, definition: Node<'a>) -> Vec<Node<'a>> {
        let mut headers = Vec::new();
        if !self.cpp_template_definition(definition) {
            return headers;
        }
        let mut child = definition;
        while let Some(wrapper) = child.parent().filter(is_wrapper) {
            headers.extend(
                wrapper
                    .named_children(&mut wrapper.walk())
                    .filter(|node| *node != child),
            );
            child = wrapper;
        }
        headers
    }

    /// The uses in the headers around `definition`, evaluated or not. The definition itself, with
    /// a constraint behind its parameters, is read by the caller.
    pub(crate) fn cpp_template_header_uses(&self, definition: Node<'_>) -> Vec<PathSpan> {
        self.cpp_template_headers(definition)
            .into_iter()
            .flat_map(|header| {
                let (start, end) = self.node_line_range(&header);
                self.rvalue_identifier_spans_on_lines(&header, &(start..=end).collect())
                    .into_iter()
                    .filter(move |span| {
                        header.start_byte() <= span.start_byte && span.end_byte <= header.end_byte()
                    })
            })
            .collect()
    }

    pub(crate) fn cpp_template_header_at(
        &self,
        name: &str,
        line: usize,
        bytes: &Range<usize>,
    ) -> Option<&TemplateHeader> {
        if self.language != Language::Cpp {
            return None;
        }
        let ranges = self.cpp_template_header_ranges.get_or_init(|| {
            let mut ranges = HeaderRanges::new();
            if !self.source.contains("template") {
                return ranges;
            }
            for definition in self.all_functions() {
                let headers = self.cpp_template_headers(definition);
                if headers.is_empty() {
                    continue;
                }
                if let Some(name) = self.dfg_owner_name(&definition) {
                    // Main named only a template wrapper with a direct function definition.
                    let legacy_wrapper = definition
                        .parent()
                        .filter(|p| p.kind() == "template_declaration");
                    ranges
                        .entry(definition.start_position().row + 1)
                        .or_default()
                        .entry(name)
                        .or_default()
                        .extend(headers.into_iter().map(|header| {
                            TemplateHeader {
                                bytes: header.byte_range(),
                                legacy_wrapper: legacy_wrapper
                                    .filter(|wrapper| Some(*wrapper) == header.parent())
                                    .map(|wrapper| wrapper.byte_range()),
                            }
                        }));
                }
            }
            ranges
        });
        ranges
            .get(&line)
            .and_then(|owners| owners.get(name))
            .and_then(|headers| {
                headers.iter().find(|header| {
                    header.bytes.start <= bytes.start && bytes.end <= header.bytes.end
                })
            })
    }

    pub(crate) fn cpp_function_header_start(&self, start: usize, end: usize) -> Option<usize> {
        if self.language != Language::Cpp || start >= end {
            return None;
        }
        let root = self.tree.root_node();
        let node = root.descendant_for_byte_range(start, end)?;
        let definition = std::iter::successors(Some(node), Node::parent)
            .take_while(|node| node.byte_range() == (start..end))
            .find(|node| node.kind() == "function_definition")?;
        let line = definition.start_position().row + 1;
        let first = self.function_extent_lines(&definition).0;
        (first < line).then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use crate::ast::ParsedFile;
    use crate::languages::Language;
    use std::collections::BTreeMap;

    /// The functions of a file as `name first-last`, and the function that each line belongs to.
    fn read(source: &str) -> (Vec<String>, Vec<String>, BTreeMap<usize, usize>) {
        let file = ParsedFile::parse("a.cc", source, Language::Cpp).unwrap();
        let show = |node: tree_sitter::Node<'_>| {
            let name = file.language.function_name(&node).unwrap();
            let (first, last) = file.node_line_range(&node);
            format!("{} {first}-{last}", file.node_text(&name))
        };
        let functions = file.all_functions().into_iter().map(show).collect();
        let lines = 1..=source.lines().count();
        let of_line = |line| file.enclosing_function(line).map_or("-".into(), show);
        (
            functions,
            lines.map(of_line).collect(),
            file.all_functions()
                .into_iter()
                .filter_map(|node| {
                    let line = node.start_position().row + 1;
                    file.cpp_function_header_start(node.start_byte(), node.end_byte())
                        .map(|first| (line, first))
                })
                .collect(),
        )
    }

    #[test]
    fn a_template_is_the_definition_inside_its_headers() {
        type Case<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [(usize, usize)]);
        let table: &[Case<'_>] = &[
            (
                "template <class T>\nT id(T v) {\n  return v;\n}\n",
                &["id 2-4"],
                &["id 2-4"; 4],
                &[(2, 1)],
            ),
            (
                "template <class T> T id(T v) {\n  return v;\n}\n",
                &["id 1-3"],
                &["id 1-3"; 3],
                &[],
            ),
            // Two headers, the outer one of the class.
            (
                "template <class A>\ntemplate <class B>\nint K<A>::run(B b) {\n  return b;\n}\n",
                &["run 3-5"],
                &["run 3-5"; 5],
                &[(3, 1)],
            ),
            (
                "struct K {\n  template <class B>\n  friend int run(K, B b) {\n    return b;\n  }\n};\n",
                &["run 3-5"],
                &["-", "run 3-5", "run 3-5", "run 3-5", "run 3-5", "-"],
                &[(3, 2)],
            ),
            // A class template is no function, its method is one.
            (
                "template <class T>\nstruct K {\n  T v;\n  T get() {\n    return v;\n  }\n};\n",
                &["get 4-6"],
                &["-", "-", "-", "get 4-6", "get 4-6", "get 4-6", "-"],
                &[],
            ),
            ("template <class T>\nT zero = T(0);\n", &[], &["-"; 2], &[]),
            ("template <class T>\nT id(T v);\n", &[], &["-"; 2], &[]),
            // Control: no template.
            (
                "\nint id(int v) {\n  return v;\n}\n",
                &["id 2-4"],
                &["-", "id 2-4", "id 2-4", "id 2-4"],
                &[],
            ),
        ];
        for (source, functions, lines, headers) in table {
            let read = read(source);
            assert_eq!(read.0, *functions, "{source}");
            assert_eq!(read.1, *lines, "{source}");
            assert_eq!(read.2, headers.iter().copied().collect(), "{source}");
        }
    }
}
