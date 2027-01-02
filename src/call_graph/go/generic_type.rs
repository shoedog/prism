//! A receiver whose type is an instance of a generic type of the repository: `s.Add(1)` after
//! `var s q.Set[int]`, `s := q.New[int]()` or `s := &q.Set[int]{}`, inside a method of `*Set[T]`, or
//! under another name (`type Ints = Set[int]`).
//!
//! The method of an instance is the one that the generic type declares, whatever the type arguments
//! are, so they are left out and nothing is substituted. A type that depends on them, a field of
//! type `T`, the result of `func Keep[T any](v T) T` or an element of `type List[T any] []T`, is not
//! read. Every declaration writes its own names for the type parameters (`func (s *Set[K])`), and a
//! type of the package can have such a name too, so a type is asked against the names of the
//! declaration that writes it.
//!
//! Everything else is proved as for a plain type (`element_value.rs`, `settle_owner`). `F[T](x)`
//! is a call or a conversion, and `xs[i](x)` neither: what the name is bound to there decides, and
//! its declaration, never the node of the grammar.
//!
//! An import names a directory of the repository, and Go may take another copy of a module for it
//! (`replace`, `vendor`, `go.work`). So with a type or a function of another package on the way, no
//! file of the caller's module may import another module of the repository. The same is asked for a
//! package variable, and for a plain type behind an instance or a generic function.
//!
//! An older reader takes the type of `b := NewBox(1)` from the name of the function when it cannot
//! read its result. Such a guess gives way to a result that is proved (`go_replaced_guess`).

use super::collection_receiver::{element_range, is_plain_name, list_items};
use super::element_value::{Reader, Value};
use super::function_value::{function_results, is_function_type};
use super::method_result_receiver::{complete_package, declaration_root};
use super::receiver_declaration::typed;
use super::receiver_index::{GoReceiverCtx, GoReceiverFacts};
use crate::ast::go::qualifier_scope::{binding_at, GoBindingKind};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite};
use crate::resolution::go::receiver_base::{enclosing_receiver, GoLastSelector};
use crate::resolution::go::settled_owner::{package_type, GoSettledOwner};
use crate::resolution::{
    dir_of, resolve_go_receiver_owner_identity, GoOwnerIdentity, ReceiverClassification,
    ReceiverRecovery,
};
use tree_sitter::Node;

/// The names that may stand between a type and the instance it is.
const MAX_ALIASES: usize = 4;

/// The function that a call names, or the type that a conversion does.
pub(super) struct Callee<'t> {
    pub(super) package: Option<Node<'t>>,
    pub(super) name: Node<'t>,
}

/// `F(..)`, `q.F(..)`, `F[A](..)` or `q.F[A, B](..)`. The grammar takes `F[A]()` for a call of an
/// element, and `F[A](x)` for a conversion.
pub(super) fn named_callee(call: Node<'_>) -> Option<Callee<'_>> {
    let (mut callee, mut fields) = (call.child_by_field_name("function"), ("operand", "field"));
    if call.kind() == "type_conversion_expression" {
        let ty = call.child_by_field_name("type")?;
        callee = (ty.kind() == "generic_type").then(|| ty.child_by_field_name("type"))?;
        fields = ("package", "name");
    }
    let mut callee = callee?;
    if callee.kind() == "index_expression" {
        callee = callee.child_by_field_name("operand")?;
    }
    match callee.kind() {
        "identifier" | "type_identifier" => Some(Callee {
            package: None,
            name: callee,
        }),
        "selector_expression" | "qualified_type" => {
            let package = callee.child_by_field_name(fields.0)?;
            matches!(package.kind(), "identifier" | "package_identifier").then_some(())?;
            Some(Callee {
                package: Some(package),
                name: callee.child_by_field_name(fields.1)?,
            })
        }
        _ => None,
    }
}

/// What stands between the brackets of the call `F[A](..)`, or of the type `Set[A]`.
fn type_arguments(node: Node<'_>) -> Option<Node<'_>> {
    let of = "type_arguments";
    node.child_by_field_name(of).or_else(|| {
        let callee = node.child_by_field_name("function");
        match callee.filter(|callee| callee.kind() == "index_expression") {
            Some(index) => index.child_by_field_name("index"),
            None => node.child_by_field_name("type")?.child_by_field_name(of),
        }
    })
}

/// `q.Set` of the instance `q.Set[int]`.
fn instance_base(ty: &str) -> Option<&str> {
    let (base, _) = ty.strip_suffix(']')?.split_once('[')?;
    let base = base.trim();
    (!base.is_empty() && is_plain_name(base)).then_some(base)
}

/// Whether the type `raw`, after pointers and collections, is a type parameter of the
/// declaration `decl` that writes it, or a function type with such a result.
pub(super) fn is_type_parameter(
    facts: &GoReceiverFacts<'_>,
    parsed: &ParsedFile,
    decl: Node<'_>,
    raw: &str,
) -> bool {
    let mut raw = raw.trim();
    loop {
        raw = raw.trim_start_matches('*').trim();
        if is_function_type(raw) {
            return function_results(raw)
                .iter()
                .any(|ty| is_type_parameter(facts, parsed, decl, ty));
        }
        match element_range(facts, raw).and_then(|element| raw.get(element)) {
            Some(element) => raw = element.trim(),
            None => return parsed.go_type_parameter_binds_receiver(&decl, raw),
        }
    }
}

impl<'r, 'f> Reader<'r, 'f> {
    /// The generic type of the instance `name`, or of the instance that the alias `name` is, as
    /// `file` writes it, in a function when `at` is its byte.
    pub(super) fn instance(&mut self, name: &str, file: &str, at: Option<usize>) -> Option<Value> {
        let (graph, facts, caller) = (self.graph, self.facts, self.ctx.caller_file);
        if let Some(at) = at {
            self.names_no_local_type(instance_base(name).unwrap_or(name), at)
                .then_some(())?;
        }
        let (mut name, mut file) = (name, file);
        for _ in 0..MAX_ALIASES {
            if let Some(base) = instance_base(name) {
                let owner = self.type_of(base, file)?;
                let owner = graph.settle_owner(owner, caller, facts).ok()?;
                graph.go_is_generic(facts, &owner).then_some(())?;
                self.generic = true;
                return Some(Value::Owner(owner));
            }
            is_plain_name(name).then_some(())?;
            let owner = self.type_of(name, file)?;
            let kind = facts.declaration_kinds.get(&owner)?;
            file = kind.declaring_file.as_deref()?;
            (graph.go_declaration_in_every_build(file, caller) && complete_package(facts, file))
                .then_some(())?;
            let parsed = facts.files.get(file)?;
            let spec = package_type(parsed, &owner.name)?;
            // `type X Set[int]` has the fields of `Set` and none of its methods.
            (spec.kind() == "type_alias").then_some(())?;
            let ty = spec.child_by_field_name("type")?;
            name = parsed.node_text(&ty).trim_start_matches('*').trim();
        }
        None
    }

    /// The type that `name` means at the top of `file`. A qualifier counts by the import.
    fn type_of(&mut self, name: &str, file: &str) -> Option<GoOwnerIdentity> {
        let owner = match name.contains('.') {
            true => self.facts.names.owner(name, file).flatten(),
            false => resolve_go_receiver_owner_identity(name, file, self.facts.names),
        }?;
        self.note_package(&owner);
        Some(owner)
    }

    /// Notes the package of a function by the file that declares it.
    pub(super) fn note_file(&mut self, file: &str) {
        let clause = |file: &str| {
            let profile = self.facts.names.profiles.get(file)?;
            Some(&profile.package_clause)
        };
        let caller = self.ctx.caller_file;
        self.imported |= dir_of(file) != dir_of(caller) || clause(file) != clause(caller);
    }

    /// Notes a type of another package than the caller's. Every name on the way is noted by itself,
    /// also when a later one is of the caller's package again.
    pub(super) fn note_package(&mut self, owner: &GoOwnerIdentity) {
        let caller = self.ctx.caller_file;
        let profile = self.facts.names.profiles.get(caller);
        self.imported |= owner.package_dir != dir_of(caller)
            || profile.is_none_or(|profile| profile.package_clause != owner.package_clause);
    }

    /// Whether `name` at the byte `at` is neither a type of a function nor a type parameter, and
    /// its qualifier no local name.
    fn names_no_local_type(&self, name: &str, at: usize) -> bool {
        let parsed = self.ctx.parsed;
        if let Some((qualifier, _)) = name.split_once('.') {
            return !binding_at(parsed, qualifier, at).is_local();
        }
        declaration_root(parsed.tree.root_node(), at).is_some_and(|function| {
            !parsed.go_type_parameter_binds_receiver(&function, name)
                && !parsed.go_local_type_shadows(&function, name, at)
        })
    }

    /// Whether no name between the brackets of `F[A](..)` or `Set[A]` is a local value: `xs[i]` is
    /// written the same.
    pub(super) fn arguments_are_types(&self, node: Node<'_>) -> bool {
        let mut left: Vec<_> = type_arguments(node).into_iter().collect();
        while let Some(node) = left.pop() {
            match node.kind() {
                "identifier" | "type_identifier" | "package_identifier" => {
                    if self.is_local_value(node) {
                        return false;
                    }
                }
                "qualified_type" => left.extend(node.child_by_field_name("package")),
                "selector_expression" => left.extend(node.child_by_field_name("operand")),
                _ => left.extend(list_items(node)),
            }
        }
        true
    }

    fn is_local_value(&self, name: Node<'_>) -> bool {
        use GoBindingKind::{LocalType, TypeParameter};
        let binding = self.ctx.binding_of(name);
        binding.is_local() && !matches!(binding.kind, LocalType | TypeParameter)
    }

    /// The instance that the type `ty` of a literal, of `new(..)` or of a conversion is. A value can
    /// stand in the last two, so a local of the name refuses.
    pub(super) fn instance_node(&mut self, ty: Node<'_>) -> Option<Value> {
        let named = match ty.kind() {
            "generic_type" => ty.child_by_field_name("type")?,
            "type_identifier" | "qualified_type" => ty,
            _ => return None,
        };
        let named = named.child_by_field_name("package").unwrap_or(named);
        (!self.ctx.binding_of(named).is_local() && self.arguments_are_types(ty)).then_some(())?;
        let at = (!self.at_package_level()).then_some(ty.start_byte());
        self.instance(self.ctx.parsed.node_text(&ty), self.ctx.caller_file, at)
    }

    /// The type that the built-in `new` gives, a pointer to it.
    pub(super) fn builtin_new(&mut self, call: Node<'_>) -> Option<Value> {
        let function = call.child_by_field_name("function")?;
        (self.ctx.parsed.node_text(&function) == "new" && self.is_builtin(function))
            .then_some(())?;
        self.given_type(*list_items(call.child_by_field_name("arguments")?).first()?)
    }

    /// The type of the receiver `base` of a method of a generic type.
    pub(super) fn generic_receiver(&mut self, base: Node<'_>) -> Option<GoOwnerIdentity> {
        let mut ty = enclosing_receiver(base)?.child_by_field_name("type")?;
        if ty.kind() == "pointer_type" {
            ty = ty.named_child(0)?;
        }
        (ty.kind() == "generic_type").then_some(())?;
        let name = ty.child_by_field_name("type")?;
        let (parsed, file) = (self.ctx.parsed, self.ctx.caller_file);
        self.generic = true;
        Some(GoOwnerIdentity {
            package_dir: dir_of(file).to_owned(),
            package_clause: self.facts.names.profiles.get(file)?.package_clause.clone(),
            name: parsed.node_text(&name).to_owned(),
        })
    }
}

impl CallGraph {
    /// Whether the declaration of the type `owner` has type parameters.
    pub(super) fn go_is_generic(
        &self,
        facts: &GoReceiverFacts<'_>,
        owner: &GoSettledOwner,
    ) -> bool {
        let owner = owner.owner();
        let kind = facts.declaration_kinds.get(owner);
        let file = kind.and_then(|kind| kind.declaring_file.as_deref());
        file.and_then(|file| package_type(facts.files.get(file)?, &owner.name))
            .is_some_and(|spec| spec.child_by_field_name("type_parameters").is_some())
    }

    /// The receiver of the site when its type is the generic `owner`, by the rules of
    /// `admit_new_receiver`: today's call has no certain target, and the published receiver
    /// finds the one method that is proved, in a file that every build of the caller compiles.
    ///
    /// Methods are kept under the receiver type as they write it (`Set[K]`), so that is the type
    /// that is published.
    pub(super) fn admit_instance(
        &self,
        owner: &GoSettledOwner,
        today: &ReceiverClassification,
        ctx: &GoReceiverCtx<'_>,
        facts: &GoReceiverFacts<'_>,
        site: &CallSite,
    ) -> Option<ReceiverClassification> {
        let (written, method) =
            self.go_generic_method(owner.owner(), &site.callee_name, ctx.caller_file)?;
        let recovery = ReceiverRecovery::FieldTyped;
        let new = typed(written.name.clone(), Some(written.clone()), recovery);
        let proved = GoLastSelector::Method(method.function_id.clone());
        self.answers_newly(&new, &proved, today, ctx, facts, site)
            .then_some(new)
    }
}
