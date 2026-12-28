//! Go methods that are handed on as a value: `use(c.serve)`, `T{Run: h.inner.serve}`,
//! `(*T).serve` (#1326).
//!
//! The question "which method is `c.serve`" is the one that the call `c.serve()` at the same
//! place asks. So each value is read as such a call, by the receiver pass and by the call
//! resolution, and only an answer from a type is taken. The call itself is recorded nowhere.

use super::binding_memo::{NameMemo, NamesAt};
use super::import_sites::{first_name, FileNames, GoSiteBinding};
use super::receiver_declaration::typed;
use super::receiver_index::GoReceiverCtx;
use super::receiver_update::{site_with_receiver, ReceiverPass};
use super::registrations::{RegistrationRecord, RegistrationSite};
use crate::ast::go_receiver_walk::Session;
use crate::ast::ParsedFile;
use crate::call_graph::{
    CallGraph, CallKind, CallSite, CallSiteOrigin, FunctionId, JsLocalBinding,
};
use crate::resolution::go::type_name::GoTypePackage;
use crate::resolution::{dir_of, GoOwnerIdentity, ReceiverRecovery, ResolutionKind};
use rayon::prelude::*;
use std::collections::BTreeMap;
use tree_sitter::Node;

/// A selector in a place that hands a value on, from `apply_go_registrations` to the receiver
/// pass. Its name is that of a method somewhere.
#[derive(Debug, Clone)]
pub struct GoMethodValue {
    pub(super) enclosing: FunctionId,
    /// The kind and the bytes of the node of `enclosing`.
    pub(super) owner: (&'static str, usize, usize),
    pub(super) site: RegistrationSite,
    pub(super) field: Option<String>,
}

/// The node of `kind` with exactly these bytes.
fn node_at<'a>(parsed: &'a ParsedFile, kind: &str, start: usize, end: usize) -> Option<Node<'a>> {
    let mut node = parsed
        .tree
        .root_node()
        .descendant_for_byte_range(start, end)?;
    while node.kind() != kind {
        node = node.parent()?;
    }
    (node.start_byte() == start && node.end_byte() == end).then_some(node)
}

/// `x` of `(x)`, `(*x)` and `(&x)`: they have the methods of `x`.
fn plain_operand(mut node: Node<'_>) -> Option<Node<'_>> {
    loop {
        node = match node.kind() {
            "parenthesized_expression" => {
                let mut inner = node.named_children(&mut node.walk()).collect::<Vec<_>>();
                inner.retain(|child| !child.is_extra());
                inner.first().copied()?
            }
            "unary_expression"
                if matches!(node.child_by_field_name("operator")?.kind(), "*" | "&") =>
            {
                node.child_by_field_name("operand")?
            }
            _ => return Some(node),
        };
    }
}

/// The operand and the name of the method.
fn parts<'a>(parsed: &'a ParsedFile, site: &RegistrationSite) -> Option<(Node<'a>, &'a str)> {
    let value = node_at(
        parsed,
        "selector_expression",
        site.start_byte,
        site.end_byte,
    )?;
    let name = value.child_by_field_name("field")?;
    let operand = plain_operand(value.child_by_field_name("operand")?)?;
    Some((operand, parsed.node_text(&name)))
}

impl CallGraph {
    /// Whether any type declares a method `name`.
    pub(super) fn go_declares_method(&self, name: &str) -> bool {
        let mut named = self.functions.get(name).into_iter().flatten();
        named.any(|id| self.method_owners.contains_key(id))
    }

    /// Takes the values that `apply_go_registrations` left to this pass, and stores the binding of
    /// the first name of each. The readers ask the import facts for it, by the bytes of the call.
    /// A selector never has the bytes of a call, so these are free until the values are recorded.
    pub(in crate::call_graph) fn bind_go_method_values(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Vec<GoMethodValue> {
        let values = std::mem::take(&mut self.go_method_values);
        let by_file: Vec<_> = values.chunk_by(|a, b| a.site.file == b.site.file).collect();
        let bound: Vec<Vec<(&GoMethodValue, Option<(bool, GoSiteBinding)>)>> =
            crate::build_pool::per_item(&by_file)
                .map(|values| self.go_method_value_bindings(files, values))
                .collect();
        let mut kept = Vec::new();
        for (value, binding) in bound.into_iter().flatten() {
            if let (Some((plain, binding)), Some(file)) = (
                binding,
                self.go_import_facts.files.get_mut(&value.site.file),
            ) {
                file.insert_qualifier(span(value), plain, binding);
            }
            kept.push(value.clone());
        }
        kept
    }

    /// Records the rows and removes the bindings of the values.
    pub(in crate::call_graph) fn record_go_method_values(
        &mut self,
        values: Vec<GoMethodValue>,
        rows: Vec<RegistrationRecord>,
    ) {
        for value in values {
            if let Some(file) = self.go_import_facts.files.get_mut(&value.site.file) {
                file.remove_qualifier(span(&value));
            }
        }
        self.go_registrations.extend(rows);
    }

    /// The binding of the first name of each value's operand, and whether that name is the whole
    /// operand. A value whose name cannot be read is left out.
    fn go_method_value_bindings<'v>(
        &self,
        files: &BTreeMap<String, ParsedFile>,
        values: &'v [GoMethodValue],
    ) -> Vec<(&'v GoMethodValue, Option<(bool, GoSiteBinding)>)> {
        let Some((parsed, imports)) = values.first().and_then(|value| {
            let file = &value.site.file;
            Some((files.get(file)?, self.go_import_facts.files.get(file)?))
        }) else {
            return Vec::new();
        };
        let mut names = FileNames::new(parsed);
        let mut out = Vec::new();
        for value in values {
            let Some((operand, _)) = parts(parsed, &value.site) else {
                continue;
            };
            let binding = first_name(operand).map(|name| {
                let plain = name == operand;
                (plain, names.binding(name, &imports.specs))
            });
            if !matches!(binding, Some((_, GoSiteBinding::Unknown { .. }))) {
                out.push((value, binding));
            }
        }
        out
    }

    /// The rows of the values of one function or package value. `walked` is the node that the
    /// receiver pass has walked for the calls, with the names of its file.
    pub(super) fn go_method_value_rows<'f>(
        &self,
        pass: &ReceiverPass<'_, 'f>,
        values: &[&GoMethodValue],
        walked: Option<(Node<'f>, &NameMemo<'f>)>,
    ) -> Vec<RegistrationRecord> {
        let mut rows = Vec::new();
        let file = values.first().map(|value| &value.site.file);
        let Some(parsed) = file.and_then(|file| pass.facts.files.get(file)) else {
            return rows;
        };
        let own;
        let names = match walked {
            Some((_, names)) => names,
            None => {
                own = NameMemo::new(parsed);
                &own
            }
        };
        for values in values.chunk_by(|a, b| a.owner == b.owner) {
            let (kind, start, end) = values[0].owner;
            let Some(fn_node) = node_at(parsed, kind, start, end) else {
                continue;
            };
            let _walk = match walked {
                Some((node, _)) if node.id() == fn_node.id() => None,
                _ => Session::new(parsed, fn_node),
            };
            for value in values {
                let targets = self.go_method_value_targets(pass, parsed, fn_node, names, value);
                let targets = targets.into_iter().flatten();
                rows.extend(targets.map(|target| RegistrationRecord {
                    enclosing: value.enclosing.clone(),
                    target,
                    site: value.site.clone(),
                    field_key: None,
                    field: value.field.clone(),
                }));
            }
        }
        rows
    }

    fn go_method_value_targets(
        &self,
        pass: &ReceiverPass<'_, '_>,
        parsed: &ParsedFile,
        fn_node: Node<'_>,
        names: &NameMemo<'_>,
        value: &GoMethodValue,
    ) -> Option<Vec<FunctionId>> {
        let (operand, method) = parts(parsed, &value.site)?;
        let file = value.site.file.as_str();
        let qualifier = parsed.node_text(&operand);
        let recv_var = parsed.language.go_receiver_var(&fn_node);
        let recv_var = recv_var.map(|name| parsed.node_text(&name));
        let file_imports = pass.facts.names.imports.get(file);
        let (start, end) = span(value);
        let site = call_of(value, method, qualifier);
        let site = match self.go_written_type(parsed, names, file, operand) {
            Some(owner) => {
                let of = typed(owner.name.clone(), Some(owner), ReceiverRecovery::VarDecl);
                site_with_receiver(&site, &of, pass.facts.files)
            }
            None => {
                let ctx = GoReceiverCtx {
                    parsed,
                    fn_node,
                    qualifier,
                    receiver_expr: operand,
                    call_line: value.site.line,
                    call_start_byte: start,
                    call_end_byte: end,
                    recv_var,
                    file_imports,
                    caller_file: file,
                    names: Some(names),
                };
                let (settled, ..) = self.go_receiver_update(
                    &ctx,
                    pass.classifier,
                    pass.facts,
                    &site,
                    pass.var_local,
                )?;
                site_with_receiver(&site, &settled, pass.facts.files)
            }
        };
        let answer = pass.facts.satisfiers.resolve_call_site_reported(&site);
        let methods = answer
            .resolved
            .iter()
            .filter(|callee| names_a_method_by_type(callee.kind));
        Some(methods.map(|callee| callee.target.clone()).collect())
    }

    /// The type that the operand names itself: `T.serve`, `(*T).serve`, `T{}.serve`,
    /// `T(x).serve`, with `pkg.T` for `T` as well.
    fn go_written_type(
        &self,
        parsed: &ParsedFile,
        names: &NameMemo<'_>,
        file: &str,
        operand: Node<'_>,
    ) -> Option<GoOwnerIdentity> {
        let named = match operand.kind() {
            "composite_literal" => operand.child_by_field_name("type")?,
            "call_expression" => plain_operand(operand.child_by_field_name("function")?)?,
            _ => operand,
        };
        let part = |part| named.child_by_field_name(part);
        let (package, name) = match named.kind() {
            "identifier" | "type_identifier" => (None, named),
            "selector_expression" => (Some(part("operand")?), part("field")?),
            "qualified_type" => (Some(part("package")?), part("name")?),
            _ => return None,
        };
        let first = package.unwrap_or(name);
        if !matches!(
            first.kind(),
            "identifier" | "type_identifier" | "package_identifier"
        ) || names
            .binding(parsed.node_text(&first), first.start_byte())
            .is_local()
        {
            return None;
        }
        let (package_dir, package_clause) = match package {
            None => {
                let profile = self.go_file_profiles.get(file)?;
                (dir_of(file).to_string(), profile.package_clause.clone())
            }
            Some(q) => match self.go_type_names().package_of(file, parsed.node_text(&q)) {
                GoTypePackage::Package { dir, clause } => (dir, clause),
                _ => return None,
            },
        };
        let owner = GoOwnerIdentity {
            package_dir,
            package_clause,
            name: parsed.node_text(&name).to_string(),
        };
        self.go_declaration_kind_index
            .contains_key(&owner)
            .then_some(owner)
    }
}

fn span(value: &GoMethodValue) -> (usize, usize) {
    (value.site.start_byte, value.site.end_byte)
}

/// The answers that a type gave. The others go by the name of the method alone, or name what a
/// field of a function type holds.
fn names_a_method_by_type(kind: ResolutionKind) -> bool {
    matches!(
        kind,
        ResolutionKind::SelfReceiver
            | ResolutionKind::QualifiedOwner
            | ResolutionKind::TypedParam
            | ResolutionKind::ConstructorLocal
            | ResolutionKind::ReturnTyped
            | ResolutionKind::FieldTyped
            | ResolutionKind::EmbeddedPromotion
            | ResolutionKind::InterfaceDispatch
    )
}

/// The call `x.serve()` in the place of the value `x.serve`.
fn call_of(value: &GoMethodValue, method: &str, qualifier: &str) -> CallSite {
    let (start_byte, end_byte) = span(value);
    CallSite {
        caller: value.enclosing.clone(),
        callee_name: method.to_string(),
        source_callee_name: None,
        line: value.site.line,
        kind: CallKind::Call,
        start_byte,
        end_byte,
        qualifier: Some(qualifier.to_string()),
        receiver_lexically_bound: false,
        receiver_type: None,
        receiver_owner_identity: None,
        receiver_local_type_shadowed: false,
        receiver_recovery: None,
        receiver_materialized: false,
        receiver_newly_recovered: false,
        arg_count: None,
        arg_spread: false,
        receiver_outcome: None,
        origin: CallSiteOrigin::Source,
        pre_resolved_target: None,
        jsx_element: false,
        local_binding: JsLocalBinding::Unchecked,
        path_anchor: None,
    }
}
