//! The stores and reads of a certified JS/TS/TSX owner, on the nodes of its graph, and the pairs of a bare
//! name that the graph may label (Refs #1092, slice J1a).
//!
//! A STORE is a formal, a declarator with a value, a `let` without one (it stores `undefined`; `var x;`
//! stores nothing), a name in a pattern, and the target of `=`, `+=`, `++` and the like, which read first. A
//! store is SURE unless it may be skipped: between its name and its node it stands on the right of `&&`,
//! `||` or `??`, in an arm of `?:`, in the default of a pattern element, on the right of or as the target of
//! `&&=`, `||=`, `??=`, or in an argument or index behind a `?.` of the same chain (parentheses end a chain;
//! the receiver is always evaluated). A READ belongs to the node that evaluates it.
//!
//! A pair (store, line of the read) is admitted when it fails none of [`Failed`]'s conditions; they are
//! asked in the order the variants are listed. The binding of an occurrence is the scope that
//! `js_ts_binding_walk` finds for it, so a shadowing name is another binding.
use crate::ast::ParsedFile;
use crate::cfg::js_owner::JsGraph;
use scan::Scan;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod scan;

/// Why a pair keeps the label it has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failed {
    /// An end is a field or an index.
    Path,
    /// The two ends have different names.
    OtherName,
    /// No store or formal of this function's own code starts at the definition's byte.
    NoStore,
    /// The line does not read the name in the function's body.
    NoRead,
    /// The name is no binding of this function (a global, a closure variable): any call may write it.
    NotLocal,
    /// The binding lookup does not decide the store's binding.
    UnresolvedBinding,
    /// A read of the name on the line has another declaration.
    OtherBinding,
    /// A read of the name on the line is in a nested function or class member.
    NestedRead,
    /// A nested function or class member writes the binding.
    NestedStore,
    /// A function declared in a block shares the name.
    AnnexB,
    /// The name is a function, class, enum or import, or only a type declares it.
    BindingKind,
    /// A store stands before the `let`, or the name is used in another `case` than its `let`.
    BeforeInitialization,
    DeclaredTwice,
    ConstWritten,
    /// The name is bound twice in the formals.
    ParameterScope,
    /// A formal that is stored again, in a function that names `arguments`.
    Arguments,
    /// A node stores the name twice, or a store may be skipped. A logical assignment that is the whole
    /// statement, and the statement's only store of the name, is admitted: it does not kill.
    ExpressionStore,
    /// A read stands behind a store of the name in its own node.
    ReadAfterStore,
    /// The read's line is above the definition's.
    ReadAbove,
    /// Two reads on the line get different labels (asked by the solver).
    ReadsDisagree,
}

impl Failed {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Failed::Path => "path",
            Failed::OtherName => "other_name",
            Failed::NoStore => "no_store",
            Failed::NoRead => "no_read",
            Failed::NotLocal => "not_local",
            Failed::UnresolvedBinding => "unresolved_binding",
            Failed::OtherBinding => "other_binding",
            Failed::NestedRead => "nested_read",
            Failed::NestedStore => "nested_store",
            Failed::AnnexB => "annex_b",
            Failed::BindingKind => "binding_kind",
            Failed::BeforeInitialization => "before_initialization",
            Failed::DeclaredTwice => "declared_twice",
            Failed::ConstWritten => "const_written",
            Failed::ParameterScope => "parameter_scope",
            Failed::Arguments => "arguments",
            Failed::ExpressionStore => "expression_store",
            Failed::ReadAfterStore => "read_after_store",
            Failed::ReadAbove => "read_above",
            Failed::ReadsDisagree => "reads_disagree",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Store {
    pub(crate) byte: usize,
    pub(crate) line: usize,
    /// The node that runs it; [`ENTRY`] for a formal.
    pub(crate) node: usize,
    /// It runs whenever its node does, so it kills.
    pub(crate) sure: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Binding {
    /// A binding of this owner, by number.
    Local(usize),
    Outer,
    Unresolved,
}

/// A store in the owner's own code.
pub(crate) struct Own {
    pub(crate) name: String,
    pub(crate) store: Store,
    pub(crate) binding: Binding,
    /// The store of a logical assignment that is the whole statement.
    logical: bool,
}

struct Read {
    /// The node that evaluates it; `None` in a nested function or class member.
    node: Option<usize>,
    binding: Binding,
    /// A store of the binding ran before it in its node.
    behind: bool,
}

/// An admitted pair: the index of its store in [`JsNames::stores`] and the nodes that read on the line.
#[derive(Debug)]
pub(crate) struct Pair {
    pub(crate) def: usize,
    pub(crate) reads: Vec<usize>,
    /// This line also reads the formal before the body runs.
    pub(crate) reads_formal: bool,
}

pub(crate) struct JsNames {
    stores: Vec<Own>,
    /// Reads of the body, by name and line.
    reads: BTreeMap<(String, usize), Vec<Read>>,
    formal_reads: BTreeSet<(usize, usize)>,
    /// Per binding, the first condition that refuses every pair of it.
    refused: Vec<Option<Failed>>,
}

impl JsNames {
    pub(crate) fn of(
        parsed: &ParsedFile,
        owner: Node<'_>,
        graph: &JsGraph,
    ) -> Result<Self, &'static str> {
        let mut scan = Scan::new(parsed, owner, graph);
        scan.run()?;
        let refused = (0..scan.bindings.len())
            .map(|binding| scan.condition(binding))
            .collect();
        Ok(JsNames {
            stores: scan.stores,
            reads: scan.reads,
            formal_reads: scan.formal_reads,
            refused,
        })
    }

    /// The stores of the owner's own code.
    pub(crate) fn stores(&self) -> &[Own] {
        &self.stores
    }

    /// The pair of the store of `name` at `def_byte` and the reads of `name` on `use_line`.
    pub(crate) fn pair(
        &self,
        name: &str,
        def_byte: usize,
        use_line: usize,
    ) -> Result<Pair, Failed> {
        let def = self
            .stores
            .iter()
            .position(|own| own.store.byte == def_byte && own.name == name)
            .ok_or(Failed::NoStore)?;
        let reads = self
            .reads
            .get(&(name.to_owned(), use_line))
            .ok_or(Failed::NoRead)?;
        let own = &self.stores[def];
        let binding = match own.binding {
            Binding::Local(binding) => binding,
            Binding::Outer => return Err(Failed::NotLocal),
            Binding::Unresolved => return Err(Failed::UnresolvedBinding),
        };
        if reads.iter().any(|read| read.binding != own.binding) {
            return Err(Failed::OtherBinding);
        }
        let nodes: Option<BTreeSet<usize>> = reads.iter().map(|read| read.node).collect();
        let nodes = nodes.ok_or(Failed::NestedRead)?;
        if let Some(failed) = self.refused[binding] {
            return Err(failed);
        }
        if reads.iter().any(|read| read.behind) {
            return Err(Failed::ReadAfterStore);
        }
        if use_line < own.store.line {
            return Err(Failed::ReadAbove);
        }
        Ok(Pair {
            def,
            reads: nodes.into_iter().collect(),
            reads_formal: own.store.node == super::js_owner::ENTRY
                && self.formal_reads.contains(&(binding, use_line)),
        })
    }
}

impl Scan<'_, '_> {
    /// The first condition that refuses every pair of `binding`.
    fn condition(&mut self, binding: usize) -> Option<Failed> {
        let facts = &self.bindings[binding];
        let (name, scope) = (facts.name.clone(), facts.scope);
        let (declarations, annex_b) = self
            .parsed
            .js_ts_scope_lookup(scope, &name, &mut self.cache);
        let declarations = declarations.unwrap_or_default();
        let facts = &self.bindings[binding];
        let own = || facts.stores.iter().map(|&index| &self.stores[index]);
        let formals = self.owner.child_by_field_name("parameters");
        let parameter = self.owner.child_by_field_name("parameter");
        let is_formal = |d: &Node<'_>| Some(*d) == formals || Some(*d) == parameter;
        let mut nodes = BTreeSet::new();
        if self.unresolved_stores.contains(&name) {
            Some(Failed::UnresolvedBinding)
        } else if facts.nested_store {
            Some(Failed::NestedStore)
        } else if annex_b || self.block_functions.contains(&name) {
            Some(Failed::AnnexB)
        } else if declarations.is_empty()
            || !declarations
                .iter()
                .all(|d| is_formal(d) || d.kind() == "variable_declarator" && !is_ambient(*d))
        {
            Some(Failed::BindingKind)
        } else if before_initialization(scope, &declarations, own, &facts.uses) {
            Some(Failed::BeforeInitialization)
        } else if declarations.len() > 1 {
            Some(Failed::DeclaredTwice)
        } else if facts.stores.len() > 1
            && declarations.iter().any(|d| {
                let kind = d.parent().and_then(|p| p.child_by_field_name("kind"));
                kind.is_some_and(|k| self.parsed.node_text(&k) == "const")
            })
        {
            Some(Failed::ConstWritten)
        } else if scope == self.owner && self.formals.get(&name).is_some_and(|&n| n > 1) {
            Some(Failed::ParameterScope)
        } else if facts.stores.len() > 1
            && self.names_arguments
            && declarations.iter().any(is_formal)
        {
            Some(Failed::Arguments)
        } else if own().any(|own| !own.store.sure && !own.logical)
            || !own().all(|own| nodes.insert(own.store.node))
        {
            Some(Failed::ExpressionStore)
        } else {
            None
        }
    }
}

/// For a `let` or `const`: a store stands before it, or a `case` clause other than its own uses the name.
fn before_initialization<'a, I>(
    scope: Node<'_>,
    declarations: &[Node<'_>],
    own: impl Fn() -> I,
    uses: &[usize],
) -> bool
where
    I: Iterator<Item = &'a Own>,
{
    declarations.iter().any(|&declarator| {
        let lexical = declarator
            .parent()
            .is_some_and(|d| d.kind() == "lexical_declaration");
        if !lexical {
            return false;
        }
        if own().any(|own| own.store.byte < declarator.start_byte()) {
            return true;
        }
        let clause = std::iter::successors(Some(declarator), Node::parent)
            .find(|node| node.parent() == Some(scope));
        scope.kind() == "switch_body"
            && clause
                .is_some_and(|clause| uses.iter().any(|use_| !clause.byte_range().contains(use_)))
    })
}

fn is_ambient(node: Node<'_>) -> bool {
    std::iter::successors(Some(node), Node::parent).any(|n| n.kind() == "ambient_declaration")
}

#[cfg(test)]
#[path = "js_names_tests.rs"]
mod tests;
