//! Which reads in the header of a nested decorated Python definition are code of the owner (#1118).
//!
//! The decorators and defaults run where the definition stands. Everything else is a capture, as it is
//! for the whole statement without this module: annotations may never run, a class body is a scope of
//! its own, and a generator or lambda runs later, so one anywhere in a decorator or default makes the
//! whole part a capture.
//!
//! A header line has no node in the CFG: `StatementLookup` places its reads on the header of the
//! enclosing compound statement. The values there are those of the read only when nothing runs in
//! between, so the definition must open the body of an `if`, `for`, `while` or `try` (comments aside),
//! and the header of that statement must not write a name the part reads. This is syntactic and fails
//! closed: another arm, a `with` body and the owner's own body give a capture, and so do (#1126):
//! - a statement below a class body of the owner at any depth, which is no CFG statement, so the reads
//!   would be placed on a header further out;
//! - a written or read name with a second spelling (`Spelling`): names are compared as they are written.
use crate::ast::python::hidden_readers::is_member_or_keyword;
use crate::ast::ParsedFile;
use std::collections::BTreeSet;
use tree_sitter::Node;

/// The ids of the decorators and default values of `wrapper` (a nested `decorated_definition`) that
/// are read as code of the owner.
pub(super) fn eager_parts(parsed: &ParsedFile, wrapper: Node<'_>) -> Vec<usize> {
    let Some(writes) = header_writes(parsed, wrapper) else {
        return Vec::new();
    };
    let spelling = Spelling::at(wrapper);
    let mut parts: Vec<Node<'_>> = named(wrapper)
        .into_iter()
        .filter(|child| child.kind() == "decorator")
        .collect();
    let parameters = wrapper
        .child_by_field_name("definition")
        .and_then(|definition| definition.child_by_field_name("parameters"));
    for formal in parameters.map(named).unwrap_or_default() {
        if matches!(
            formal.kind(),
            "default_parameter" | "typed_default_parameter"
        ) {
            parts.extend(formal.child_by_field_name("value"));
        }
    }
    parts.retain(|part| {
        !any(*part, &mut |node| {
            matches!(node.kind(), "lambda" | "generator_expression")
                || (node.kind() == "identifier" && writes.contains(parsed.node_text(&node)))
                || spelling.ambiguous(parsed, node)
        })
    });
    parts.iter().map(Node::id).collect()
}

/// When `wrapper` opens the body of an `if`, loop or `try`, the names the header of that statement can
/// write: those in the target of a `for` and of every walrus.
fn header_writes<'p>(parsed: &'p ParsedFile, wrapper: Node<'_>) -> Option<BTreeSet<&'p str>> {
    let block = wrapper.parent().filter(|block| block.kind() == "block")?;
    let first = named(block).into_iter().find(|c| c.kind() != "comment");
    let statement = block.parent()?;
    let body = match statement.kind() {
        "if_statement" => "consequence",
        "for_statement" | "while_statement" | "try_statement" => "body",
        _ => return None,
    };
    if first != Some(wrapper) || statement.child_by_field_name(body) != Some(block) {
        return None;
    }
    if below_a_class_body(statement) {
        return None;
    }
    let spelling = Spelling::at(wrapper);
    let mut writes = BTreeSet::new();
    let mut ambiguous = false;
    let mut add = |target: Node<'_>| {
        any(target, &mut |node| {
            if node.kind() == "identifier" {
                writes.insert(parsed.node_text(&node));
            }
            ambiguous |= spelling.ambiguous(parsed, node);
            false
        });
    };
    if statement.kind() == "for_statement" {
        add(statement.child_by_field_name("left")?);
    }
    let header = named(statement)
        .into_iter()
        .take_while(|part| *part != block);
    for part in header {
        any(part, &mut |node| {
            if node.kind() == "named_expression" {
                node.child_by_field_name("name")
                    .into_iter()
                    .for_each(&mut add);
            }
            false
        });
    }
    (!ambiguous).then_some(writes)
}

/// Whether a class body stands between `node` and the function that holds it.
fn below_a_class_body(node: Node<'_>) -> bool {
    std::iter::successors(node.parent(), Node::parent)
        .take_while(|outer| !matches!(outer.kind(), "function_definition" | "lambda"))
        .any(|outer| outer.kind() == "class_definition")
}

/// How names are spelled at a place of the file.
pub(super) struct Spelling {
    /// Below a `class` at any depth, where `__x` is `_C__x`.
    mangles: bool,
}

impl Spelling {
    pub(super) fn at(node: Node<'_>) -> Self {
        Self {
            mangles: std::iter::successors(node.parent(), Node::parent)
                .any(|outer| outer.kind() == "class_definition"),
        }
    }

    /// Whether `node` is a name of the scope that another spelling can stand for.
    fn ambiguous(&self, parsed: &ParsedFile, node: Node<'_>) -> bool {
        node.kind() == "identifier"
            && !is_member_or_keyword(node)
            && self.has_a_twin(parsed.node_text(&node))
    }

    /// Whether another spelling can stand for `name`: it is private in a class, or non-ASCII, which
    /// Python compares in its NFKC form.
    pub(super) fn has_a_twin(&self, name: &str) -> bool {
        !name.is_ascii() || (self.mangles && name.starts_with("__") && !name.ends_with("__"))
    }
}

/// Whether `test` holds for `node` or a node below it.
fn any(node: Node<'_>, test: &mut impl FnMut(Node<'_>) -> bool) -> bool {
    test(node) || named(node).into_iter().any(|child| any(child, test))
}

fn named<'t>(node: Node<'t>) -> Vec<Node<'t>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor).collect()
}
