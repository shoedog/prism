//! C++ `template <..>` headers (#529). A template function is one function: the definition inside
//! its headers. A header line belongs to it, and a class template is no function.

use super::ParsedFile;
use tree_sitter::Node;

/// The function that `node`, a `template <..>` with what follows, defines: through further headers
/// and `friend`. `None` for a class, a variable or a declaration without a body.
pub(super) fn template_function(node: Node<'_>) -> Option<Node<'_>> {
    let mut node = node;
    loop {
        let mut cursor = node.walk();
        let inner = node.named_children(&mut cursor).find(|child| {
            matches!(
                child.kind(),
                "function_definition" | "template_declaration" | "friend_declaration"
            )
        })?;
        if inner.kind() == "function_definition" {
            return Some(inner);
        }
        node = inner;
    }
}

impl ParsedFile {
    /// The first line (1-indexed) of a function together with the template headers before it, by the
    /// line on which the function starts. Empty for a language without templates.
    pub(crate) fn template_header_lines(&self) -> std::collections::BTreeMap<usize, usize> {
        let mut out = std::collections::BTreeMap::new();
        if self.language != crate::languages::Language::Cpp {
            return out;
        }
        for function in self.all_functions() {
            let mut whole = function;
            while let Some(parent) = whole
                .parent()
                .filter(|p| matches!(p.kind(), "template_declaration" | "friend_declaration"))
            {
                whole = parent;
            }
            let (first, line) = (
                whole.start_position().row + 1,
                function.start_position().row + 1,
            );
            if first < line {
                out.insert(line, first);
            }
        }
        out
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
            file.template_header_lines(),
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
