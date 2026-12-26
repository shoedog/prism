//! Bounded string values for the write census. Each readable binding is a
//! possible write target, including when another assignment replaces it.
use super::{ancestors, assignment_value, children, import_path, ParsedFile, Suite, Value};
use crate::ast::python::strings::{decode_body, decode_string};
use crate::resolution::python::local_names::extract::{parameters, targets};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

const MAX_DEPTH: usize = 16;
const MAX_VALUES: usize = 32;
const MAX_LENGTH: usize = 4096;

pub(super) struct Strings<'a> {
    path: &'a str,
    file: &'a ParsedFile,
    module: &'a Suite<'a>,
    local: BTreeMap<usize, Local<'a>>,
    incomplete: bool,
}

struct Local<'a> {
    suite: Suite<'a>,
    parameters: BTreeSet<String>,
}

impl<'a> Strings<'a> {
    pub(super) fn new(path: &'a str, file: &'a ParsedFile, module: &'a Suite<'a>) -> Self {
        Self {
            path,
            file,
            module,
            local: BTreeMap::new(),
            incomplete: false,
        }
    }

    pub(super) fn read(&mut self, node: Node<'a>) -> Vec<String> {
        self.incomplete = false;
        self.value(node, MAX_DEPTH, &mut 128)
    }

    pub(super) fn attribute_names(&mut self, node: Node<'a>) -> Vec<String> {
        let values = self.read(node);
        if self.incomplete {
            Vec::new()
        } else {
            values
        }
    }

    pub(super) fn class_reference(&mut self, node: Node<'a>, reference: &str) -> Option<String> {
        let (head, tail) = reference.split_once('.').unwrap_or((reference, ""));
        let (module_suite, path) = (self.module, self.path);
        let (suite, at) = self.suite(node, head)?;
        if std::ptr::eq(suite, module_suite) {
            return Some(reference.to_owned());
        }
        let binding = suite.single(head)?;
        let Value::Import { module, member } = binding.value else {
            return None;
        };
        if binding.statement.end_byte() > at {
            return None;
        }
        Some(super::qualified(
            &super::qualified(&import_path(path, module)?, member.unwrap_or_default()),
            tail,
        ))
    }

    fn value(&mut self, node: Node<'a>, depth: usize, fuel: &mut usize) -> Vec<String> {
        if depth == 0 || *fuel == 0 || node.has_error() {
            self.incomplete = true;
            return Vec::new();
        }
        *fuel -= 1;
        let depth = depth - 1;
        let field = |name| node.child_by_field_name(name);
        let values = match node.kind() {
            "identifier" => self.name(node, depth, fuel),
            "string" => self.string(node, depth, fuel),
            "concatenated_string" => children(node).fold(vec![String::new()], |left, part| {
                combine(left, self.value(part, depth, fuel))
            }),
            "parenthesized_expression" => children(node)
                .next()
                .map_or_else(Vec::new, |inner| self.value(inner, depth, fuel)),
            "binary_operator" if field("operator").is_some_and(|op| op.kind() == "+") => {
                let left = field("left").map_or_else(Vec::new, |n| self.value(n, depth, fuel));
                let right = field("right").map_or_else(Vec::new, |n| self.value(n, depth, fuel));
                combine(left, right)
            }
            _ => Vec::new(),
        };
        self.incomplete |= values.is_empty() || values.len() == MAX_VALUES;
        values
    }

    fn string(&mut self, node: Node<'a>, depth: usize, fuel: &mut usize) -> Vec<String> {
        let text = self.file.node_text(&node);
        let prefix = text[..text.find(['\'', '"']).unwrap_or(0)].to_ascii_lowercase();
        if !matches!(prefix.as_str(), "f" | "fr" | "rf") {
            return decode_string(text).into_iter().collect();
        }

        let mut result = vec![String::new()];
        for part in children(node) {
            let piece = match part.kind() {
                "string_start" | "string_end" => continue,
                "string_content" => {
                    let body = self
                        .file
                        .node_text(&part)
                        .replace("{{", "{")
                        .replace("}}", "}");
                    decode_body(&body, prefix.contains('r'))
                        .into_iter()
                        .collect()
                }
                "interpolation" => {
                    let Some(expr) = part.child_by_field_name("expression") else {
                        return Vec::new();
                    };
                    let mut cursor = part.walk();
                    if part.children(&mut cursor).any(|token| {
                        token != expr && !matches!(token.kind(), "{" | "}" | "comment")
                    }) {
                        return Vec::new();
                    }
                    self.value(expr, depth, fuel)
                }
                _ => return Vec::new(),
            };
            result = combine(result, piece);
        }
        result
    }

    fn name(&mut self, node: Node<'a>, depth: usize, fuel: &mut usize) -> Vec<String> {
        let file = self.file;
        let name = file.node_text(&node);
        let Some((suite, at)) = self.suite(node, name) else {
            return Vec::new();
        };
        if suite.damaged(name) {
            return Vec::new();
        }
        let Some(bindings) = suite.names.get(name) else {
            if name == "__name__" && suite.stars.is_empty() {
                let stem = self
                    .path
                    .strip_suffix("/__init__.py")
                    .or_else(|| self.path.strip_suffix(".py"));
                return stem
                    .map(|path| path.replace('/', "."))
                    .into_iter()
                    .collect();
            }
            return Vec::new();
        };

        let candidates = bindings.iter().filter(|b| b.statement.end_byte() <= at);
        let count = candidates.clone().count();
        let rhs: Vec<_> = candidates
            .map(|b| b.statement)
            .filter(|stmt| stmt.kind() == "assignment")
            .filter(|stmt| {
                stmt.child_by_field_name("left")
                    .is_some_and(|lhs| lhs.kind() == "identifier" && file.node_text(&lhs) == name)
            })
            .filter_map(assignment_value)
            .collect();
        self.incomplete |= rhs.len() != count || rhs.len() >= MAX_VALUES;
        rhs.into_iter()
            .flat_map(|expr| self.value(expr, depth, fuel))
            .take(MAX_VALUES)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    fn suite(&mut self, node: Node<'a>, name: &str) -> Option<(&Suite<'a>, usize)> {
        let mut at = node.start_byte();
        let mut inner = node;
        let mut local = None;
        for parent in ancestors(node) {
            let kind = parent.kind();
            if kind == "lambda" && parent.child_by_field_name("body") == Some(inner) {
                let mut bound = false;
                if let Some(params) = parent.child_by_field_name("parameters") {
                    parameters(&params, self.file.source.as_bytes(), &mut |param| {
                        bound |= param == name
                    });
                }
                if bound {
                    return None;
                }
                at = usize::MAX;
            }
            if kind == "generator_expression" || kind.ends_with("_comprehension") {
                for binding in children(parent).filter(|n| n.kind() == "for_in_clause") {
                    if let Some(target) = binding.child_by_field_name("left") {
                        let mut bound = false;
                        targets(&target, self.file.source.as_bytes(), &mut |n| {
                            bound |= n == name
                        });
                        if bound {
                            return None;
                        }
                    }
                }
            }
            if matches!(kind, "function_definition" | "class_definition")
                && parent.child_by_field_name("body") == Some(inner)
                && (kind == "function_definition" || at != usize::MAX)
            {
                let scope = self.local.entry(parent.start_byte()).or_insert_with(|| {
                    let mut names = BTreeSet::new();
                    if let Some(params) = parent.child_by_field_name("parameters") {
                        parameters(&params, self.file.source.as_bytes(), &mut |name| {
                            names.insert(name);
                        });
                    }
                    Local {
                        suite: Suite::read(inner, self.file),
                        parameters: names,
                    }
                });
                if scope.parameters.contains(name) {
                    return None;
                }
                if scope.suite.names.contains_key(name) || scope.suite.damaged(name) {
                    local = Some((parent.start_byte(), at));
                    break;
                }
                if kind == "function_definition" {
                    // The call can execute after an enclosing suite has finished assigning.
                    at = usize::MAX;
                }
            }
            inner = parent;
        }
        if let Some((key, at)) = local {
            Some((&self.local[&key].suite, at))
        } else {
            Some((self.module, at))
        }
    }
}

fn combine(left: Vec<String>, right: Vec<String>) -> Vec<String> {
    left.into_iter()
        .flat_map(|prefix| {
            right.iter().filter_map(move |suffix| {
                (prefix.len() + suffix.len() <= MAX_LENGTH).then(|| prefix.clone() + suffix)
            })
        })
        .take(MAX_VALUES)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::languages::Language;

    fn check(path: &str, source: &str, expected: &[&[&str]]) {
        let file = ParsedFile::parse(path, source, Language::Python).unwrap();
        let root = file.tree.root_node();
        let suite = Suite::read(root, &file);
        let mut strings = Strings::new(path, &file, &suite);
        let actual: Vec<_> = super::super::descendants(root)
            .filter(|node| node.kind() == "call")
            .filter(|node| {
                node.child_by_field_name("function")
                    .is_some_and(|function| file.node_text(&function) == "sink")
            })
            .map(|call| {
                strings.read(
                    children(call.child_by_field_name("arguments").unwrap())
                        .next()
                        .unwrap(),
                )
            })
            .collect();
        assert_eq!(actual, expected, "{source}");
    }

    #[test]
    fn python_patch_strings_fold_literals_and_plain_replacements() {
        check(
            "pkg/__init__.py",
            r#"
MODULE = __name__
NAME = ('C')
sink(f"{MODULE}.{NAME}" r".slot")
sink(fr'{{{MODULE}}}\n')
sink(f'\x6d' + u'\u0065\164\U00000068')
sink(b'bytes')
sink(f"{NAME!r}")
sink(f"{NAME:>3}")
sink(f"{NAME=}")
sink("\N{LATIN SMALL LETTER M}")
"#,
            &[
                &["pkg.C.slot"],
                &["{pkg}\\n"],
                &["meth"],
                &[],
                &[],
                &[],
                &[],
                &[],
            ],
        );
    }

    #[test]
    fn python_patch_strings_use_lexical_scopes_and_bound_recursion() {
        check(
            "writer.py",
            r#"
NAME = "module"
def outer():
    NAME = "outer"
    def inner(param):
        sink(f"{NAME}.slot")
        sink(param)
outer()
class Group:
    NAME = "class"
    sink(NAME)
    def f(self):
        sink(NAME)
callback = lambda NAME: sink(NAME)
unshadowed = lambda: sink(NAME)
[sink(NAME) for NAME in values]
"#,
            &[
                &["outer.slot"],
                &[],
                &["class"],
                &["module"],
                &[],
                &["module"],
                &[],
            ],
        );
        let mut source = String::from("S0 = 'value'\n");
        for i in 1..=MAX_DEPTH {
            source.push_str(&format!("S{i} = S{}\n", i - 1));
        }
        source.push_str(&format!("sink(S{MAX_DEPTH})\n"));
        check("writer.py", &source, &[&[]]);
    }
}
