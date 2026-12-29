//! Profile-aware Go type-alias declaration snapshots and canonical expansion.

use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::go::build_profile::{
    build_profile_implies, GoBuildImplication, GoBuildProfile,
};
use crate::resolution::go::owner_partition::{exact_declaration_visibility, GoOwnerReferenceMode};
use crate::resolution::go::satisfiers::is_length_literal;
use crate::resolution::{dir_of, GoOwnerIdentity};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

mod canon;
pub(crate) mod import_memo;
mod types;
pub(crate) use canon::predeclared;
pub(crate) use canon::signature_imports;
use canon::{alias_parameters, parse_expr};
pub(crate) use import_memo::SignatureImportMemo;
use import_memo::SignatureImportSource;
use types::{
    AliasDeclaration, AliasDeclarationKind, AliasExpr, AliasUnresolvedReason, NameIdentity,
    NamedType, OwnerHint,
};
pub(crate) use types::{CanonTypeError, GoAliasTelemetry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AliasSyntax {
    Alias,
    Defined,
    Unresolved,
}

fn classify_alias_syntax(node: &tree_sitter::Node<'_>) -> AliasSyntax {
    classify_alias_shape(
        node.kind(),
        node.child_by_field_name("type_parameters").is_some()
            || node_has_kind(node, "type_parameter_list"),
        node_has_token(node, "="),
        node_has_kind(node, "ERROR"),
    )
}

fn classify_alias_shape(
    kind: &str,
    has_type_parameters: bool,
    has_equals: bool,
    has_error: bool,
) -> AliasSyntax {
    match (kind, has_type_parameters, has_equals, has_error) {
        ("type_alias", _, _, _) | ("type_spec", true, true, true) => AliasSyntax::Alias,
        ("type_spec", true, true, false) => AliasSyntax::Unresolved,
        _ => AliasSyntax::Defined,
    }
}

fn node_has_token(node: &tree_sitter::Node<'_>, token: &str) -> bool {
    node_has_kind(node, token)
}

fn node_has_kind(node: &tree_sitter::Node<'_>, kind: &str) -> bool {
    if node.kind() == kind {
        return true;
    }
    let mut cursor = node.walk();
    let found = node
        .children(&mut cursor)
        .any(|child| node_has_kind(&child, kind));
    found
}

pub(crate) struct GoAliasResolver {
    declarations: BTreeMap<GoOwnerIdentity, Vec<AliasDeclaration>>,
    profiles: BTreeMap<String, GoBuildProfile>,
    packages_by_import_path: BTreeMap<String, BTreeSet<(String, String)>>,
    telemetry: RefCell<GoAliasTelemetry>,
    alias_array_length: Cell<bool>,
    /// The type parameters of the receiver whose method is read. They hide aliases of the package.
    receiver_params: RefCell<BTreeSet<String>>,
}

impl GoAliasResolver {
    #[cfg(test)]
    pub(crate) fn build(
        files: &BTreeMap<String, ParsedFile>,
        package_import_paths: &BTreeMap<String, String>,
        local_import_paths: &BTreeMap<String, String>,
        profiles: &BTreeMap<String, GoBuildProfile>,
    ) -> Self {
        Self::build_inner(
            files,
            package_import_paths,
            local_import_paths,
            profiles,
            None,
        )
    }

    pub(crate) fn build_callback_strict(
        files: &BTreeMap<String, ParsedFile>,
        package_import_paths: &BTreeMap<String, String>,
        local_import_paths: &BTreeMap<String, String>,
        profiles: &BTreeMap<String, GoBuildProfile>,
        signature_imports: &BTreeMap<String, BTreeMap<String, String>>,
    ) -> Self {
        Self::build_inner(
            files,
            package_import_paths,
            local_import_paths,
            profiles,
            Some(SignatureImportSource::Maps(signature_imports)),
        )
    }

    pub(crate) fn build_with_import_memo(
        files: &BTreeMap<String, ParsedFile>,
        package_import_paths: &BTreeMap<String, String>,
        local_import_paths: &BTreeMap<String, String>,
        profiles: &BTreeMap<String, GoBuildProfile>,
        imports: &SignatureImportMemo<'_>,
    ) -> Self {
        Self::build_inner(
            files,
            package_import_paths,
            local_import_paths,
            profiles,
            Some(SignatureImportSource::Memo(imports)),
        )
    }

    fn build_inner(
        files: &BTreeMap<String, ParsedFile>,
        package_import_paths: &BTreeMap<String, String>,
        local_import_paths: &BTreeMap<String, String>,
        profiles: &BTreeMap<String, GoBuildProfile>,
        signature_imports: Option<SignatureImportSource<'_>>,
    ) -> Self {
        let mut resolver = Self {
            declarations: BTreeMap::new(),
            profiles: profiles.clone(),
            packages_by_import_path: BTreeMap::new(),
            telemetry: RefCell::new(GoAliasTelemetry::default()),
            alias_array_length: Cell::default(),
            receiver_params: RefCell::default(),
        };
        for (path, profile) in profiles {
            if profile.is_test_file || profile.package_clause.is_empty() {
                continue;
            }
            if let Some(import_path) = package_import_paths
                .get(path)
                .filter(|path| !path.is_empty())
            {
                resolver
                    .packages_by_import_path
                    .entry(import_path.clone())
                    .or_default()
                    .insert((dir_of(path).to_string(), profile.package_clause.clone()));
            }
        }
        for (path, parsed) in files {
            if parsed.language != Language::Go {
                continue;
            }
            resolver.extract_file(
                path,
                parsed,
                local_import_paths.get(path).map(String::as_str),
                signature_imports
                    .as_ref()
                    .and_then(|imports| imports.get(path)),
            );
        }
        resolver
    }

    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Self {
            declarations: BTreeMap::new(),
            profiles: BTreeMap::new(),
            packages_by_import_path: BTreeMap::new(),
            telemetry: RefCell::new(GoAliasTelemetry::default()),
            alias_array_length: Cell::default(),
            receiver_params: RefCell::default(),
        }
    }

    pub(crate) fn telemetry(&self) -> GoAliasTelemetry {
        self.telemetry.borrow().clone()
    }

    /// Reads `[K, V]` of `func (m *Map[K, V]) ..`; a declaration without a receiver has none.
    pub(super) fn bind_receiver(&self, method: &tree_sitter::Node<'_>, parsed: &ParsedFile) {
        let mut params = self.receiver_params.borrow_mut();
        params.clear();
        let mut nodes: Vec<_> = method.child_by_field_name("receiver").into_iter().collect();
        while let Some(node) = nodes.pop() {
            let mut cursor = node.walk();
            if node.kind() == "type_arguments" {
                let names = node.named_children(&mut cursor).filter(|n| !n.is_extra());
                params.extend(names.map(|n| parsed.node_text(&n).trim().to_string()));
            } else {
                nodes.extend(node.named_children(&mut cursor));
            }
        }
    }

    pub(super) fn take_alias_array_length(&self) -> bool {
        self.alias_array_length.take()
    }

    /// Resolve an embedded field's declared type to the concrete owner it names.
    /// The returned pointer bit includes pointer-ness introduced by an alias RHS,
    /// while callers retain the field's source selector separately.
    pub(crate) fn resolve_embedded_owner(
        &self,
        raw_type: &str,
        caller_file: &str,
        imports: &BTreeMap<String, String>,
    ) -> Result<(bool, GoOwnerIdentity), ()> {
        let raw = raw_type.trim();
        let (written_pointer, base) = match raw.strip_prefix('*') {
            Some(base) => (true, base.trim()),
            None => (false, raw),
        };
        if base.is_empty()
            || base.contains(|ch: char| ch.is_whitespace())
            || base.contains(['[', ']', '{', '}', '(', ')'])
        {
            return Err(());
        }
        let parts: Vec<&str> = base.split('.').collect();
        let (identity, owner_hint, name) = match parts.as_slice() {
            [name] if !name.is_empty() => {
                let profile = self.profiles.get(caller_file).ok_or(())?;
                if profile.package_clause.is_empty() {
                    return Err(());
                }
                (
                    NameIdentity::Bare,
                    OwnerHint::Local {
                        package_dir: dir_of(caller_file).to_string(),
                        clause: profile.package_clause.clone(),
                    },
                    (*name).to_string(),
                )
            }
            [qualifier, name] if !qualifier.is_empty() && !name.is_empty() => {
                let import_path = imports.get(*qualifier).cloned().ok_or(())?;
                (
                    NameIdentity::Path {
                        path: import_path.clone(),
                        qualified: true,
                    },
                    OwnerHint::ImportPath(import_path),
                    (*name).to_string(),
                )
            }
            _ => return Err(()),
        };
        let named = NamedType {
            identity,
            owner_hint,
            name,
        };
        let expanded = self
            .expand_named(&named, Vec::new(), caller_file, &mut BTreeSet::new())
            .map_err(|_| ())?
            .unwrap_or(AliasExpr::Named(named));
        let (alias_pointer, named) = match expanded {
            AliasExpr::Named(named) => (false, named),
            AliasExpr::Pointer(inner) => match *inner {
                AliasExpr::Named(named) if !written_pointer => (true, named),
                _ => return Err(()),
            },
            _ => return Err(()),
        };
        let owner = match named.owner_hint {
            OwnerHint::Local {
                package_dir,
                clause,
            } => GoOwnerIdentity {
                package_dir,
                package_clause: clause,
                name: named.name,
            },
            OwnerHint::ImportPath(path) => {
                let packages = self.packages_by_import_path.get(&path).ok_or(())?;
                if packages.len() != 1 {
                    return Err(());
                }
                let (package_dir, package_clause) =
                    packages.iter().next().expect("one resolved package");
                GoOwnerIdentity {
                    package_dir: package_dir.clone(),
                    package_clause: package_clause.clone(),
                    name: named.name,
                }
            }
            OwnerHint::None => return Err(()),
        };
        Ok((written_pointer || alias_pointer, owner))
    }

    pub(crate) fn canonicalize(
        &self,
        node: &tree_sitter::Node<'_>,
        parsed: &ParsedFile,
        caller_file: &str,
        imports: &BTreeMap<String, String>,
    ) -> Result<String, CanonTypeError> {
        let profile = self.profiles.get(caller_file);
        let params = self.receiver_params.borrow();
        let expr = parse_expr(node, parsed, imports, caller_file, profile, &params)?;
        match self.expand_expr(expr, caller_file, &mut BTreeSet::new()) {
            Ok(mut expanded) => {
                if !self.alias_array_length.get() {
                    self.alias_array_length
                        .set(has_alias_array_length(&mut expanded));
                }
                Ok(expanded.render(false))
            }
            Err(reason) => {
                *self
                    .telemetry
                    .borrow_mut()
                    .unresolved
                    .entry(reason.telemetry_key().to_string())
                    .or_default() += 1;
                Err(CanonTypeError::Alias(reason))
            }
        }
    }

    fn extract_file(
        &mut self,
        path: &str,
        parsed: &ParsedFile,
        local_path: Option<&str>,
        signature_imports_override: Option<&BTreeMap<String, String>>,
    ) {
        let Some(profile) = self.profiles.get(path).cloned() else {
            return;
        };
        if profile.package_clause.is_empty() {
            return;
        }
        let imports = signature_imports_override
            .cloned()
            .unwrap_or_else(|| signature_imports(parsed, local_path));
        let root = parsed.tree.root_node();
        let mut root_cursor = root.walk();
        for declaration in root.children(&mut root_cursor) {
            if declaration.kind() != "type_declaration" {
                continue;
            }
            let mut cursor = declaration.walk();
            for child in declaration.children(&mut cursor) {
                if !matches!(child.kind(), "type_alias" | "type_spec") {
                    continue;
                }
                let Some(name_node) = child.child_by_field_name("name") else {
                    continue;
                };
                let name = parsed.node_text(&name_node).trim().to_string();
                if name.is_empty() {
                    continue;
                }
                let owner = GoOwnerIdentity {
                    package_dir: dir_of(path).to_string(),
                    package_clause: profile.package_clause.clone(),
                    name: name.clone(),
                };
                let syntax = classify_alias_syntax(&child);
                let kind = if syntax != AliasSyntax::Defined {
                    let (param_names, constraints_supported) = alias_parameters(parsed, &child);
                    let type_params: BTreeSet<String> = param_names.iter().cloned().collect();
                    let rhs = if syntax == AliasSyntax::Unresolved {
                        Err(AliasUnresolvedReason::Unresolvable)
                    } else {
                        child
                            .child_by_field_name("type")
                            .ok_or(AliasUnresolvedReason::Unresolvable)
                            .and_then(|node| {
                                parse_expr(
                                    &node,
                                    parsed,
                                    &imports,
                                    path,
                                    Some(&profile),
                                    &type_params,
                                )
                                .map_err(|_| AliasUnresolvedReason::Unresolvable)
                            })
                    };
                    AliasDeclarationKind::Alias {
                        params: param_names,
                        rhs: if constraints_supported {
                            rhs
                        } else {
                            Err(AliasUnresolvedReason::Unresolvable)
                        },
                    }
                } else {
                    AliasDeclarationKind::Defined
                };
                self.declarations
                    .entry(owner)
                    .or_default()
                    .push(AliasDeclaration {
                        defining_file: path.to_string(),
                        kind,
                    });
            }
        }
    }

    fn expand_expr(
        &self,
        expr: AliasExpr,
        caller_file: &str,
        visiting: &mut BTreeSet<GoOwnerIdentity>,
    ) -> Result<AliasExpr, AliasUnresolvedReason> {
        match expr {
            AliasExpr::Named(named) => self
                .expand_named(&named, Vec::new(), caller_file, visiting)
                .map(|expanded| {
                    expanded.unwrap_or_else(|| match (&named.identity, predeclared(&named.name)) {
                        (NameIdentity::Bare, Some(normalized))
                        | (
                            NameIdentity::Path {
                                qualified: false, ..
                            },
                            Some(normalized),
                        ) => AliasExpr::Atom(normalized.to_string()),
                        _ => AliasExpr::Named(named),
                    })
                }),
            AliasExpr::Generic(base, args) => {
                let args = args
                    .into_iter()
                    .map(|arg| self.expand_expr(arg, caller_file, visiting))
                    .collect::<Result<Vec<_>, _>>()?;
                if let AliasExpr::Named(named) = *base {
                    if let Some(expanded) =
                        self.expand_named(&named, args.clone(), caller_file, visiting)?
                    {
                        return Ok(expanded);
                    }
                    return Ok(AliasExpr::Generic(Box::new(AliasExpr::Named(named)), args));
                }
                Ok(AliasExpr::Generic(
                    Box::new(self.expand_expr(*base, caller_file, visiting)?),
                    args,
                ))
            }
            AliasExpr::Pointer(inner) => Ok(AliasExpr::Pointer(Box::new(self.expand_expr(
                *inner,
                caller_file,
                visiting,
            )?))),
            AliasExpr::Slice(inner) => Ok(AliasExpr::Slice(Box::new(self.expand_expr(
                *inner,
                caller_file,
                visiting,
            )?))),
            AliasExpr::Array(length, inner, from_alias) => Ok(AliasExpr::Array(
                length,
                Box::new(self.expand_expr(*inner, caller_file, visiting)?),
                from_alias,
            )),
            AliasExpr::Map(key, value) => Ok(AliasExpr::Map(
                Box::new(self.expand_expr(*key, caller_file, visiting)?),
                Box::new(self.expand_expr(*value, caller_file, visiting)?),
            )),
            AliasExpr::Channel(direction, inner) => Ok(AliasExpr::Channel(
                direction,
                Box::new(self.expand_expr(*inner, caller_file, visiting)?),
            )),
            AliasExpr::Variadic(inner) => Ok(AliasExpr::Variadic(Box::new(self.expand_expr(
                *inner,
                caller_file,
                visiting,
            )?))),
            AliasExpr::Function(params, results) => Ok(AliasExpr::Function(
                self.expand_list(params, caller_file, visiting)?,
                self.expand_list(results, caller_file, visiting)?,
            )),
            AliasExpr::Atom(_) | AliasExpr::Param(_) => Ok(expr),
        }
    }

    fn expand_list(
        &self,
        values: Vec<AliasExpr>,
        caller_file: &str,
        visiting: &mut BTreeSet<GoOwnerIdentity>,
    ) -> Result<Vec<AliasExpr>, AliasUnresolvedReason> {
        values
            .into_iter()
            .map(|value| self.expand_expr(value, caller_file, visiting))
            .collect()
    }

    fn expand_named(
        &self,
        named: &NamedType,
        args: Vec<AliasExpr>,
        caller_file: &str,
        visiting: &mut BTreeSet<GoOwnerIdentity>,
    ) -> Result<Option<AliasExpr>, AliasUnresolvedReason> {
        let (owner, mode) = match &named.owner_hint {
            OwnerHint::Local {
                package_dir,
                clause,
            } => (
                GoOwnerIdentity {
                    package_dir: package_dir.clone(),
                    package_clause: clause.clone(),
                    name: named.name.clone(),
                },
                GoOwnerReferenceMode::Bare,
            ),
            OwnerHint::ImportPath(path) => {
                let Some(packages) = self.packages_by_import_path.get(path) else {
                    return Ok(None);
                };
                if packages.len() != 1 {
                    return Err(AliasUnresolvedReason::Unresolvable);
                }
                let (package_dir, clause) = packages.iter().next().expect("one package");
                (
                    GoOwnerIdentity {
                        package_dir: package_dir.clone(),
                        package_clause: clause.clone(),
                        name: named.name.clone(),
                    },
                    GoOwnerReferenceMode::Qualified,
                )
            }
            OwnerHint::None => return Ok(None),
        };
        let Some(declarations) = self.declarations.get(&owner) else {
            return Ok(None);
        };
        let shadows_predeclared = matches!(
            named.identity,
            NameIdentity::Bare
                | NameIdentity::Path {
                    qualified: false,
                    ..
                }
        ) && predeclared(&named.name).is_some();
        let mut visible = Vec::new();
        for declaration in declarations {
            let (potentially_visible, exact) = exact_declaration_visibility(
                &owner,
                caller_file,
                mode,
                &declaration.defining_file,
                &self.profiles,
            );
            if shadows_predeclared {
                let implication = self
                    .profiles
                    .get(caller_file)
                    .zip(self.profiles.get(&declaration.defining_file))
                    .map(|(consumer, defining)| build_profile_implies(consumer, defining));
                if exact && implication == Some(GoBuildImplication::Proven) {
                    visible.push(declaration);
                }
                continue;
            }
            if potentially_visible && !exact {
                return Err(AliasUnresolvedReason::ProfileUncertain);
            }
            if exact {
                visible.push(declaration);
            }
        }
        if visible.is_empty() {
            return Ok(None);
        }
        if visible
            .iter()
            .all(|decl| matches!(decl.kind, AliasDeclarationKind::Defined))
        {
            return if shadows_predeclared {
                Err(AliasUnresolvedReason::DefinedVariant)
            } else {
                Ok(None)
            };
        }
        if visible
            .iter()
            .any(|decl| matches!(decl.kind, AliasDeclarationKind::Defined))
        {
            return Err(AliasUnresolvedReason::DefinedVariant);
        }
        if !visiting.insert(owner.clone()) {
            return Err(AliasUnresolvedReason::Cycle);
        }
        let result = (|| {
            let mut expanded = Vec::new();
            for declaration in visible {
                let AliasDeclarationKind::Alias { params, rhs } = &declaration.kind else {
                    unreachable!("defined variants rejected above")
                };
                if params.len() != args.len() {
                    return Err(AliasUnresolvedReason::Arity);
                }
                let bindings: BTreeMap<String, AliasExpr> =
                    params.iter().cloned().zip(args.iter().cloned()).collect();
                let rhs = rhs.clone()?.substitute(&bindings)?;
                expanded.push(self.expand_expr(rhs, &declaration.defining_file, visiting)?);
            }
            let mut first = expanded
                .first()
                .cloned()
                .ok_or(AliasUnresolvedReason::Unresolvable)?;
            if expanded
                .iter()
                .any(|expr| expr.render(true) != first.render(true))
            {
                return Err(AliasUnresolvedReason::ProfileUncertain);
            }
            if expanded.iter_mut().skip(1).any(has_alias_array_length) {
                // All variants have the same type text. Preserve its first spelling
                // and withhold promotion if any variant introduced a nonliteral length.
                first.visit_array_lengths(&mut |_, from_alias| *from_alias = true);
            }
            self.telemetry.borrow_mut().expanded += 1;
            Ok(Some(first))
        })();
        visiting.remove(&owner);
        result
    }
}

fn has_alias_array_length(expr: &mut AliasExpr) -> bool {
    let mut found = false;
    expr.visit_array_lengths(&mut |length, from_alias| {
        found |= *from_alias && !is_length_literal(length);
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameterized_alias_shape_accepts_error_and_clean_grammar_forms() {
        assert_eq!(
            classify_alias_shape("type_spec", true, true, true),
            AliasSyntax::Alias
        );
        assert_eq!(
            classify_alias_shape("type_alias", true, true, false),
            AliasSyntax::Alias
        );
        assert_eq!(
            classify_alias_shape("type_spec", true, true, false),
            AliasSyntax::Unresolved
        );
        assert_eq!(
            classify_alias_shape("type_spec", true, false, false),
            AliasSyntax::Defined
        );
    }

    #[test]
    fn current_grammar_parameterized_alias_fingerprint_stays_recognized() {
        let parsed = ParsedFile::parse(
            "alias.go",
            "package p\ntype Pair[A, B any] struct{}\ntype Twice[T any] = Pair[T, T]\n",
            Language::Go,
        )
        .expect("parse parameterized alias");
        let root = parsed.tree.root_node();
        let alias = named_descendant(root, "type_alias")
            .find(|node| node.child_by_field_name("type_parameters").is_some())
            .expect("current grammar parameterized type_alias");
        assert!(node_has_token(&alias, "="));
        assert!(!root.has_error());
        assert_eq!(classify_alias_syntax(&alias), AliasSyntax::Alias);
    }

    fn named_descendant<'a>(
        node: tree_sitter::Node<'a>,
        kind: &'a str,
    ) -> impl Iterator<Item = tree_sitter::Node<'a>> {
        let mut stack = vec![node];
        std::iter::from_fn(move || loop {
            let next = stack.pop()?;
            let mut cursor = next.walk();
            stack.extend(next.named_children(&mut cursor));
            if next.kind() == kind {
                return Some(next);
            }
        })
    }
}
