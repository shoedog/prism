//! The concrete type of a receiver whose value comes out of a written slice, array or map (#1257):
//! `s.ts[i].M()`, `t.M()` after `for _, t := range s.ts`, `t.f.M()` after `t, ok := m[k]`.
//!
//! The value is a path: a first name, then written fields and elements. A local is followed to the
//! path that gives it its value. At least one element must be on the way; a path of names and
//! fields alone belongs to the older readers. An element's type is read inside the type that
//! writes the collection, in the file that writes it, and every type name on the way means the
//! same declaration in every build (`settle_owner`). A type with a name of its own
//! (`type L []*T`) is not looked into for elements, and an interface is not answered here:
//! `collection_receiver` reads those. What comes out still has to pass `admit_new_receiver`.

use super::asserted_operand::unparenthesized;
use super::collection_receiver::{element_range, is_plain_name, range_value_collection};
use super::field_local::{declared_values, has_written_type, is_named_literal, MAX_DECLARATIONS};
use super::method_result_receiver::complete_package;
use super::receiver_declaration::typed;
use super::receiver_index::{
    screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts, GoReceiverPrereqOrigin,
};
use crate::ast::go::qualifier_scope::GoBindingKind;
use crate::call_graph::CallGraph;
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::settled_owner::GoSettledOwner;
use crate::resolution::{resolve_go_receiver_owner_identity, GoOwnerIdentity, ReceiverRecovery};
use tree_sitter::Node;

enum Step<'t> {
    Field(Node<'t>),
    Element,
}

enum Value {
    Owner(GoSettledOwner),
    Collection(Written),
}

/// A collection type as it is written.
struct Written {
    raw: String,
    file: String,
    /// The byte of the type in the caller's file, when a function writes it there.
    at: Option<usize>,
}

/// The reading of one receiver. A path has one way back, so the counts are for all of it.
struct Reader<'r, 'f> {
    graph: &'r CallGraph,
    ctx: &'r GoReceiverCtx<'r>,
    facts: &'r GoReceiverFacts<'f>,
    var_local: bool,
    /// The declarations that may still be read, the one that writes the type included.
    declarations: usize,
    elements: usize,
}

impl CallGraph {
    /// The concrete type of the receiver when its value comes out of an element.
    pub(super) fn go_element_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
    ) -> Option<GoSettledOwner> {
        let mut reader = Reader {
            graph: self,
            ctx,
            facts,
            var_local,
            declarations: MAX_DECLARATIONS,
            elements: 0,
        };
        let value = reader.path(ctx.receiver_expr, None)?;
        (reader.elements > 0).then_some(())?;
        let Value::Owner(owner) = value else {
            return None;
        };
        let concrete = matches!(
            facts.declaration_kinds.get(owner.owner())?.kind,
            GoDeclarationKind::Struct { .. }
                | GoDeclarationKind::DefinedNonInterface { .. }
                | GoDeclarationKind::AliasToConcrete { .. }
        );
        concrete.then_some(owner)
    }
}

impl<'r> Reader<'r, '_> {
    /// The value of the path `node`, then of the step `last`.
    fn path(&mut self, node: Node<'r>, last: Option<Step<'r>>) -> Option<Value> {
        let mut steps: Vec<_> = last.into_iter().collect();
        let mut at = unparenthesized(node)?;
        while at.kind() != "identifier" {
            let below = match at.kind() {
                "selector_expression" => {
                    let field = at.child_by_field_name("field")?;
                    steps.push(Step::Field(field));
                    at.child_by_field_name("operand")?
                }
                "index_expression" => {
                    steps.push(Step::Element);
                    at.child_by_field_name("operand")?
                }
                // `xs[1:]` has the elements of `xs`; a named string or slice keeps its type.
                "slice_expression" => at.child_by_field_name("operand")?,
                _ => return None,
            };
            at = unparenthesized(below)?;
        }
        let start = self.name(at)?;
        steps
            .into_iter()
            .rev()
            .try_fold(start, |value, step| match (step, value) {
                (Step::Field(name), Value::Owner(owner)) => self.field(owner, name),
                (Step::Element, Value::Collection(written)) => self.element(written),
                _ => None,
            })
    }

    /// The value of the name `base`, bound where it stands.
    fn name(&mut self, base: Node<'r>) -> Option<Value> {
        let binding = self.ctx.binding_of(base);
        let at = binding.decl?.start;
        self.declarations = self.declarations.checked_sub(1)?;
        match binding.kind {
            GoBindingKind::Receiver => {
                let owner = self
                    .graph
                    .go_header_receiver_owner(self.ctx, base, self.facts)?;
                self.settled(owner)
            }
            GoBindingKind::Parameter
            | GoBindingKind::NamedResult
            | GoBindingKind::ClosureParameter
            | GoBindingKind::ClosureResult => self.declared_type(at),
            GoBindingKind::Var if has_written_type(self.ctx.parsed, at) => self.declared_type(at),
            GoBindingKind::Var | GoBindingKind::ShortVar | GoBindingKind::InitStatement => {
                self.initializer(at)
            }
            GoBindingKind::Range => {
                let collection = range_value_collection(self.ctx.parsed, at)?;
                self.path(collection, Some(Step::Element))
            }
            _ => None,
        }
    }

    /// The type that the parameter, the result or the `var` at byte `at` writes.
    fn declared_type(&self, at: usize) -> Option<Value> {
        let root = self.ctx.parsed.tree.root_node();
        let declaration = root.descendant_for_byte_range(at, at)?.parent()?;
        let ty = declaration.child_by_field_name("type");
        let written = match declaration.kind() {
            "variadic_parameter_declaration" => self.local_collection("[]", ty?),
            "var_spec" if !self.var_local => return None,
            "parameter_declaration" | "var_spec" => self.local_collection("", ty?),
            _ => None,
        };
        written.or_else(|| self.declared_owner(at))
    }

    /// The named type of the declaration at byte `at`, as the older readers take it.
    fn declared_owner(&self, at: usize) -> Option<Value> {
        self.graph
            .go_written_settled_owner(self.ctx, self.facts, self.var_local, at)
            .map(Value::Owner)
    }

    /// The value that the `:=` or untyped `var` gives the name at byte `at`.
    fn initializer(&mut self, at: usize) -> Option<Value> {
        let parsed = self.ctx.parsed;
        let (position, arity, values) = declared_values(parsed, at, self.var_local)?;
        if let ([value], 2, 0) = (&values[..], arity, position) {
            // `v, ok := m[k]`: only a map gives two values.
            let value = unparenthesized(*value)?;
            (value.kind() == "index_expression").then_some(())?;
            return self.path(value, None);
        }
        (values.len() == arity).then_some(())?;
        let value = values[position];
        if is_named_literal(value) {
            return self.declared_owner(at);
        }
        let mut value = unparenthesized(value)?;
        match value.kind() {
            "composite_literal" => {
                return self.local_collection("", value.child_by_field_name("type")?)
            }
            // No other function named `make` takes a type.
            "call_expression" => {
                let function = value.child_by_field_name("function")?;
                (parsed.node_text(&function) == "make").then_some(())?;
                let ty = value.child_by_field_name("arguments")?.named_child(0)?;
                return self.local_collection("", ty);
            }
            "unary_expression" => {
                let operator = value.child_by_field_name("operator")?;
                matches!(operator.kind(), "&" | "*").then_some(())?;
                value = value.child_by_field_name("operand")?;
            }
            _ => {}
        }
        self.path(value, None)
    }

    /// The collection type `ty` that the caller's function writes, `prefix` before it.
    fn local_collection(&self, prefix: &str, ty: Node<'_>) -> Option<Value> {
        let text = self.ctx.parsed.node_text(&ty).replacen("[...]", "[]", 1);
        let raw = format!("{prefix}{text}");
        element_range(self.facts, &raw)?;
        Some(Value::Collection(Written {
            raw,
            file: self.ctx.caller_file.to_owned(),
            at: Some(ty.start_byte()),
        }))
    }

    fn settled(&self, owner: GoOwnerIdentity) -> Option<Value> {
        self.graph
            .settle_owner(owner, self.ctx.caller_file, self.facts)
            .ok()
            .map(Value::Owner)
    }

    fn element(&mut self, collection: Written) -> Option<Value> {
        self.elements += 1;
        let Written { raw, file, at } = collection;
        let element = raw.get(element_range(self.facts, &raw)?)?.trim();
        // As the reader of interface elements asks: a file of the package that a review did not
        // load can change what the element is.
        complete_package(self.facts, &file).then_some(())?;
        if element_range(self.facts, element).is_some() {
            let raw = element.to_owned();
            return Some(Value::Collection(Written { raw, file, at }));
        }
        let name = element.trim_start_matches('*').trim();
        is_plain_name(name).then_some(())?;
        let owner = match at {
            Some(at) => {
                let named = typed(name.to_owned(), None, ReceiverRecovery::TypedParam);
                let origin = GoReceiverPrereqOrigin::AssertionDeclaration(at);
                screen_go_receiver_prerequisites(self.ctx, named, origin, self.facts)
                    .0
                    .recovered?
                    .owner_identity?
            }
            None => resolve_go_receiver_owner_identity(name, &file, self.facts.names)?,
        };
        let declaring = self.facts.declaration_kinds.get(&owner)?;
        complete_package(self.facts, declaring.declaring_file.as_deref()?).then_some(())?;
        self.settled(owner)
    }

    /// The field `name`: the one the struct writes, or the one of its only embed that has it.
    fn field(&self, owner: GoSettledOwner, name: Node<'_>) -> Option<Value> {
        let (graph, ctx, facts) = (self.graph, self.ctx, self.facts);
        let name = ctx.parsed.node_text(&name);
        let holder = match graph.settled_field(ctx, facts, &owner, name) {
            Ok(field) => return Some(Value::Owner(field)),
            Err("receiver_base_field") => graph.go_embed_with_field(ctx, facts, &owner, name)?,
            Err(_) => return self.collection_field(&owner, name),
        };
        self.collection_field(&holder, name).or_else(|| {
            let field = graph.settled_field(ctx, facts, &holder, name).ok()?;
            Some(Value::Owner(field))
        })
    }

    fn collection_field(&self, holder: &GoSettledOwner, name: &str) -> Option<Value> {
        let kind = self.facts.declaration_kinds.get(holder.owner())?;
        let file = kind.declaring_file.as_deref()?;
        let declarations = self.facts.field_types.get(holder.owner())?;
        let raw = declarations
            .iter()
            .find(|declaration| declaration.defining_file == file)?
            .fields
            .get(name)?
            .trim();
        element_range(self.facts, raw)?;
        Some(Value::Collection(Written {
            raw: raw.to_owned(),
            file: file.to_owned(),
            at: None,
        }))
    }
}
