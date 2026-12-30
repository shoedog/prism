//! Go: which stores into a container, `C[k] = v`, and which reads of `C` the contribution lane may
//! join (#1259). Admission is local to one owner.
//!
//! The graph keeps one node per line and path of a Go name, so a store or a read that shares its
//! line with another one of the same name would hand its flow to the wrong occurrence. A name that
//! a function literal mentions, or whose address is taken, can be replaced where this lane does
//! not see it.
//!
//! Walks can feed a definition from every read on its line. Refuse an assignment with several RHS
//! expressions, a name that only another target brings in (`m[k], n[s] = f()`), and any other name
//! on its line outside the assignment, except that of a called function (`m[k] = v; f(m)`). One call
//! returning several values still supplies one RHS expression. Map keys contribute on purpose. Slice and
//! array indices contribute too, even though they are not contents, and the edge is always uncertain.
use super::go_aggregate::{Facts, Occurrence};
use super::DefSite;
use crate::access_path::{AccessPath, ARRAY_FIELD};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use tree_sitter::Node;

/// Builtins that do not hand on the elements of their argument. Only the spelling counts.
const NO_READ: [&str; 4] = ["len", "cap", "delete", "clear"];

/// The stores and reads that may be joined.
pub(super) struct Elements {
    /// Path and start byte of a store.
    pub stores: BTreeSet<(AccessPath, usize)>,
    /// Start byte of a read, and whether a store into the same container shares its line.
    reads: BTreeMap<usize, bool>,
}

impl Elements {
    pub fn reads(&self, read: &Occurrence) -> bool {
        read.is_plain() && self.reads.contains_key(&read.start)
    }

    /// A read that shares its line with a store sees no other store but that one.
    pub fn joins(&self, store: &DefSite, read: &Occurrence) -> bool {
        store.line == read.line || !self.reads[&read.start]
    }
}

/// The path of a store into an element of a plain name: `C.[]` for `C[k]`.
pub(super) fn target(parsed: &ParsedFile, node: Node<'_>) -> Option<AccessPath> {
    let operand = (node.kind() == "index_expression")
        .then(|| node.child_by_field_name("operand"))
        .flatten()
        .filter(|operand| operand.kind() == "identifier")?;
    let name = parsed.node_text(&operand).to_owned();
    Some(AccessPath::with_fields(name, vec![ARRAY_FIELD.to_owned()]))
}

pub(super) fn admit(
    parsed: &ParsedFile,
    owner: Node<'_>,
    defs: &[DefSite],
    facts: &Facts,
) -> Option<Elements> {
    let recorded = |d: &&DefSite| {
        !d.alias_derived && facts.elements.contains_key(&(d.path.clone(), d.start_byte))
    };
    let mut names = Names::default();
    for store in defs.iter().filter(recorded) {
        let read = facts
            .reads
            .iter()
            .any(|r| r.is_plain() && r.path.is_simple() && r.path.base == store.path.base);
        if read {
            names.seen.insert(store.path.base.as_str(), BTreeMap::new());
        }
    }
    if names.seen.is_empty() || is_generated(parsed) {
        return None;
    }
    names.visit(parsed, owner, false);
    let alone = |d: &DefSite| {
        let same = |o: &&DefSite| o.line == d.line && o.path == d.path;
        defs.iter().filter(same).count() == 1
    };
    let stores: BTreeSet<_> = defs
        .iter()
        .filter(recorded)
        .filter(|d| !names.refused.contains(d.path.base.as_str()))
        .filter(|d| {
            let Some(statement) = names.stores.get(&d.start_byte) else {
                return false;
            };
            alone(d)
                && names.words[&d.line]
                    .iter()
                    .all(|(start, word)| *word == d.path.base || statement.contains(start))
        })
        .map(|d| (d.path.clone(), d.start_byte))
        .collect();
    let reads: BTreeMap<_, _> = facts
        .reads
        .iter()
        .filter(|r| r.is_plain() && r.path.is_simple() && !names.unread.contains(&r.start))
        .filter_map(|r| {
            let lines = names.seen.get(r.path.base.as_str())?;
            match lines.get(&r.line)? {
                (1, stores @ (0 | 1)) => Some((r.start, *stores == 1)),
                _ => None,
            }
        })
        .collect();
    (!stores.is_empty() && !reads.is_empty()).then_some(Elements { stores, reads })
}

/// What the owner's text says about the names of the containers.
#[derive(Default)]
struct Names<'a> {
    /// Per name and line: the occurrences, and apart from them the operands of stores.
    seen: BTreeMap<&'a str, BTreeMap<usize, (usize, usize)>>,
    refused: BTreeSet<&'a str>,
    /// Per line: the start and the text of every name but that of a called function.
    words: BTreeMap<usize, Vec<(usize, &'a str)>>,
    /// Target start byte to assignment span for a store with one RHS expression and no write to `C`.
    stores: BTreeMap<usize, Range<usize>>,
    /// Start bytes of arguments of `NO_READ`.
    unread: BTreeSet<usize>,
}

impl<'a> Names<'a> {
    fn visit(&mut self, parsed: &'a ParsedFile, node: Node<'_>, in_literal: bool) {
        if node.kind() == "identifier" {
            self.occurrence(parsed, node, in_literal);
            return;
        }
        let in_literal = in_literal || node.kind() == "func_literal";
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            self.visit(parsed, child, in_literal);
        }
    }

    fn occurrence(&mut self, parsed: &'a ParsedFile, name: Node<'_>, in_literal: bool) {
        let text = parsed.node_text(&name);
        let line = name.start_position().row + 1;
        let called = name.parent().is_some_and(|up| {
            up.kind() == "call_expression" && up.child_by_field_name("function") == Some(name)
        });
        if text != "_" && !called {
            let words = self.words.entry(line).or_default();
            words.push((name.start_byte(), text));
        }
        let Some((&text, _)) = self.seen.get_key_value(text) else {
            return;
        };
        let mut outer = name;
        while let Some(up) = outer.parent() {
            if up.kind() != "parenthesized_expression" {
                break;
            }
            outer = up;
        }
        let Some(parent) = outer.parent() else {
            return;
        };
        let address = parent.kind() == "unary_expression"
            && parent
                .child_by_field_name("operator")
                .is_some_and(|op| op.kind() == "&");
        if in_literal || address {
            self.refused.insert(text);
        }
        let lines = self.seen.get_mut(text).expect("the name is known");
        let (others, stores) = lines.entry(line).or_default();
        if let Some(statement) = store_statement(parsed, name, parent) {
            *stores += 1;
            let told_apart = statement.child_by_field_name("right").is_some_and(|right| {
                let mut cursor = right.walk();
                let values = right
                    .named_children(&mut cursor)
                    .filter(|child| !child.is_extra());
                values.take(2).count() == 1 && siblings_add_nothing(parsed, parent, right)
            });
            if told_apart {
                self.stores
                    .insert(parent.start_byte(), statement.byte_range());
            }
            return;
        }
        *others += 1;
        // `len(*a)` reads no element either.
        let mut arguments = parent;
        while ["unary_expression", "parenthesized_expression"].contains(&arguments.kind()) {
            match arguments.parent() {
                Some(up) => arguments = up,
                None => break,
            }
        }
        let discarded = arguments.kind() == "argument_list"
            && arguments
                .parent()
                .and_then(|call| call.child_by_field_name("function"))
                .is_some_and(|f| NO_READ.contains(&parsed.node_text(&unparenthesized(f))));
        if discarded {
            self.unread.insert(name.start_byte());
        }
    }
}

/// The assignment to `name[k]`, provided no other target of the statement writes `name`.
fn store_statement<'tree>(
    parsed: &ParsedFile,
    name: Node<'tree>,
    index: Node<'tree>,
) -> Option<Node<'tree>> {
    let is_operand = index.kind() == "index_expression"
        && index
            .child_by_field_name("operand")
            .is_some_and(|operand| operand.id() == name.id());
    let targets = index.parent().filter(|_| is_operand)?;
    let statement = targets.parent().filter(|statement| {
        statement.kind() == "assignment_statement"
            && statement
                .child_by_field_name("left")
                .is_some_and(|left| left.id() == targets.id())
    })?;
    let mut cursor = targets.walk();
    let replaced = targets.named_children(&mut cursor).any(|target| {
        let mut target = unparenthesized(target);
        if target.kind() == "unary_expression"
            && target
                .child_by_field_name("operator")
                .is_some_and(|op| op.kind() == "*")
        {
            if let Some(operand) = target.child_by_field_name("operand") {
                target = unparenthesized(operand);
            }
        }
        target.kind() == "identifier" && parsed.node_text(&target) == parsed.node_text(&name)
    });
    (!replaced).then_some(statement)
}

/// Whether the other targets of the assignment to `store` add no value to its line. The `s` of
/// `m[k], n[s] = f()` is evaluated for `n` alone. A target `b[i]` is fine if `store` or an argument
/// of the call reads the same names, as in `a[i], b[i] = f(a[i], b[i])`. Only an operand that is
/// itself `x` or `x[i]` counts: it is always evaluated, and in the scope of the targets.
fn siblings_add_nothing(parsed: &ParsedFile, store: Node<'_>, right: Node<'_>) -> bool {
    let (Some(targets), Some(value)) = (store.parent(), right.named_child(0)) else {
        return false;
    };
    let value = unparenthesized(value);
    let arguments = value
        .child_by_field_name("arguments")
        .filter(|_| value.kind() == "call_expression");
    let mut cursor = right.walk();
    let mut read = plain_names(parsed, store).unwrap_or_default();
    read.extend(plain_names(parsed, value).unwrap_or_default());
    for argument in arguments
        .into_iter()
        .flat_map(|list| list.named_children(&mut cursor).collect::<Vec<_>>())
    {
        read.extend(plain_names(parsed, unparenthesized(argument)).unwrap_or_default());
    }
    let mut cursor = targets.walk();
    let fine = targets
        .named_children(&mut cursor)
        .filter(|target| target.id() != store.id() && !target.is_extra())
        .map(unparenthesized)
        .all(|target| {
            target.kind() == "identifier"
                || plain_names(parsed, target).is_some_and(|names| names.is_subset(&read))
        });
    fine
}

/// The names of `x` or `x[i]`; nothing for any other expression.
fn plain_names<'a>(parsed: &'a ParsedFile, node: Node<'_>) -> Option<BTreeSet<&'a str>> {
    let name = |node: Node<'_>| {
        (node.kind() == "identifier").then(|| BTreeSet::from([parsed.node_text(&node)]))
    };
    if node.kind() != "index_expression" {
        return name(node);
    }
    let mut names = name(node.child_by_field_name("operand")?)?;
    names.append(&mut name(node.child_by_field_name("index")?)?);
    Some(names)
}

fn unparenthesized(mut node: Node<'_>) -> Node<'_> {
    while node.kind() == "parenthesized_expression" {
        let mut cursor = node.walk();
        let Some(inner) = node
            .named_children(&mut cursor)
            .find(|n| n.kind() != "comment")
        else {
            break;
        };
        node = inner;
    }
    node
}

/// A line of a comment before the package clause says so, as `go/ast.IsGenerated` reads it.
fn is_generated(parsed: &ParsedFile) -> bool {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    let found = root
        .named_children(&mut cursor)
        .take_while(|node| node.kind() != "package_clause")
        .filter(|node| node.kind() == "comment")
        .any(|node| {
            let text = parsed.node_text(&node).replace('\r', "");
            text.split('\n').any(|line| {
                line.strip_prefix("// Code generated ")
                    .is_some_and(|rest| rest.ends_with(" DO NOT EDIT."))
            })
        });
    found
}
