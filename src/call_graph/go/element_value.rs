//! The type of a receiver whose value comes out of a slice, array or map, or out of a call (#1257):
//! `s.ts[i].M()`, `t.M()` after `for _, t := range s.ts`, `t.f.M()` after `t, ok := m[k]`,
//! `rows[0].M()` after `rows, err := load()`, `h.Conf().f.M()`.
//!
//! The value is a path: a first name or a call, then written fields, elements and method calls. A
//! local is followed to the path that gives it its value, a variable of a package to its
//! declaration (`package_variable.rs`). A value can also write its type: `T(x)`, `(*q.T)(x)`,
//! `new(T)`, `make(L)`, `T{..}` with something after it. At least one of these, an element, a result,
//! a package variable or a third written field must be on the way, or the type is an instance of a
//! generic one (`generic_type.rs`); every other path of locals and fields alone belongs to the older
//! readers. An element's type is
//! read inside the type that writes the collection, in the file that writes it, a result's in the
//! file of the one declaration of the function, and every type name on the way means the same
//! declaration in every build (`settle_owner`). A collection with a name of its own
//! (`type L []*T`) has the elements of the type that its declaration writes, read in that file. The
//! call of a function value has the result that its type writes (`function_value.rs`).
//! What comes out, a concrete type or an interface, still has to pass `admit_new_receiver`.

use super::asserted_operand::unparenthesized;
use super::collection_receiver::{
    element_range, is_plain_name, list_items, range_value_collection,
};
use super::field_local::{declared_values, has_written_type, is_named_literal};
use super::function_value::{is_function_type, Called};
use super::generic_type::{is_type_parameter, named_callee};
use super::import_index::{base_of, dir_of};
use super::method_result_receiver::{complete_package, declaration_root, files_cover_caller};
use super::receiver_declaration::typed;
use super::receiver_index::{
    screen_go_receiver_prerequisites, GoReceiverCtx, GoReceiverFacts, GoReceiverPrereqOrigin,
};
use super::receiver_results::{function_result_declarations, result_type};
use crate::ast::go::declared_local::GoCallRhs;
use crate::ast::go::qualifier_scope::GoBindingKind;
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::go::concrete_receiver::GoDeclarationKind;
use crate::resolution::go::owner_partition::{exact_declaration_visibility, GoOwnerReferenceMode};
use crate::resolution::go::settled_owner::{package_type, GoSettledOwner};
use crate::resolution::{resolve_go_receiver_owner_identity, GoOwnerIdentity, ReceiverRecovery};
use crate::type_providers::go::GoTypeProvider;
use tree_sitter::Node;

pub(super) enum Step<'t> {
    Field(Node<'t>),
    Element,
}

pub(super) enum Value {
    Owner(GoSettledOwner),
    Collection(Written),
    /// A value of a function type (`function_value.rs`).
    Function(Written),
}

/// A collection or function type as it is written.
pub(super) struct Written {
    pub(super) raw: String,
    pub(super) file: String,
    /// The byte of the type in the caller's file, when a function writes it there.
    pub(super) at: Option<usize>,
}

/// The names that may stand between a type and the collection it is.
const MAX_NAMES: usize = 4;

/// The written fields of one path that the older readers follow.
const OLDER_FIELDS: usize = 2;

/// The declarations and the results of calls that one receiver may be read through together.
const MAX_ORIGINS: usize = 8;

/// The reading of one receiver. A path has one way back, so the counts are for all of it.
pub(super) struct Reader<'r, 'f> {
    pub(super) graph: &'r CallGraph,
    pub(super) ctx: &'r GoReceiverCtx<'r>,
    pub(super) facts: &'r GoReceiverFacts<'f>,
    pub(super) var_local: bool,
    /// The declarations and results that may still be read, the last one included.
    pub(super) left: usize,
    /// Whether anything is on the way that the older readers do not follow: an element, the result
    /// of a call, a package variable.
    pub(super) beyond_fields: bool,
    /// Whether one path has a third written field.
    pub(super) long_path: bool,
    /// Whether a value on the way writes its type: `T(x)`, `new(T)`, `(&T{}).f`. The elements and
    /// results of `make(L)` were read before.
    pub(super) given: bool,
    /// Whether the result of a function value is on the way.
    pub(super) function_value: bool,
    /// Whether a package variable is on the way.
    pub(super) package_variable: bool,
    /// Whether an instance of a generic type or a generic function is on the way.
    pub(super) generic: bool,
    /// Whether a type or a function of another package is on the way.
    pub(super) imported: bool,
    /// Whether the package that writes the type of the value is read completely, as an element
    /// asks: the one of the struct when the value is a field.
    pub(super) whole: bool,
}

impl CallGraph {
    /// The type of the receiver when its value comes out of an element, a result or an instance of
    /// a generic type, whether anything generic is on the way, and whether it is known only by a
    /// third field or by a type that a value writes. An interface at the end of such a path has to
    /// pass `go_interface_answer_is_proved` too.
    pub(super) fn go_element_owner(
        &self,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        var_local: bool,
    ) -> Option<(GoSettledOwner, bool, bool)> {
        let mut reader = Reader {
            graph: self,
            ctx,
            facts,
            var_local,
            left: MAX_ORIGINS,
            beyond_fields: false,
            long_path: false,
            given: false,
            function_value: false,
            package_variable: false,
            generic: false,
            imported: false,
            whole: true,
        };
        let Value::Owner(owner) = reader.path(ctx.receiver_expr, None)? else {
            return None;
        };
        let index = &facts.names.import_facts.index;
        let closed = || index.module_is_closed(dir_of(ctx.caller_file));
        let read = if self.go_is_generic(facts, &owner) {
            !(reader.imported || reader.package_variable) || closed()
        } else if reader.generic {
            // An embed of the plain type can still lead into another package. An interface could
            // miss implementers, also under another name: the methods of generic types are not
            // among them.
            use GoDeclarationKind::{AliasToConcrete, DefinedNonInterface, Struct};
            let kind = &facts.declaration_kinds.get(owner.owner())?.kind;
            matches!(
                kind,
                Struct { .. } | DefinedNonInterface { .. } | AliasToConcrete { .. }
            ) && closed()
        } else {
            let beyond = reader.beyond_fields || reader.long_path || reader.given;
            beyond && (!reader.package_variable || closed())
        };
        let written_only =
            reader.given || reader.function_value || reader.long_path && !reader.beyond_fields;
        read.then_some((owner, reader.generic, written_only))
    }
}

/// Whether `owner` is an interface, or an alias of one.
pub(super) fn names_interface(facts: &GoReceiverFacts<'_>, owner: &GoOwnerIdentity) -> bool {
    use GoDeclarationKind::{AliasToInterface, Interface};
    let declared = facts.declaration_kinds.get(owner);
    declared.is_some_and(|d| matches!(d.kind, Interface { .. } | AliasToInterface { .. }))
}

impl<'r, 'f> Reader<'r, 'f> {
    /// The value of the path `node`, then of the step `last`.
    pub(super) fn path(&mut self, node: Node<'r>, last: Option<Step<'r>>) -> Option<Value> {
        let mut steps: Vec<_> = last.into_iter().collect();
        let mut at = unparenthesized(node)?;
        while !matches!(
            at.kind(),
            "identifier"
                | "call_expression"
                | "type_conversion_expression"
                | "composite_literal"
                | "func_literal"
        ) {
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
                // `(*l)[i]`, `range *l`: a pointer has the elements and fields of its value.
                "unary_expression" => {
                    let operator = at.child_by_field_name("operator")?;
                    matches!(operator.kind(), "&" | "*").then_some(())?;
                    at.child_by_field_name("operand")?
                }
                _ => return None,
            };
            at = unparenthesized(below)?;
        }
        let fields = steps.iter().filter(|step| matches!(step, Step::Field(_)));
        self.long_path |= fields.count() > OLDER_FIELDS;
        let mut value = match at.kind() {
            "identifier" => {
                let imported = match steps.last() {
                    Some(Step::Field(name)) => self.imported(at, *name),
                    _ => None,
                };
                match imported {
                    Some(owner) => {
                        steps.pop();
                        self.package_value(&owner, GoOwnerReferenceMode::Qualified)?
                    }
                    None => self.name(at)?,
                }
            }
            "composite_literal" => self.given_type(at.child_by_field_name("type")?)?,
            "func_literal" => self.literal_function(at)?,
            _ => {
                let value = self.result(at, (0, 1))?;
                (!(self.is_interface(&value) && self.is_conversion(at))).then_some(())?;
                value
            }
        };
        while let Some(step) = steps.pop() {
            value = match (step, value) {
                (Step::Field(name), Value::Owner(owner)) if steps.is_empty() => {
                    self.member(owner, name)?
                }
                (Step::Field(name), Value::Owner(owner)) => self.field(owner, name)?,
                (Step::Element, Value::Collection(written)) => self.element(written)?,
                (Step::Element, Value::Owner(owner)) => {
                    let Value::Collection(written) = self.behind_name(owner)? else {
                        return None;
                    };
                    self.element(written)?
                }
                _ => return None,
            };
        }
        Some(value)
    }

    /// The value of the name `base`, bound where it stands.
    fn name(&mut self, base: Node<'r>) -> Option<Value> {
        let binding = self.ctx.binding_of(base);
        if !binding.is_local() {
            return self.own_package_value(self.ctx.parsed.node_text(&base), binding);
        }
        let at = binding.decl?.start;
        self.left = self.left.checked_sub(1)?;
        match binding.kind {
            GoBindingKind::Receiver => {
                let (graph, ctx, facts) = (self.graph, self.ctx, self.facts);
                let owner = graph
                    .go_header_receiver_owner(ctx, base, facts)
                    .or_else(|| {
                        let named = graph.go_header_owner(ctx, base)?;
                        let kind = &facts.declaration_kinds.get(&named)?.kind;
                        matches!(kind, GoDeclarationKind::DefinedNonInterface { .. })
                            .then_some(named)
                    })
                    .or_else(|| self.generic_receiver(base))?;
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
    fn declared_type(&mut self, at: usize) -> Option<Value> {
        let root = self.ctx.parsed.tree.root_node();
        let declaration = root.descendant_for_byte_range(at, at)?.parent()?;
        let ty = declaration.child_by_field_name("type");
        let written = match declaration.kind() {
            "variadic_parameter_declaration" => self.local_collection("[]", ty?),
            "var_spec" if !self.var_local => return None,
            "parameter_declaration" | "var_spec" => self.local_collection("", ty?),
            _ => None,
        };
        written.or_else(|| self.declared_owner(at)).or_else(|| {
            let raw = self.ctx.parsed.node_text(&ty?);
            self.instance_of(raw, self.ctx.caller_file, ty.map(|ty| ty.start_byte()))
        })
    }

    /// The named type of the declaration at byte `at`, as the older readers take it.
    fn declared_owner(&mut self, at: usize) -> Option<Value> {
        let (ctx, facts) = (self.ctx, self.facts);
        self.graph
            .go_written_settled_owner(ctx, facts, self.var_local, at)
            .map(|owner| self.owner(owner))
    }

    /// The value that the `:=` or untyped `var` gives the name at byte `at`.
    pub(super) fn initializer(&mut self, at: usize) -> Option<Value> {
        let parsed = self.ctx.parsed;
        let (position, arity, values) = declared_values(parsed, at, self.var_local)?;
        if let ([value], 2..) = (&values[..], arity) {
            let value = unparenthesized(*value)?;
            return match (value.kind(), position, arity) {
                // `a, b := F[int](x)` is a conversion to the grammar.
                ("call_expression" | "type_conversion_expression", ..) => {
                    self.result(value, (position, arity))
                }
                // `v, ok := m[k]`: only a map gives two values.
                ("index_expression", 0, 2) => self.path(value, None),
                _ => None,
            };
        }
        (values.len() == arity).then_some(())?;
        let value = values[position];
        if self.at_package_level() {
            return self.package_expression(value);
        }
        if is_named_literal(value) {
            return self.declared_owner(at).or_else(|| self.path(value, None));
        }
        let value = unparenthesized(value)?;
        match value.kind() {
            "composite_literal" => {
                let ty = value.child_by_field_name("type")?;
                self.local_collection("", ty)
                    .or_else(|| self.given_type(ty))
            }
            "call_expression" => match self.builtin_make(value) {
                None => self.result(value, (0, 1)),
                made => made,
            },
            _ => self.path(value, None),
        }
    }

    /// The value of the result at `position` of the `arity` results of `call`: of a function of a
    /// package, or of a method of the value of a path. The type is read in the file that declares
    /// the function, and one declaration of it is seen in every build of the caller. A conversion
    /// and the built-in `new` stand here too.
    pub(super) fn result(&mut self, call: Node<'r>, slot: (usize, usize)) -> Option<Value> {
        self.left = self.left.checked_sub(1)?;
        let (facts, caller) = (self.facts, self.ctx.caller_file);
        let (file, decl) = match self.function(call) {
            Some(function) => function,
            None if call.kind() == "type_conversion_expression" => {
                (slot.1 == 1).then_some(())?;
                return self.instance_node(call.child_by_field_name("type")?);
            }
            None => {
                let callee = call.child_by_field_name("function")?;
                if let Some(made) = self.builtin_new(call) {
                    return Some(made);
                }
                // `T(x)`: no function has the name.
                if let Some(converted) = self.given_type(callee) {
                    return Some(converted);
                }
                match self.called(callee)? {
                    Called::Method(file, decl) => (file, decl),
                    Called::Value(value) => return self.function_result(value, slot),
                }
            }
        };
        (complete_package(facts, file) && files_cover_caller(facts, caller, file)).then_some(())?;
        let ty = result_type(decl, slot)?;
        let parsed = facts.files.get(file)?;
        let raw = parsed.node_text(&ty);
        (!is_type_parameter(facts, parsed, decl, raw)).then_some(())?;
        self.note_file(file);
        self.generic |= GoTypeProvider::signature_has_generic_syntax(&decl);
        self.beyond_fields = true;
        self.whole = true;
        self.written_in_whole_package(raw, file, None)
    }

    /// The one declaration, and its file, of the function of a package that `call` names.
    fn function(&self, call: Node<'_>) -> Option<(&'f str, Node<'f>)> {
        let (ctx, facts) = (self.ctx, self.facts);
        let callee = named_callee(call)?;
        self.arguments_are_types(call).then_some(())?;
        let qualified = callee.package.is_some();
        let (owner, mode, declarations) = if let Some(package) = callee.package {
            let owner = self.imported(package, callee.name)?;
            let declarations = facts.return_types.get(&owner)?;
            (owner, GoOwnerReferenceMode::Qualified, declarations)
        } else {
            let rhs = GoCallRhs {
                callee: ctx.parsed.node_text(&callee.name).to_owned(),
                span: (call.start_byte(), call.end_byte()),
            };
            let binding = ctx.binding_of(callee.name);
            (!binding.is_local() && !matches!(binding.kind, GoBindingKind::Unknown(_)))
                .then_some(())?;
            function_result_declarations(&rhs, ctx.caller_file, facts)?
        };
        let mut seen = declarations
            .iter()
            .map(|declaration| declaration.defining_file.as_str())
            .filter(|file| {
                let profiles = facts.names.profiles;
                exact_declaration_visibility(&owner, ctx.caller_file, mode, file, profiles).0
            });
        let file = seen.next()?;
        seen.next().is_none().then_some(())?;
        if qualified {
            let index = &facts.names.import_facts.index;
            (dir_of(file) == owner.package_dir
                && index.clause_of(file) == Some(owner.package_clause.as_str()))
            .then_some(())?;
        }
        let decl = package_function(facts.files.get(file)?, &owner.name)?;
        Some((file, decl))
    }

    /// The collection that the built-in `make` gives.
    pub(super) fn builtin_make(&mut self, call: Node<'_>) -> Option<Value> {
        let parsed = self.ctx.parsed;
        let function = call.child_by_field_name("function")?;
        (parsed.node_text(&function) == "make").then_some(())?;
        let ty = *list_items(call.child_by_field_name("arguments")?).first()?;
        let raw = parsed.node_text(&ty);
        // `[]T` can only be a type, and no other function takes one. A name can be a value.
        let known = element_range(self.facts, raw).is_some()
            || self.is_builtin(function)
                && (raw.contains('.') || !self.ctx.binding_of(ty).is_local());
        known.then_some(())?;
        let at = (!self.at_package_level()).then_some(ty.start_byte());
        self.beyond_fields = true;
        self.written_in_whole_package(raw, self.ctx.caller_file, at)
    }

    /// Whether `function`, spelled as a built-in one, is that: no name of the caller's function,
    /// and no declaration in any build of its package, which is read completely. A dot import
    /// gives only exported names.
    pub(super) fn is_builtin(&self, function: Node<'_>) -> bool {
        let name = self.ctx.parsed.node_text(&function);
        let (names, file) = (self.facts.names, self.ctx.caller_file);
        let index = &names.import_facts.index;
        let in_package = |id: &FunctionId| {
            dir_of(&id.file) == dir_of(file)
                && !names.method_owners.contains_key(id)
                && index
                    .package_files(file)
                    .any(|entry| base_of(&id.file) == entry.base)
        };
        matches!(
            self.ctx.binding_of(function).kind,
            GoBindingKind::Unresolved | GoBindingKind::ImportDefault(_)
        ) && complete_package(self.facts, file)
            && !index.package_files(file).any(|entry| entry.declares(name))
            && !names
                .functions
                .get(name)
                .into_iter()
                .flatten()
                .any(in_package)
    }

    /// The collection or function type `ty` that the caller's function writes, `prefix` before it.
    fn local_collection(&self, prefix: &str, ty: Node<'_>) -> Option<Value> {
        let text = self.ctx.parsed.node_text(&ty).replacen("[...]", "[]", 1);
        self.nameless(
            &format!("{prefix}{text}"),
            self.ctx.caller_file,
            Some(ty.start_byte()),
        )
    }

    /// The collection or function type `raw`, which has no name.
    fn nameless(&self, raw: &str, file: &str, at: Option<usize>) -> Option<Value> {
        let of = match is_function_type(raw) {
            true => Value::Function,
            false => {
                element_range(self.facts, raw)?;
                Value::Collection
            }
        };
        let (raw, file) = (raw.to_owned(), file.to_owned());
        Some(of(Written { raw, file, at }))
    }

    fn settled(&mut self, owner: GoOwnerIdentity) -> Option<Value> {
        self.graph
            .settle_owner(owner, self.ctx.caller_file, self.facts)
            .ok()
            .map(|owner| self.owner(owner))
    }

    fn owner(&mut self, owner: GoSettledOwner) -> Value {
        self.note_package(owner.owner());
        Value::Owner(owner)
    }

    fn element(&mut self, collection: Written) -> Option<Value> {
        self.beyond_fields = true;
        self.whole.then_some(())?;
        let Written { raw, file, at } = collection;
        let element = raw.get(element_range(self.facts, &raw)?)?.trim();
        // As the reader of interface elements asks: a file of the package that a review did not
        // load can change what the element is.
        complete_package(self.facts, &file).then_some(())?;
        self.written_in_whole_package(element, &file, at)
    }

    /// The same as `written`, and the package that declares a named type is read completely.
    pub(super) fn written_in_whole_package(
        &mut self,
        raw: &str,
        file: &str,
        at: Option<usize>,
    ) -> Option<Value> {
        let value = self.written(raw, file, at)?;
        self.in_whole_package(value)
    }

    /// Whether `call` is `T(x)`. Used as it stands, an interface `T` says less than `x`: the one
    /// type that `Text(time.Now())` holds is known there, and may stand outside the repository. A
    /// variable that keeps the value has the type `T`, as one that is declared with it.
    fn is_conversion(&mut self, call: Node<'_>) -> bool {
        let callee = call.child_by_field_name("function");
        callee.is_some_and(|callee| self.given_type(callee).is_some())
    }

    fn is_interface(&self, value: &Value) -> bool {
        matches!(value, Value::Owner(owner) if names_interface(self.facts, owner.owner()))
    }

    /// `value`, when the package that declares its named type is read completely.
    fn in_whole_package(&self, value: Value) -> Option<Value> {
        if let Value::Owner(owner) = &value {
            let declaring = self.facts.declaration_kinds.get(owner.owner())?;
            complete_package(self.facts, declaring.declaring_file.as_deref()?).then_some(())?;
        }
        Some(value)
    }

    /// The type `raw` as `file` writes it, in a function when `at` is its byte.
    fn written(&mut self, raw: &str, file: &str, at: Option<usize>) -> Option<Value> {
        if let Some(nameless) = self.nameless(raw, file, at) {
            return Some(nameless);
        }
        self.plain(raw, file, at)
            .or_else(|| self.instance_of(raw, file, at))
    }

    /// The instance of a generic type that `raw` is, behind a pointer or not.
    fn instance_of(&mut self, raw: &str, file: &str, at: Option<usize>) -> Option<Value> {
        self.instance(raw.trim_start_matches('*').trim(), file, at)
    }

    /// The type that a literal, `new(..)` or a conversion writes at `ty`: an instance, or `T`, `q.T`,
    /// `*T` with or without parentheses. A value can stand at the last two, so `T` must be bound to no
    /// local and `q` to an import. That `T` is a type, and one in every build, `settle_owner` proves.
    pub(super) fn given_type(&mut self, ty: Node<'_>) -> Option<Value> {
        if let Some(instance) = self.instance_node(ty) {
            return Some(instance);
        }
        let mut name = unparenthesized(ty)?;
        while matches!(name.kind(), "unary_expression" | "pointer_type") {
            name = unparenthesized(name.named_child(0)?)?;
        }
        let fields = match name.kind() {
            "identifier" | "type_identifier" => None,
            "selector_expression" => Some(("operand", "field")),
            "qualified_type" => Some(("package", "name")),
            _ => return None,
        };
        let (parsed, file) = (self.ctx.parsed, self.ctx.caller_file);
        let given = if let Some((package, field)) = fields {
            let package = name.child_by_field_name(package)?;
            let owner = self.imported(package, name.child_by_field_name(field)?)?;
            self.settled(owner)?
        } else {
            let binding = self.ctx.binding_of(name);
            (!binding.is_local() && !matches!(binding.kind, GoBindingKind::Unknown(_)))
                .then_some(())?;
            // In the value of a package variable no function hides a type.
            let at = name.start_byte();
            let at = declaration_root(parsed.tree.root_node(), at).map(|_| at);
            self.plain(parsed.node_text(&name), file, at)?
        };
        self.given = true;
        self.in_whole_package(given)
    }

    /// The type of the plain name `raw`, behind a pointer or not.
    fn plain(&mut self, raw: &str, file: &str, at: Option<usize>) -> Option<Value> {
        let name = raw.trim_start_matches('*').trim();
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
            None => resolve_go_receiver_owner_identity(name, file, self.facts.names)?,
        };
        self.settled(owner)
    }

    /// The collection or function type that the declaration of `owner` writes, or that of the type
    /// it names.
    pub(super) fn behind_name(&mut self, mut owner: GoSettledOwner) -> Option<Value> {
        for _ in 0..MAX_NAMES {
            let kind = self.facts.declaration_kinds.get(owner.owner())?;
            let file = kind.declaring_file.as_deref()?;
            // The package of every name on the way, as `element` asks of the last one.
            complete_package(self.facts, file).then_some(())?;
            let parsed = self.facts.files.get(file)?;
            let spec = package_type(parsed, &owner.owner().name)?;
            let raw = parsed.node_text(&spec.child_by_field_name("type")?).trim();
            (!is_type_parameter(self.facts, parsed, spec, raw)).then_some(())?;
            owner = match self.written(raw, file, None)? {
                Value::Owner(next) => next,
                nameless => return Some(nameless),
            };
        }
        None
    }

    /// The field `name`: the one the struct writes, or the one of its only embed that has it.
    pub(super) fn field(&mut self, owner: GoSettledOwner, name: Node<'_>) -> Option<Value> {
        let (graph, ctx, facts) = (self.graph, self.ctx, self.facts);
        let name = ctx.parsed.node_text(&name);
        let whole = |holder: &GoSettledOwner| {
            let kind = facts.declaration_kinds.get(holder.owner());
            let file = kind.and_then(|kind| kind.declaring_file.as_deref());
            file.is_some_and(|file| complete_package(facts, file))
        };
        self.whole = whole(&owner);
        if graph.go_is_generic(facts, &owner) && self.written_field(&owner, name).is_some() {
            return self.special_field(&owner, name);
        }
        let holder = match graph.settled_field(ctx, facts, &owner, name) {
            Ok(field) => return Some(self.owner(field)),
            Err("receiver_base_field") => graph.go_embed_with_field(ctx, facts, &owner, name)?,
            Err(_) => return self.special_field(&owner, name),
        };
        self.whole = whole(&holder);
        self.note_package(holder.owner());
        self.special_field(&holder, name).or_else(|| {
            let field = graph.settled_field(ctx, facts, &holder, name).ok()?;
            Some(self.owner(field))
        })
    }

    /// The type that the struct `holder` writes for its field `name`, and its file.
    pub(super) fn written_field(
        &self,
        holder: &GoSettledOwner,
        name: &str,
    ) -> Option<(&'f str, &'f str)> {
        let facts: &'r GoReceiverFacts<'f> = self.facts;
        let kind = facts.declaration_kinds.get(holder.owner())?;
        let file = kind.declaring_file.as_deref()?;
        let declarations = facts.field_types.get(holder.owner())?;
        let raw = declarations
            .iter()
            .find(|declaration| declaration.defining_file == file)?
            .fields
            .get(name)?;
        Some((raw.trim(), file))
    }

    /// The field `name` that `holder` writes, when the readers of plain names do not take it: its
    /// type is a collection or an instance, or `holder` is generic.
    fn special_field(&mut self, holder: &GoSettledOwner, name: &str) -> Option<Value> {
        let (raw, file) = self.written_field(holder, name)?;
        let (graph, facts) = (self.graph, self.facts);
        let generic = graph.go_is_generic(facts, holder);
        if generic {
            let parsed = facts.files.get(file)?;
            let spec = package_type(parsed, &holder.owner().name)?;
            (!is_type_parameter(facts, parsed, spec, raw)).then_some(())?;
        }
        match self.written(raw, file, None)? {
            Value::Owner(owner) if !generic && !graph.go_is_generic(facts, &owner) => None,
            value => Some(value),
        }
    }
}

/// The declaration of the function `name` of the package. A function has one in a file.
fn package_function<'t>(parsed: &'t ParsedFile, name: &str) -> Option<Node<'t>> {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    let declaration = root.named_children(&mut cursor).find(|node| {
        node.kind() == "function_declaration"
            && node
                .child_by_field_name("name")
                .is_some_and(|written| parsed.node_text(&written) == name)
    });
    declaration
}
