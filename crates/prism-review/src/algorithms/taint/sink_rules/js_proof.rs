//! JS-family operand binder and local identity proof (rule identity S2-JS, Part 1).
//!
//! Input contract: valid JavaScript, TypeScript or TSX in a default build, from a file the
//! taint admission loop visits. The adapter proves that a read is, by lexical declaration, the
//! very binding an incoming edge leaves, and that the edge's value was stored once, before the
//! read, with no other write or exposure in the callable. It makes no claim about whether the
//! operation runs, about heap contents behind the slot or about what the sink does.
//!
//! Part 1 models one origin and one read shape: a plain identifier formal, or an initialised
//! plain declarator in a statement list, read as the whole operand of an argument or assigned
//! value, in the same callable. Every other construct fails closed with a typed refusal
//! (`bindings::DYNAMIC`, `bindings::WRITE_POSITIONS` and `bindings::READ_POSITIONS` are the
//! closed tables); later parts turn refusals into proofs one family at a time.

mod bindings;
#[cfg(test)]
pub(super) use bindings::{
    field_of, FormalShape, ANCHOR_POSITIONS, DECLARATOR_DEF_POSITIONS, FORMAL_DEF_POSITIONS,
};
mod order;

use super::certificate::{self, Reason};
use super::evidence::{
    Bound, Detector, InlineVisit, Occurrence, PathProof, PathRoute, Provenance, Role,
};
use super::FindingKey;
use prism::access_path::AccessPath;
use prism::ast::ParsedFile;
use prism::data_flow::{FlowEdge, FlowPath, VarAccessKind};
use std::iter::successors;
use tree_sitter::Node;

/// What `prove` resolved: the declaration token, the proved read and the identifier the edge's
/// destination names (as bytes), tied to the parse, owner text and edge it was minted from. Only
/// this module mints one, so the receipt can require it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct StableWitness {
    declaration: (usize, usize),
    reached: (usize, usize),
    destination: (usize, usize),
    parse: Fingerprint,
}

/// The parse and edge a witness belongs to: tree identity, the owner's byte range and a hash of
/// its text, the edge's endpoint lines and a hash of its file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fingerprint {
    tree: usize,
    owner: (usize, usize),
    owner_text: u64,
    lines: (usize, usize),
    file: u64,
}

fn hash_of(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

impl Fingerprint {
    fn of(parsed: &ParsedFile, owner: Node<'_>, edge: &FlowEdge) -> Self {
        Self {
            tree: owner.into_raw().tree as usize,
            owner: (owner.start_byte(), owner.end_byte()),
            owner_text: hash_of(parsed.node_text(&owner)),
            lines: (edge.from.line, edge.to.line),
            file: hash_of(&edge.to.file),
        }
    }
}

impl StableWitness {
    fn mint(
        parsed: &ParsedFile,
        owner: Node<'_>,
        edge: &FlowEdge,
        declaration: Node<'_>,
        reached: Node<'_>,
        destination: Node<'_>,
    ) -> Self {
        let span = |node: Node<'_>| (node.start_byte(), node.end_byte());
        Self {
            declaration: span(declaration),
            reached: span(reached),
            destination: span(destination),
            parse: Fingerprint::of(parsed, owner, edge),
        }
    }

    /// Test seam: a witness for arbitrary ranges of a given parse, owner and edge, to build
    /// verifier-level negatives.
    #[cfg(test)]
    pub(super) fn for_test(
        parsed: &ParsedFile,
        owner: Node<'_>,
        edge: &FlowEdge,
        declaration: (usize, usize),
        reached: (usize, usize),
        destination: (usize, usize),
    ) -> Self {
        Self {
            declaration,
            reached,
            destination,
            parse: Fingerprint::of(parsed, owner, edge),
        }
    }

    /// Whether the witness was minted from this parse, owner text and edge.
    pub(super) fn binds(&self, parsed: &ParsedFile, owner: Node<'_>, edge: &FlowEdge) -> bool {
        self.parse == Fingerprint::of(parsed, owner, edge)
    }

    pub(super) fn declaration(&self) -> (usize, usize) {
        self.declaration
    }

    pub(super) fn reached(&self) -> (usize, usize) {
        self.reached
    }

    pub(super) fn destination(&self) -> (usize, usize) {
        self.destination
    }
}

pub(super) enum Input<'a, 'p> {
    Edge {
        path: &'p FlowPath,
        edge_index: usize,
    },
    Inline {
        /// Read by the inline YAML route (Part 4).
        #[allow(dead_code)]
        visit: InlineVisit<'a>,
    },
}

/// Eligibility facts the caller computed from the old detector's own guards.
#[derive(Clone, Copy, Default)]
pub(super) struct SiteGuards {
    /// The legacy framework-source flat veto applies to this site.
    pub(super) framework_source_flat: bool,
    /// The call/path guard or a flat safe range cleanses this site.
    pub(super) cleansed_or_safe: bool,
}

/// Why no proof was issued. Appendix F's coarse reasons are `census_reason`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ProofRefusal {
    /// The certificate refused the operation, callee or operand grammar.
    Certificate(Reason),
    FrameworkSourceFlat,
    /// The role names a slot the call does not have, or one at or after a spread.
    WrongSlot,
    UnsupportedRole,
    OperandNotIdentifier,
    InlineRoute,
    ParseRecovery,
    ForeignParse,
    EdgeMismatch,
    KeyLine,
    NoSourceToken,
    UnsupportedOrigin,
    AmbiguousDeclaration,
    WrongOwner,
    BeforeInitialization,
    OutOfScope,
    Written,
    DynamicScope,
    MappedArguments,
    EscapedIdentifier,
    UnclassifiedOccurrence,
    EnumScope,
    DeferredRegion,
    LoopCarried,
    NamespaceScope,
    ErasedContext,
    CleansedOrSafe,
}

#[cfg(test)]
impl ProofRefusal {
    pub(super) fn census_reason(self) -> super::census::Refusal {
        use super::census::Refusal;
        match self {
            Self::FrameworkSourceFlat => Refusal::FrameworkSourceFlat,
            Self::WrongSlot
            | Self::Certificate(
                Reason::SlotMismatch | Reason::OperandSpread | Reason::RoleNotBound,
            ) => Refusal::WrongSlot,
            Self::ForeignParse
            | Self::EdgeMismatch
            | Self::KeyLine
            | Self::NoSourceToken
            | Self::UnsupportedOrigin
            | Self::AmbiguousDeclaration
            | Self::WrongOwner
            | Self::BeforeInitialization
            | Self::OutOfScope
            | Self::Written
            | Self::DynamicScope
            | Self::MappedArguments
            | Self::EscapedIdentifier
            | Self::UnclassifiedOccurrence
            | Self::EnumScope
            | Self::DeferredRegion
            | Self::LoopCarried
            | Self::NamespaceScope
            | Self::ErasedContext => Refusal::UnresolvedBinding,
            Self::CleansedOrSafe => Refusal::CleansedOrSafe,
            Self::Certificate(_)
            | Self::UnsupportedRole
            | Self::OperandNotIdentifier
            | Self::InlineRoute
            | Self::ParseRecovery => Refusal::UnmodeledRole,
        }
    }
}

fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    successors(Some(node), Node::parent)
}

fn same_tree(root: Node<'_>, node: Node<'_>) -> bool {
    node.into_raw().tree == root.into_raw().tree
}

fn line(node: Node<'_>) -> usize {
    node.start_position().row + 1
}

/// The innermost callable that holds `node` (the node itself counts), else the program.
fn callable_owner<'a>(parsed: &'a ParsedFile, node: Node<'a>) -> Node<'a> {
    let boundaries = parsed.language.callable_boundary_node_types();
    ancestors(node)
        .find(|candidate| boundaries.contains(&candidate.kind()))
        .unwrap_or_else(|| parsed.tree.root_node())
}

/// The semantic argument slots of a call, comments skipped. A spread has unknown width, so no
/// positional claim reaches a slot at or after it.
fn argument_slot<'a>(operation: Node<'a>, slot: usize) -> Result<Node<'a>, ProofRefusal> {
    let arguments = operation
        .child_by_field_name("arguments")
        .ok_or(ProofRefusal::Certificate(Reason::OpArgumentsUnlisted))?;
    let mut cursor = arguments.walk();
    let slots: Vec<_> = arguments
        .named_children(&mut cursor)
        .filter(|child| !child.kind().ends_with("comment"))
        .collect();
    let reach = slots.get(..=slot).ok_or(ProofRefusal::WrongSlot)?;
    if reach.iter().any(|child| child.kind() == "spread_element") {
        return Err(ProofRefusal::WrongSlot);
    }
    Ok(slots[slot])
}

/// Derive the operand from the operation and role and let the certificate vet all five fields.
pub(super) fn bind<'a>(
    parsed: &'a ParsedFile,
    operation: Node<'a>,
    target: Node<'a>,
    role: Role<'a>,
    detector: Detector<'a>,
) -> Result<Bound<'a>, ProofRefusal> {
    if !parsed.language.is_js_family() {
        return Err(ProofRefusal::UnsupportedRole);
    }
    let operand = match role {
        Role::Argument(slot) => argument_slot(operation, slot)?,
        Role::AssignmentValue => operation
            .child_by_field_name("right")
            .filter(|_| operation.kind() == "assignment_expression")
            .ok_or(ProofRefusal::Certificate(Reason::OpKindUnlisted))?,
        _ => return Err(ProofRefusal::UnsupportedRole),
    };
    certificate::certify(parsed, operation, target, operand, role)
        .map_err(|(_, reason)| ProofRefusal::Certificate(reason))?;
    Ok(Bound::from_binder(
        operation, target, operand, role, detector,
    ))
}

/// The identifier an edge's destination names (see `bindings::destination`), for the receipt.
pub(super) fn destination<'a>(
    parsed: &'a ParsedFile,
    to: &prism::data_flow::VarLocation,
) -> Option<Node<'a>> {
    bindings::destination(parsed, to).ok()
}

/// Prove that `read`, the whole operand of `site`, reads the binding the edge leaves.
pub(super) fn prove<'a, 'p>(
    parsed: &'a ParsedFile,
    key: FindingKey<'a>,
    site: Bound<'a>,
    read: Node<'a>,
    input: Input<'a, 'p>,
    guards: &SiteGuards,
) -> Result<Occurrence<'a, 'p>, ProofRefusal> {
    if guards.framework_source_flat {
        return Err(ProofRefusal::FrameworkSourceFlat);
    }
    let Input::Edge { path, edge_index } = input else {
        return Err(ProofRefusal::InlineRoute);
    };
    let root = parsed.tree.root_node();
    let nodes = [site.operation(), site.target(), site.operand(), read];
    if key.0 != parsed.path || !nodes.into_iter().all(|node| same_tree(root, node)) {
        return Err(ProofRefusal::ForeignParse);
    }
    let derived = bind(
        parsed,
        site.operation(),
        site.target(),
        site.role(),
        site.detector(),
    )?;
    if derived.operand() != site.operand() || derived.operand().range() != site.operand().range() {
        return Err(ProofRefusal::WrongSlot);
    }
    if site.operand() != read || read.kind() != "identifier" {
        let inside = ancestors(read).any(|node| node == site.operand());
        return Err(if inside || read.kind() != "identifier" {
            ProofRefusal::OperandNotIdentifier
        } else {
            ProofRefusal::WrongSlot
        });
    }
    if certificate::erased_context(parsed, read) {
        return Err(ProofRefusal::ErasedContext);
    }
    let owner = callable_owner(parsed, site.operation());
    if callable_owner(parsed, read) != owner {
        return Err(ProofRefusal::WrongOwner);
    }
    if key.1 != line(read) {
        return Err(ProofRefusal::KeyLine);
    }
    let uses_arguments = bindings::screen(parsed, owner)?;

    let edge = path
        .edges
        .get(edge_index)
        .ok_or(ProofRefusal::EdgeMismatch)?;
    let name = parsed.node_text(&read);
    let simple = AccessPath::simple(name);
    let owner_line = (owner != root).then(|| line(owner));
    if edge.from.file != key.0
        || edge.to.file != key.0
        || edge.from.kind != VarAccessKind::Def
        || edge.to.kind != VarAccessKind::Use
        || edge.from.path != simple
        || edge.to.path != simple
        || edge.to.line != key.1
        || owner_line.is_some_and(|line| edge.to.function_start_line != line)
    {
        return Err(ProofRefusal::EdgeMismatch);
    }
    let token = bindings::source_token(parsed, &edge.from)?;
    if callable_owner(parsed, token) != owner {
        return Err(ProofRefusal::WrongOwner);
    }
    if owner_line.is_some_and(|line| edge.from.function_start_line != line) {
        return Err(ProofRefusal::EdgeMismatch);
    }
    let destination = bindings::destination(parsed, &edge.to)?;
    if parsed.node_text(&destination) != name {
        return Err(ProofRefusal::EdgeMismatch);
    }
    if callable_owner(parsed, destination) != owner {
        return Err(ProofRefusal::WrongOwner);
    }

    let inventory = bindings::inventory(parsed, owner, name, uses_arguments)?;
    let origin = bindings::origin(&inventory, token)?;
    bindings::agree_with_census(parsed, owner, name, token)?;
    order::stable_local(&inventory, &origin, read, true)?;
    order::stable_local(&inventory, &origin, destination, false)?;
    if guards.cleansed_or_safe {
        return Err(ProofRefusal::CleansedOrSafe);
    }
    let provenance = Provenance::Path {
        path,
        edge_index,
        route: PathRoute::Destination,
        proof: PathProof::JsStableLocal(StableWitness::mint(
            parsed,
            owner,
            edge,
            token,
            read,
            destination,
        )),
    };
    Ok(Occurrence::from_adapter(
        parsed, key, owner, site, read, provenance,
    ))
}
