//! Go methods that are handed on as a value: `use(c.serve)`, `T{Run: h.inner.serve}`,
//! `(*T).serve` (#1326).
//!
//! The question "which method is `c.serve`" is the one that the call `c.serve()` at the same
//! place asks. So each value is read as such a call, by the receiver pass and by the call
//! resolution. Only receiver-based method answers are kept.

use super::asserted_operand::{assertion_operand, read_direct_operand, GoAssertedOperands};
use super::binding_memo::{NameMemo, NamesAt};
use super::import_index::{base_of, go_reads, GoMemberKind};
use super::import_sites::{
    assertion_initializer_bindings, first_name, FileNames, GoFileImports, GoSiteBinding,
};
use super::receiver_declaration::typed;
use super::receiver_index::GoReceiverCtx;
use super::receiver_update::{site_with_receiver, ReceiverPass};
use super::registrations::{RegistrationRecord, RegistrationSite};
use crate::ast::go::qualifier_scope::{GoBindingKind, GoTopKind};
use crate::ast::go_receiver_walk::Session;
use crate::ast::ParsedFile;
use crate::call_graph::{
    CallGraph, CallKind, CallSite, CallSiteOrigin, FunctionId, JsLocalBinding,
};
use crate::resolution::go::build_profile::go_builds_together;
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

/// The receiver facts used only while asking about method values.
#[derive(Default)]
pub(crate) struct GoMethodValueFacts {
    pub(crate) files: BTreeMap<String, GoFileImports>,
    pub(crate) asserted: GoAssertedOperands,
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

    pub(super) fn bind_go_method_values<'v>(
        &self,
        files: &BTreeMap<String, ParsedFile>,
        values: &'v [GoMethodValue],
    ) -> (Vec<&'v GoMethodValue>, GoMethodValueFacts) {
        let by_file: Vec<_> = values.chunk_by(|a, b| a.site.file == b.site.file).collect();
        let bound: Vec<_> = crate::build_pool::per_item(&by_file)
            .filter_map(|values| self.go_method_value_bindings(files, values))
            .collect();
        let mut overlay = GoMethodValueFacts::default();
        let mut kept = Vec::new();
        for (file, bindings, values) in bound {
            overlay.files.insert(file.clone(), bindings);
            kept.extend(values);
        }
        (kept, overlay)
    }

    fn go_method_value_bindings<'v>(
        &self,
        files: &BTreeMap<String, ParsedFile>,
        values: &'v [GoMethodValue],
    ) -> Option<(&'v String, GoFileImports, Vec<&'v GoMethodValue>)> {
        let file = &values.first()?.site.file;
        let parsed = files.get(file)?;
        let specs = &self.go_import_facts.files.get(file)?.specs;
        let mut names = FileNames::new(parsed);
        let mut bindings = GoFileImports::default();
        let mut out = Vec::new();
        for value in values {
            let Some((operand, _)) = parts(parsed, &value.site) else {
                continue;
            };
            if let Some((base, assertion_span)) = assertion_operand(operand) {
                if let Some(name) = first_name(base) {
                    let binding = names.binding(name, specs);
                    if matches!(binding, GoSiteBinding::Unknown { .. }) {
                        continue;
                    }
                    bindings.operands.insert(assertion_span, binding);
                }
            } else if let Some(name) = first_name(operand) {
                let binding = names.binding(name, specs);
                if matches!(binding, GoSiteBinding::Unknown { .. }) {
                    continue;
                }
                bindings.insert_qualifier(span(value), name == operand, binding);
            }
            out.push(value);
        }
        let initializers = assertion_initializer_bindings(parsed, &mut names, specs, &bindings);
        bindings.operands.extend(initializers);
        Some((file, bindings, out))
    }

    pub(super) fn go_method_value_assertions(
        &self,
        pass: &ReceiverPass<'_, '_>,
        values: &[&GoMethodValue],
    ) -> GoAssertedOperands {
        let mut asserted = GoAssertedOperands::new();
        for values in values.chunk_by(|a, b| a.enclosing == b.enclosing && a.owner == b.owner) {
            let first = values[0];
            let file = &first.site.file;
            let parsed = &pass.facts.files[file];
            let mut owner_node = None;
            for value in values {
                let Some(assertion) =
                    parts(parsed, &value.site).and_then(|(operand, _)| assertion_operand(operand))
                else {
                    continue;
                };
                let (kind, start, end) = first.owner;
                let Some(node) = owner_node.or_else(|| node_at(parsed, kind, start, end)) else {
                    break;
                };
                owner_node = Some(node);
                let scope = (file.as_str(), parsed, node, value.site.line);
                if let Some(owner) = read_direct_operand(
                    scope,
                    assertion,
                    pass.facts,
                    pass.classifier,
                    pass.var_local,
                ) {
                    asserted
                        .entry(file.clone())
                        .or_default()
                        .insert(span(value), owner);
                }
            }
        }
        if pass.var_local {
            super::assertion_locals::read_local_operands(
                pass.facts.files,
                pass.facts,
                pass.classifier,
                &mut asserted,
            );
        }
        asserted
    }

    /// The rows of the values of one function or package value. `walked` is the node that the
    /// receiver pass has walked for the calls, with the names of its file.
    pub(super) fn go_method_value_rows(
        &self,
        pass: &ReceiverPass<'_, '_>,
        values: &[&GoMethodValue],
        walked: Option<(Node<'_>, &dyn NamesAt)>,
    ) -> Vec<RegistrationRecord> {
        let mut rows = Vec::new();
        let file = values.first().map(|value| &value.site.file);
        let Some(parsed) = file.and_then(|file| pass.facts.files.get(file)) else {
            return rows;
        };
        let own;
        let names: &dyn NamesAt = match walked {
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
        names: &dyn NamesAt,
        value: &GoMethodValue,
    ) -> Option<Vec<FunctionId>> {
        let (operand, method) = parts(parsed, &value.site)?;
        let file = value.site.file.as_str();
        let qualifier = parsed.node_text(&operand);
        let recv_var = parsed.language.go_receiver_var(&fn_node);
        let recv_var = recv_var.map(|name| parsed.node_text(&name));
        let file_imports = pass.facts.names.imports.get(file).filter(|imports| {
            !imports.contains_key(qualifier)
                || !self.go_registration_has_member(file, qualifier, None)
        });
        let (start, end) = span(value);
        let site = call_of(value, method, qualifier);
        let site = match self.go_written_type(parsed, names, file, operand) {
            Some(owner) => {
                let of = typed(owner.name.clone(), Some(owner), ReceiverRecovery::VarDecl);
                site_with_receiver(&site, &of, Some((parsed, fn_node)))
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
                site_with_receiver(&site, &settled, Some((parsed, fn_node)))
            }
        };
        if site.receiver_type.is_none()
            && names.binding(qualifier, operand.start_byte()).kind != GoBindingKind::Receiver
        {
            return None;
        }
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
        names: &dyn NamesAt,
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
        ) {
            return None;
        }
        let text = parsed.node_text(&first);
        let binding = names.binding(text, first.start_byte()).kind;
        let profile = self.go_file_profiles.get(file)?;
        let (package_dir, package_clause) = match (package, binding) {
            (
                None,
                GoBindingKind::PackageLevel(GoTopKind::Type)
                | GoBindingKind::Unresolved
                | GoBindingKind::ImportDefault(_),
            ) if self.go_registration_has_member(file, text, Some(GoMemberKind::Type)) => {
                (dir_of(file).to_string(), profile.package_clause.clone())
            }
            (Some(_), GoBindingKind::ImportAlias(_) | GoBindingKind::ImportDefault(_)) => {
                match self.go_type_names().package_of(file, text) {
                    GoTypePackage::Package { dir, clause } => (dir, clause),
                    _ => return None,
                }
            }
            _ => return None,
        };
        let owner = GoOwnerIdentity {
            package_dir,
            package_clause,
            name: parsed.node_text(&name).to_string(),
        };
        let declaration = self.go_declaration_kind_index.get(&owner)?;
        if package.is_some() {
            let declaring_file = declaration.declaring_file.as_deref()?;
            let declaring = self.go_file_profiles.get(declaring_file)?;
            if declaring.is_test_file
                || !go_reads(base_of(declaring_file))
                || !go_builds_together(profile, declaring)
            {
                return None;
            }
        }
        Some(owner)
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

#[cfg(test)]
#[path = "../../../tests/navigation/go_method_value_rows_fixture.rs"]
mod cache_fixture;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_partial_review_build_follows_the_types() {
        use super::cache_fixture::{records, steps, FILES};
        use crate::api::{build_context, load_review_inputs, ReviewOptions};
        use serde_json::json;

        let root = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        for (file, source) in FILES {
            std::fs::write(root.path().join(file), source).unwrap();
        }
        let changed = ["use.go", "host.go", "conn.go", "other.go"]
            .map(|path| json!({"file_path": path, "modify_type": "Modified", "diff_lines": []}));
        let diff = json!({ "files": changed }).to_string();
        let mut cached = ReviewOptions::new(root.path());
        cached.cache_dir = Some(cache.path().into());
        let mut cold = ReviewOptions::new(root.path());
        cold.no_cache = true;
        for (at, (file, source, want)) in steps().into_iter().enumerate() {
            std::fs::write(root.path().join(file), source).unwrap();
            let inputs = load_review_inputs(&cached, &diff).unwrap();
            let graph = |options| {
                build_context(&inputs, options)
                    .unwrap()
                    .ctx
                    .cpg
                    .call_graph
                    .clone()
            };
            let cold = graph(&cold);
            assert_eq!(records(&cold), want, "step {at}");
            for how in ["partial", "stored"] {
                let cached = graph(&cached);
                let same = cached.go_registrations == cold.go_registrations;
                assert!(same, "step {at}: {how}: {:?}", records(&cached));
                assert_eq!(cached.calls, cold.calls, "step {at}: {how}");
                assert_eq!(
                    cached.go_import_facts, cold.go_import_facts,
                    "step {at}: {how}"
                );
                assert!(cached.go_method_values.is_empty(), "step {at}: {how}");
                assert!(cold.go_method_values.is_empty(), "step {at}: {how}");
            }
        }
    }

    #[test]
    fn method_value_written_types_need_a_compatible_declaration() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("q")).unwrap();
        let source = "package p\n\nimport \"example/q\"\n\nfunc f() { use(T.Run, Good.Run, q.T.Run, q.Good.Run) }\n";
        for (path, text) in [
            ("go.mod", "module example\n\ngo 1.22\n"),
            ("use_linux.go", source),
            (
                "lib.go",
                "package p\n\ntype Good struct{}\nfunc (Good) Run() {}\nfunc use(...any) {}\n",
            ),
            ("lib_linux.go", "package p\n\nvar T = Good{}\n"),
            (
                "lib_darwin.go",
                "package p\n\ntype T struct{}\nfunc (T) Run() {}\n",
            ),
            (
                "q/lib.go",
                "package q\n\ntype Good struct{}\nfunc (Good) Run() {}\n",
            ),
            ("q/lib_linux.go", "package q\n\nvar T = Good{}\n"),
            (
                "q/lib_darwin.go",
                "package q\n\ntype T struct{}\nfunc (T) Run() {}\n",
            ),
        ] {
            std::fs::write(root.path().join(path), text).unwrap();
        }
        let repo = crate::repo_loader::load_repo(root.path()).unwrap();
        let graph =
            CallGraph::build_with_scope_graph_inputs(&repo.files, repo.scope_graph_inputs.as_ref());
        let file = "use_linux.go";
        let parsed = &repo.files[file];
        let names = NameMemo::new(parsed);
        let written = |selector: &str| {
            let start = source.find(selector).unwrap();
            let node =
                node_at(parsed, "selector_expression", start, start + selector.len()).unwrap();
            graph.go_written_type(
                parsed,
                &names,
                file,
                node.child_by_field_name("operand").unwrap(),
            )
        };
        let got = ["Good.Run", "q.Good.Run", "T.Run", "q.T.Run"]
            .map(|selector| written(selector).map(|owner| (owner.package_clause, owner.name)));
        assert_eq!(
            got,
            [
                Some(("p".into(), "Good".into())),
                Some(("q".into(), "Good".into())),
                None,
                None
            ]
        );
    }
}
