//! The type of a Go local that is taken from a field, or is a copy of another local (#1257).
//!
//! The type of a local never changes, so `t.M()` after `t := s.t` calls what `s.t.M()` calls.
//! The value is read from the syntax tree before any older reader is asked: a name with up to two
//! fields, with or without one `&` or `*`, or a literal `T{..}`. The first name of a path is bound
//! where it stands, and every type name on the way means the same declaration in every build
//! (`settle_owner`). No pointer layers are counted: a written `T`, `*T` and `**T` name `T`.

use super::asserted_operand::unparenthesized;
use super::collection_receiver::{collection_path, list_items};
use super::import_sites::GoSiteBinding;
use super::method_result_receiver::written_owner;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use super::receiver_results::name_position;
use crate::ast::go::qualifier_scope::{binding_at, GoBindingKind};
use crate::ast::ParsedFile;
use crate::call_graph::CallGraph;
use crate::resolution::go::settled_owner::GoSettledOwner;
use tree_sitter::Node;

/// The declarations read for one call: the local of the call and every one behind it, the one
/// that gives the type included.
pub(super) const MAX_DECLARATIONS: usize = 4;

/// What the value of a `:=` or an untyped `var` is.
enum DeclaredValue<'t> {
    /// A name with up to two fields.
    Path(Node<'t>, Vec<String>),
    /// A literal of a named type, whose declaration writes that type.
    Literal,
}

impl CallGraph {
    /// The owner of the receiver of the call: a local with a declaration, or one or two written
    /// fields of one.
    pub(super) fn go_field_local_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
    ) -> Option<GoSettledOwner> {
        let parsed = ctx.parsed;
        let receiver = unparenthesized(ctx.receiver_expr)?;
        let (name, fields) = collection_path(parsed, receiver)?;
        let at = match facts.names.receiver_binding(ctx.caller_file, ctx.span()) {
            Some(GoSiteBinding::Local(kind, at))
                if matches!(kind.as_str(), "short_var" | "init_statement" | "var") =>
            {
                (*at)?
            }
            Some(_) => return None,
            // A parenthesized receiver has no stored binding.
            None if receiver != ctx.receiver_expr => {
                let binding = binding_at(parsed, parsed.node_text(&name), name.start_byte());
                matches!(
                    binding.kind,
                    GoBindingKind::ShortVar | GoBindingKind::InitStatement | GoBindingKind::Var
                )
                .then_some(())?;
                binding.decl?.start
            }
            None => return None,
        };
        let owner = self.go_value_owner(ctx, facts, var_local, at, MAX_DECLARATIONS)?;
        self.go_settled_fields(ctx, facts, owner, &fields)
    }

    /// The owner of the value of the local that the `:=` or untyped `var` at byte `at` declares,
    /// with `left` declarations still allowed, this one included.
    fn go_value_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
        at: usize,
        left: usize,
    ) -> Option<GoSettledOwner> {
        let left = left.checked_sub(1)?;
        match declared_value(ctx.parsed, at, var_local)? {
            // Only now: the written type of a value that is no literal can be a guess.
            DeclaredValue::Literal => self.go_written_settled_owner(ctx, facts, var_local, at),
            DeclaredValue::Path(base, fields) => {
                let owner = self.go_base_owner(ctx, facts, var_local, base, at, left)?;
                self.go_settled_fields(ctx, facts, owner, &fields)
            }
        }
    }

    /// The owner of the name `base`, read where it stands, with all declarations allowed.
    pub(super) fn go_name_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
        base: Node<'_>,
    ) -> Option<GoSettledOwner> {
        let from = base.start_byte();
        self.go_base_owner(ctx, facts, var_local, base, from, MAX_DECLARATIONS)
    }

    /// The owner of the first name of a path, bound at the byte where it stands, in the
    /// declaration at byte `from`. `left` is how many declarations may still be read: with one,
    /// a local is taken only from a literal or a written type.
    pub(super) fn go_base_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
        base: Node<'_>,
        from: usize,
        left: usize,
    ) -> Option<GoSettledOwner> {
        let parsed = ctx.parsed;
        let binding = binding_at(parsed, parsed.node_text(&base), base.start_byte());
        let at = binding.decl?.start;
        (at < from && left > 0).then_some(())?;
        match binding.kind {
            GoBindingKind::Receiver => {
                let owner = self.go_header_receiver_owner(ctx, base, facts)?;
                self.settle_owner(owner, ctx.caller_file, facts).ok()
            }
            GoBindingKind::Parameter
            | GoBindingKind::NamedResult
            | GoBindingKind::ClosureParameter
            | GoBindingKind::ClosureResult => {
                self.go_written_settled_owner(ctx, facts, var_local, at)
            }
            GoBindingKind::Var if has_written_type(parsed, at) => {
                self.go_written_settled_owner(ctx, facts, var_local, at)
            }
            GoBindingKind::Var | GoBindingKind::ShortVar | GoBindingKind::InitStatement => {
                self.go_value_owner(ctx, facts, var_local, at, left)
            }
            _ => None,
        }
    }

    /// The owner that the declaration at byte `at` writes.
    pub(super) fn go_written_settled_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
        at: usize,
    ) -> Option<GoSettledOwner> {
        let owner = written_owner(ctx, facts, at, var_local)?;
        self.settle_owner(owner, ctx.caller_file, facts).ok()
    }

    pub(super) fn go_settled_fields(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        owner: GoSettledOwner,
        fields: &[String],
    ) -> Option<GoSettledOwner> {
        fields.iter().try_fold(owner, |owner, field| {
            self.settled_field(ctx, facts, &owner, field).ok()
        })
    }
}

/// Whether the `var` whose name starts at byte `at` writes a type.
pub(super) fn has_written_type(parsed: &ParsedFile, at: usize) -> bool {
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at);
    name.and_then(|name| name.parent())
        .is_some_and(|spec| spec.child_by_field_name("type").is_some())
}

/// The value that the `:=` or untyped `var` gives the name that starts at byte `at`, by the
/// position of the name among as many values. `None` for every other value.
fn declared_value(parsed: &ParsedFile, at: usize, var_local: bool) -> Option<DeclaredValue<'_>> {
    let (position, arity, values) = declared_values(parsed, at, var_local)?;
    (values.len() == arity).then_some(())?;
    read_value(parsed, values[position], arity)
}

/// The position of the name that starts at byte `at` in its `:=` or untyped `var`, the number of
/// names there, and the values.
pub(super) fn declared_values(
    parsed: &ParsedFile,
    at: usize,
    var_local: bool,
) -> Option<(usize, usize, Vec<Node<'_>>)> {
    let name = parsed.tree.root_node().descendant_for_byte_range(at, at)?;
    let parent = name.parent()?;
    let (names, values) = match parent.kind() {
        "expression_list" => {
            let declaration = parent
                .parent()
                .filter(|node| node.kind() == "short_var_declaration")?;
            (declaration.child_by_field_name("left") == Some(parent)).then_some(())?;
            (
                list_items(parent),
                declaration.child_by_field_name("right")?,
            )
        }
        "var_spec" if var_local && parent.child_by_field_name("type").is_none() => {
            let mut cursor = parent.walk();
            let names = parent
                .children_by_field_name("name", &mut cursor)
                .filter(Node::is_named)
                .collect();
            (names, parent.child_by_field_name("value")?)
        }
        _ => return None,
    };
    let (position, arity) = name_position(names.into_iter(), name)?;
    Some((position, arity, list_items(values)))
}

/// `T{..}`, `q.T{..}` or `&T{..}`, without parentheses around it.
pub(super) fn is_named_literal(value: Node<'_>) -> bool {
    let literal = match operator(value) {
        Some("&") => value.child_by_field_name("operand"),
        _ => Some(value),
    };
    literal
        .filter(|literal| literal.kind() == "composite_literal")
        .and_then(|literal| literal.child_by_field_name("type"))
        .is_some_and(|ty| matches!(ty.kind(), "type_identifier" | "qualified_type"))
}

fn operator(node: Node<'_>) -> Option<&'static str> {
    (node.kind() == "unary_expression")
        .then(|| node.child_by_field_name("operator"))
        .flatten()
        .map(|operator| operator.kind())
}

/// A path without its parentheses, with or without one `&` or `*`; or `T{..}`, `q.T{..}` or
/// `&T{..}` without parentheses around it, in a declaration of one name.
fn read_value<'t>(parsed: &ParsedFile, value: Node<'t>, arity: usize) -> Option<DeclaredValue<'t>> {
    if is_named_literal(value) {
        return (arity == 1).then_some(DeclaredValue::Literal);
    }
    let mut path = unparenthesized(value)?;
    if matches!(operator(path), Some("&" | "*")) {
        path = unparenthesized(path.child_by_field_name("operand")?)?;
    }
    let (base, fields) = collection_path(parsed, path)?;
    Some(DeclaredValue::Path(base, fields))
}
