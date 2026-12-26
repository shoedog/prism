//! Source-only Python syntax helpers for route adapters.
use crate::ast::{python::strings::decode_string, ParsedFile};
use std::{borrow::Cow, collections::BTreeSet};
use tree_sitter::Node;
use unicode_normalization::UnicodeNormalization;

pub(super) fn normalized(name: &str) -> Cow<'_, str> {
    if name.is_ascii() {
        Cow::Borrowed(name)
    } else {
        Cow::Owned(name.nfkc().collect())
    }
}

pub(crate) fn literal_string(file: &ParsedFile, node: Node<'_>) -> Option<String> {
    match node.kind() {
        "string" => decode_string(file.node_text(&node)),
        "concatenated_string" => {
            let mut result = String::new();
            for child in children(node) {
                result.push_str(&literal_string(file, child)?);
            }
            Some(result)
        }
        "parenthesized_expression" => literal_string(file, *children(node).first()?),
        "binary_operator" if file.node_text(&node.child_by_field_name("operator")?) == "+" => {
            Some(format!(
                "{}{}",
                literal_string(file, node.child_by_field_name("left")?)?,
                literal_string(file, node.child_by_field_name("right")?)?
            ))
        }
        _ => None,
    }
}

pub(crate) mod fastapi;
pub(crate) mod flask;

use super::{MethodSet, Site};

pub(crate) struct PythonArgs<'tree>(Option<Node<'tree>>);

pub(crate) fn arguments(call: Node<'_>) -> PythonArgs<'_> {
    PythonArgs(call.child_by_field_name("arguments"))
}

#[derive(Clone, Copy)]
pub(crate) enum PythonArg<'tree> {
    Written(Node<'tree>),
    Absent,
    Unknown(Node<'tree>),
}

impl<'tree> PythonArg<'tree> {
    pub(crate) fn written(self) -> Option<Node<'tree>> {
        match self {
            Self::Written(node) => Some(node),
            _ => None,
        }
    }

    pub(crate) fn none_as_absent(self) -> Self {
        match self {
            Self::Written(node) if ungroup(node).kind() == "none" => Self::Absent,
            _ => self,
        }
    }
}

impl<'tree> PythonArgs<'tree> {
    pub(crate) fn keyword(&self, file: &ParsedFile, key: &str) -> PythonArg<'tree> {
        let mut hidden = PythonArg::Absent;
        for arg in self.nodes() {
            match arg.kind() {
                "keyword_argument"
                    if arg
                        .child_by_field_name("name")
                        .is_some_and(|name| normalized(file.node_text(&name)) == key) =>
                {
                    return arg
                        .child_by_field_name("value")
                        .map_or(PythonArg::Unknown(arg), PythonArg::Written);
                }
                "dictionary_splat" => hidden = PythonArg::Unknown(arg),
                _ => {}
            }
        }
        hidden
    }

    pub(crate) fn get(&self, file: &ParsedFile, key: &str, position: usize) -> PythonArg<'tree> {
        let keyword = self.keyword(file, key);
        if matches!(keyword, PythonArg::Written(_)) {
            return keyword;
        }
        for (index, arg) in self
            .nodes()
            .into_iter()
            .filter(|arg| !matches!(arg.kind(), "keyword_argument" | "dictionary_splat"))
            .enumerate()
        {
            if arg.kind() == "list_splat" {
                return PythonArg::Unknown(arg);
            }
            if index == position {
                return PythonArg::Written(arg);
            }
        }
        keyword
    }

    pub(crate) fn accepts(&self, file: &ParsedFile, slots: &[&str], extra_keywords: bool) -> bool {
        if self.0.is_none_or(|args| args.has_error()) {
            return false;
        }
        let mut names = BTreeSet::new();
        let mut count = 0;
        let mut splat = false;
        for arg in self.nodes() {
            match arg.kind() {
                "keyword_argument" => {
                    let Some(key) = arg.child_by_field_name("name") else {
                        return false;
                    };
                    let key = normalized(file.node_text(&key));
                    if key == "self"
                        || (!extra_keywords && !slots.contains(&key.as_ref()))
                        || !names.insert(key)
                    {
                        return false;
                    }
                }
                "dictionary_splat" => (),
                "list_splat" => splat = true,
                _ => {
                    if count == slots.len() {
                        return false;
                    }
                    if !splat && !names.insert(Cow::Borrowed(slots[count])) {
                        return false;
                    }
                    count += 1;
                }
            }
        }
        true
    }

    pub(crate) fn unpacked(&self) -> bool {
        self.nodes()
            .iter()
            .any(|node| matches!(node.kind(), "list_splat" | "dictionary_splat"))
    }

    pub(crate) fn nodes(&self) -> Vec<Node<'tree>> {
        self.0.map_or_else(Vec::new, children)
    }
}

pub(crate) fn children(node: Node<'_>) -> Vec<Node<'_>> {
    node.named_children(&mut node.walk())
        .filter(|node| !node.is_extra())
        .collect()
}

pub(crate) fn walk(root: Node<'_>) -> Vec<Node<'_>> {
    let mut pending = vec![root];
    let mut nodes = Vec::new();
    while let Some(node) = pending.pop() {
        nodes.push(node);
        pending.extend(children(node).into_iter().rev());
    }
    nodes
}

pub(super) fn comprehension(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression"
    )
}

pub(super) fn first_iterable(clause: Node<'_>) -> bool {
    clause.kind() == "for_in_clause"
        && clause.parent().is_some_and(|parent| {
            comprehension(parent)
                && children(parent)
                    .into_iter()
                    .find(|node| node.kind() == "for_in_clause")
                    == Some(clause)
        })
}

pub(crate) fn ungroup(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let Some(inner) = children(node).first().copied() else {
            break;
        };
        node = inner;
    }
    node
}

pub(crate) fn literal_methods(file: &ParsedFile, node: Node<'_>) -> MethodSet {
    let expression = ungroup(node);
    if matches!(expression.kind(), "list" | "tuple" | "set") {
        if let Some(methods) = children(expression)
            .into_iter()
            .map(|item| literal_string(file, item))
            .collect::<Option<Vec<_>>>()
        {
            return MethodSet::known(methods.into_iter().map(|method| method.to_uppercase()));
        }
    }
    MethodSet::unknown(file.node_text(&node))
}

pub(crate) fn site(file: &ParsedFile, node: Node<'_>) -> Site {
    Site {
        file: file.path.clone(),
        line: node.start_position().row + 1,
        start_byte: node.start_byte(),
        end_byte: node.end_byte(),
    }
}

pub(crate) fn attribute(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    Some((
        node.child_by_field_name("object")?,
        node.child_by_field_name("attribute")?,
    ))
}
