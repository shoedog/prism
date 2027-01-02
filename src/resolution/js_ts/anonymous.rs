//! S2a-prep: the single fail-closed Exact admission boundary for anonymous JS owners.
//! Source-backed proof facts persist with the content-validated graph; certificates are issued per resolution.
use crate::ast::js_ts::written_member::{
    ImportedMemberWrites, WrittenMemberCandidates, WrittenMembers,
};
use crate::ast::{JsBindingCache, ParsedFile};
use crate::call_graph::{CallGraph, CallSite, FunctionId, ImportBinding, JsLocalBinding};
use crate::resolution::{ResolutionConfidence, ResolutionOutcome};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

mod cjs;
mod function_expression;

#[cfg(test)]
#[path = "anonymous/sequential.rs"]
mod sequential;
#[cfg(test)]
#[path = "anonymous/stack_tests.rs"]
mod stack_tests;
#[cfg(test)]
#[path = "anonymous/parallel_tests.rs"]
mod tests;

type Span = (usize, usize);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Environment {
    pub escaped: bool,
    pub with: bool,
    pub eval: bool,
    pub nested_import: bool,
    pub uncertain: bool,
}
impl Environment {
    fn supported(&self) -> bool {
        !self.escaped && !self.with && !self.eval && !self.nested_import && !self.uncertain
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ImportEvidence {
    pub declaration: Span,
    pub binding: ImportBinding,
}
impl ImportEvidence {
    fn matches(&self, binding: &ImportBinding) -> bool {
        self.declaration.0 < self.declaration.1
            && self.binding.local == binding.local
            && self.binding.module_path == binding.module_path
            && self.binding.member == binding.member
            && self.binding.kind == binding.kind
    }
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct BindingEvidence {
    binding: JsLocalBinding,
    dependencies_supported: bool,
    imports: Vec<ImportEvidence>,
    /// #597: the site's callee is a top-level `const` or `var` CommonJS `require` binding.
    cjs: Option<cjs::CjsRequire>,
}
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct FileProofs {
    program_supported: bool,
    // Negative syntax evidence, independent of callable/import proof support.
    property_methods: BTreeSet<FunctionId>,
    /// `(value, member)` -> whether the declaration exports the value, and the function that it
    /// writes as that member.
    written_members: WrittenMembers,
    imported_member_writes: ImportedMemberWrites,
    duplicate_member_exports: BTreeSet<String>,
    member_export_syntax_complete: bool,
    /// Inline arguments whose inferred names do not establish a binding.
    call_arguments: BTreeSet<FunctionId>,
    expression_scopes: function_expression::ExpressionScopes,
    owners: BTreeMap<FunctionId, bool>,
    sites: BTreeMap<Span, BindingEvidence>,
    returns: BTreeMap<FunctionId, (bool, Vec<ImportEvidence>)>,
}

impl FileProofs {
    fn record_written_members<'a>(
        &mut self,
        parsed: &'a ParsedFile,
        candidates: WrittenMemberCandidates<'a>,
        cache: &mut JsBindingCache<'a>,
    ) {
        let (imports, duplicates, complete) = parsed.js_ts_written_member_export_facts();
        (self.written_members, self.imported_member_writes) =
            candidates.finish(parsed, cache, imports);
        self.duplicate_member_exports = duplicates.clone();
        self.member_export_syntax_complete = complete;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ProofIndex {
    files: BTreeMap<String, FileProofs>,
    /// None for an in-memory graph, otherwise the relative hops the snapshot proved.
    pub(super) strict_member_steps: Option<BTreeMap<String, BTreeSet<String>>>,
    pub(crate) arg_follow: super::arg_follow::ArgIndex,
    /// The links of `new C()`, read by navigation only (#892).
    pub(crate) constructors: super::constructors::ConstructorIndex,
    /// `super.m()`, also in Java (#1331).
    pub(crate) super_calls: crate::resolution::super_calls::SuperCalls,
    /// Several C++ functions of one name (#1331).
    pub(crate) cpp_overloads: crate::resolution::cpp_overloads::CppOverloads,
    /// Bare C++ calls of a method of the own class or of the fixture (#529).
    pub(crate) cpp_member_calls: crate::resolution::cpp_overloads::member_calls::CppMemberCalls,
    /// C++ calls that can mean something else than their certain target (#529).
    pub(crate) cpp_rivals: crate::resolution::cpp_overloads::rivals::CppRivals,
    /// The `.h` files that are C++ (#529).
    pub(crate) cpp_headers: crate::resolution::cpp_headers::CppHeaders,
}

impl ProofIndex {
    pub(crate) fn build(files: &BTreeMap<String, ParsedFile>) -> Self {
        if !crate::anon_owner::EMIT_ANONYMOUS_OWNERS && !cfg!(test) {
            return Self::default();
        }
        #[cfg(test)]
        if tests::sequential_enabled() {
            return sequential::build(files);
        }
        collect(files, build_file)
    }
    pub(crate) fn remove_files(&mut self, files: &BTreeSet<String>) {
        if let Some(steps) = &mut self.strict_member_steps {
            steps.clear();
        }
        self.arg_follow = Default::default();
        self.constructors = Default::default();
        self.super_calls = Default::default();
        self.cpp_overloads = Default::default();
        self.cpp_member_calls = Default::default();
        self.cpp_rivals = Default::default();
        self.cpp_headers = Default::default();
        // Dependencies may cross file boundaries; invalidate all authority on any removal.
        if !files.is_empty() {
            self.files.retain(|file, _| !files.contains(file));
            for proof in self.files.values_mut() {
                let property_methods = std::mem::take(&mut proof.property_methods);
                let call_arguments = std::mem::take(&mut proof.call_arguments);
                let expression_scopes = std::mem::take(&mut proof.expression_scopes);
                let written_members = std::mem::take(&mut proof.written_members);
                let imported_member_writes = std::mem::take(&mut proof.imported_member_writes);
                let duplicate_member_exports = std::mem::take(&mut proof.duplicate_member_exports);
                let member_export_syntax_complete = proof.member_export_syntax_complete;
                *proof = FileProofs {
                    property_methods,
                    call_arguments,
                    expression_scopes,
                    written_members,
                    imported_member_writes,
                    duplicate_member_exports,
                    member_export_syntax_complete,
                    ..Default::default()
                };
            }
        }
    }
    pub(crate) fn merge(&mut self, other: Self) {
        if self.strict_member_steps.is_some() || other.strict_member_steps.is_some() {
            self.strict_member_steps = Some(BTreeMap::new());
        }
        self.arg_follow = Default::default();
        self.constructors = Default::default();
        self.super_calls = Default::default();
        self.cpp_overloads = Default::default();
        self.cpp_member_calls = Default::default();
        self.cpp_rivals = Default::default();
        self.cpp_headers = Default::default();
        self.files.extend(other.files);
    }
    /// `build_file` keeps an entry for every file parsed as JS/TS/TSX, whatever its path.
    pub(crate) fn parsed_js_family(&self, file: &str) -> bool {
        self.files.contains_key(file)
    }
    pub(crate) fn is_property_method(&self, id: &FunctionId) -> bool {
        self.files
            .get(&id.file)
            .is_some_and(|p| p.property_methods.contains(id))
    }
    pub(crate) fn written_member(
        &self,
        file: &str,
        value: &str,
        member: &str,
    ) -> Option<&(bool, FunctionId)> {
        let members = &self.files.get(file)?.written_members;
        members.get(&(value.to_owned(), member.to_owned()))
    }
    pub(super) fn has_written_members(&self) -> bool {
        self.files
            .values()
            .any(|proof| !proof.written_members.is_empty())
    }
    pub(super) fn imported_member_written(&self, file: &str, local: &str, member: &str) -> bool {
        self.files
            .get(file)
            .and_then(|proof| proof.imported_member_writes.get(local))
            .is_some_and(|keys| {
                keys.iter()
                    .any(|key| key.as_deref().is_none_or(|key| key == member))
            })
    }
    pub(super) fn member_export_conflicted(&self, file: &str, name: &str) -> bool {
        self.files
            .get(file)
            .is_some_and(|proof| proof.duplicate_member_exports.contains(name))
    }
    pub(super) fn member_export_syntax_complete(&self, file: &str) -> bool {
        self.files
            .get(file)
            .is_some_and(|proof| proof.member_export_syntax_complete)
    }
    pub(crate) fn is_call_argument(&self, id: &FunctionId) -> bool {
        self.files
            .get(&id.file)
            .is_some_and(|p| p.call_arguments.contains(id))
    }
    fn site(&self, site: &CallSite) -> Option<&BindingEvidence> {
        let file = self.files.get(&site.caller.file)?;
        if !file.owners.get(&site.caller).copied().unwrap_or(false) {
            return None;
        }
        file.sites
            .get(&(site.start_byte, site.end_byte))
            .filter(|p| p.dependencies_supported && p.binding == site.local_binding)
    }
}

// Production entry. Runs on the caller's pool: every route here starts at a
// public `CallGraph` constructor, which enters the large-stack build pool once
// (`call_graph/boundary.rs`), so the per-file walks already have big stacks.
fn collect<'a, I, F>(files: I, work: F) -> ProofIndex
where
    I: IntoIterator<Item = (&'a String, &'a ParsedFile)>,
    F: Fn(&str, &ParsedFile) -> Option<FileProofs> + Sync,
{
    let files: Vec<_> = files.into_iter().collect();
    let work = &work;
    collect_on_current_pool(files, work)
}

// Freeze caller positions before dispatch; indexed collect preserves them even
// when later files finish first. Merge on this thread in the original order.
fn collect_on_current_pool<'a, I, F>(files: I, work: F) -> ProofIndex
where
    I: IntoIterator<Item = (&'a String, &'a ParsedFile)>,
    F: Fn(&str, &ParsedFile) -> Option<FileProofs> + Sync,
{
    let files: Vec<_> = files.into_iter().collect();
    let per_file: Vec<_> = crate::build_pool::per_item(&files)
        .map(|(file, parsed)| work(file, parsed))
        .collect();
    let mut result = ProofIndex::default();
    for ((file, _), proof) in files.into_iter().zip(per_file) {
        if let Some(proof) = proof {
            result.files.insert(file.clone(), proof);
        }
    }
    result
}

fn build_file(file: &str, parsed: &ParsedFile) -> Option<FileProofs> {
    if !matches!(
        parsed.language,
        crate::languages::Language::JavaScript
            | crate::languages::Language::TypeScript
            | crate::languages::Language::Tsx
    ) {
        return None;
    }
    let file_supported = parsed.anonymous_file_environment().supported();
    let mut proof = FileProofs {
        program_supported: file_supported,
        ..Default::default()
    };
    let mut cache = JsBindingCache::for_sites();
    let mut members = WrittenMemberCandidates::default();
    for owner in crate::anon_owner::candidate_nodes(parsed, true) {
        let Some(id) = crate::anon_owner::identity(parsed, &owner, file) else {
            continue;
        };
        // Inferred property names identify owners, never lexical declarations.
        // A named function expression still binds its own explicit name.
        if owner.kind() == "method_definition"
            || crate::languages::js_inferred_name::js_inferred_name_source(owner)
                .is_some_and(|inferred| inferred.is_property(&parsed.source))
        {
            proof.property_methods.insert(id.clone());
        }
        members.record(parsed, owner, &id, &mut cache);
        if parsed.js_ts_unproven_call_argument(owner, &mut cache) {
            proof.call_arguments.insert(id.clone());
        }
        proof.expression_scopes.record(owner, &id);
        let supported = file_supported && parsed.anonymous_evaluation_supported(owner);
        proof.owners.insert(id.clone(), supported);
        cache.proof_trace = Some(Vec::new());
        parsed.js_ts_return_facts(owner, &mut cache);
        let (safe, imports) = dependencies(parsed, &mut cache);
        proof.returns.insert(id, (supported && safe, imports));
    }
    proof.record_written_members(parsed, members, &mut cache);
    let mut stack = vec![parsed.tree.root_node()];
    while let Some(node) = stack.pop() {
        if matches!(
            node.kind(),
            "call_expression" | "jsx_opening_element" | "jsx_self_closing_element"
        ) {
            let callee = node.child_by_field_name(if node.kind() == "call_expression" {
                "function"
            } else {
                "name"
            });
            if let Some(callee) = callee {
                let name = if callee.kind() == "member_expression" {
                    callee
                        .child_by_field_name("property")
                        .map(|n| parsed.node_text(&n))
                } else {
                    Some(parsed.node_text(&callee))
                };
                if let Some(name) = name {
                    cache.proof_trace = Some(Vec::new());
                    let binding = CallGraph::js_local_binding_at(
                        parsed,
                        node.start_byte(),
                        node.end_byte(),
                        name,
                        &mut cache,
                    );
                    let cjs = cjs::evidence(parsed, node, &mut cache);
                    let (safe, imports) = dependencies(parsed, &mut cache);
                    proof.sites.insert(
                        (node.start_byte(), node.end_byte()),
                        BindingEvidence {
                            binding,
                            dependencies_supported: file_supported && safe,
                            imports,
                            cjs,
                        },
                    );
                }
            }
        }
        let mut cursor = node.walk();
        stack.extend(node.named_children(&mut cursor));
    }
    Some(proof)
}

fn dependencies<'a>(
    parsed: &'a ParsedFile,
    cache: &mut JsBindingCache<'a>,
) -> (bool, Vec<ImportEvidence>) {
    let trace = cache.proof_trace.take().unwrap_or_default();
    let supported = trace
        .iter()
        .all(|n| parsed.anonymous_evaluation_supported(*n));
    let imports = trace
        .into_iter()
        .filter_map(|n| parsed.anonymous_program_import(n, cache))
        .collect();
    (supported, imports)
}

/// Constructed by an approved producer after its target proof, never by the boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Certificate {
    site: CallSite,
    target: FunctionId,
    evidence: BindingEvidence,
    export: Option<(String, crate::ast::js_ts::exports::ResolvedJsExport)>,
}
impl Certificate {
    fn proves(&self, site: &CallSite, target: &FunctionId) -> bool {
        self.site == *site
            && self.target == *target
            && self.evidence.dependencies_supported
            && self
                .export
                .as_ref()
                .is_none_or(|(_, e)| export_matches(e, target))
    }
}
fn anonymous(site: &CallSite) -> bool {
    // Only the shared JS/TS minting helper can create this reserved owner identity.
    crate::anon_owner::needs_binding_certificate(&site.caller)
}
impl CallGraph {
    /// R4/R5 spelling fallback requires a lexical name visible at this site.
    /// Keep existing NameOnly pools intact; proven binding routes bypass this helper.
    pub(crate) fn bare_name_exact<'a>(
        &self,
        candidates: Vec<&'a FunctionId>,
        kind: crate::resolution::ResolutionKind,
        site: &CallSite,
    ) -> ResolutionOutcome<'a> {
        let resolved = candidates
            .into_iter()
            // `super()` is a constructor keyword, never a lexical identifier lookup.
            .filter(|id| id.name == "super" || !self.js_anonymous.is_property_method(id))
            .filter(|id| {
                self.js_anonymous
                    .files
                    .get(&id.file)
                    .is_none_or(|proof| proof.expression_scopes.visible_at(id, site))
            })
            .map(|target| crate::resolution::ResolvedCallee {
                target,
                confidence: ResolutionConfidence::Exact,
                kind,
            })
            .collect::<Vec<_>>();
        if resolved.is_empty() {
            ResolutionOutcome::dropped(crate::resolution::DropReason::LocalBindingUnproven)
        } else {
            ResolutionOutcome::hit(resolved)
        }
    }
    /// The only public full-resolution entry: the binding outcome at its reported grades
    /// (`CallGraph::reported_confidence`, #891).
    pub fn resolve_call_site_full(&self, site: &CallSite) -> ResolutionOutcome<'_> {
        let binding = self.resolve_call_site_binding(site);
        self.report(site, self.with_execution_link(site, binding))
    }
    /// The binding outcome the data-flow builder decides by (Step 5b and 5c, argument-follow,
    /// the walk's return gates). Future candidate returns also pass this tail.
    pub fn resolve_call_site_binding(&self, site: &CallSite) -> ResolutionOutcome<'_> {
        let outcome = self.resolve_call_site_candidates(site);
        self.admit_and_filter_family(site, outcome)
    }
    pub(crate) fn admit_anonymous_exact<'a>(
        &self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if !anonymous(site) {
            return outcome;
        }
        let admitted = self.js_anonymous.site(site).is_some()
            && matches!(outcome.resolved.as_slice(), [one] if outcome.anonymous_certificate.as_ref()
                .is_some_and(|c| c.proves(site, one.target)));
        if !admitted {
            if outcome.resolved.len() > 1 {
                outcome.resolved.clear();
                outcome.drop = Some(crate::resolution::DropReason::LocalBindingUnproven);
            }
            for candidate in &mut outcome.resolved {
                candidate.confidence = ResolutionConfidence::NameOnly;
            }
            outcome.via_alias_route = false;
        }
        outcome
    }
    pub(crate) fn certify_anonymous_site<'a>(
        &self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if !anonymous(site) {
            return outcome;
        }
        if let (Some(proof), [one]) = (self.js_anonymous.site(site), outcome.resolved.as_slice()) {
            if matches!(
                proof.binding,
                JsLocalBinding::Callable(_)
                    | JsLocalBinding::AliasCallable(_)
                    | JsLocalBinding::AliasImport { .. }
                    | JsLocalBinding::AliasNamespaceMember { .. }
                    | JsLocalBinding::Returned { .. }
            ) && one.confidence == ResolutionConfidence::Exact
                && self.anonymous_target_supported(one.target)
                && binding_imports_proven(&proof.binding, &proof.imports)
                && self.proof_imports_match(&site.caller.file, &proof.imports)
            {
                outcome.anonymous_certificate = Some(Certificate {
                    site: site.clone(),
                    target: one.target.clone(),
                    evidence: proof.clone(),
                    export: None,
                });
            }
        }
        outcome
    }
    fn proof_imports_match(&self, file: &str, imports: &[ImportEvidence]) -> bool {
        imports.iter().all(|proof| {
            let module = &proof.binding.module_path;
            // A namespace import (no member) keeps refusing a certified alias.
            let module = match proof.binding.member {
                Some(_) => self.js_ts_import_module(module, file).map(|(m, _)| m),
                None => self.resolve_js_ts_member_module(module, file),
            };
            module.is_some_and(|module| {
                self.anonymous_module_supported(&module, &mut BTreeSet::new())
            }) && self
                .import_bindings
                .get(file)
                .is_some_and(|bindings| bindings.iter().any(|b| b.eligible && proof.matches(b)))
        })
    }
    pub(crate) fn anonymous_return_supported(
        &self,
        site: &CallSite,
        hook: &FunctionId,
        value: &crate::ast::JsFollow,
    ) -> bool {
        !anonymous(site)
            || self
                .js_anonymous
                .files
                .get(&hook.file)
                .and_then(|f| f.returns.get(hook))
                .is_some_and(|(safe, imports)| {
                    *safe
                        && terminal_imports_proven(value, imports)
                        && self.proof_imports_match(&hook.file, imports)
                })
    }
    pub(crate) fn certify_anonymous_import<'a>(
        &self,
        site: &CallSite,
        binding: &ImportBinding,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if !anonymous(site) {
            return outcome;
        }
        if let (Some(proof), [one]) = (self.js_anonymous.site(site), outcome.resolved.as_slice()) {
            if proof.imports.iter().any(|p| p.matches(binding))
                && one.confidence == ResolutionConfidence::Exact
                && self.anonymous_target_supported(one.target)
                && self.proof_imports_match(&site.caller.file, &proof.imports)
            {
                let Some(export) = self.anonymous_import_export(site, binding, one.target) else {
                    return outcome;
                };
                outcome.anonymous_certificate = Some(Certificate {
                    site: site.clone(),
                    target: one.target.clone(),
                    evidence: proof.clone(),
                    export: Some(export),
                });
            }
        }
        outcome
    }
    /// Only called after the namespace export helper proved the actual member identity.
    pub(crate) fn certify_anonymous_namespace<'a>(
        &self,
        site: &CallSite,
        module: &str,
        export: &crate::ast::js_ts::exports::ResolvedJsExport,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if !anonymous(site) {
            return outcome;
        }
        if let (Some(proof), [one]) = (self.js_anonymous.site(site), outcome.resolved.as_slice()) {
            if matches!(&proof.binding, JsLocalBinding::NamespaceImport { module_path } if module_path == module)
                && proof
                    .imports
                    .iter()
                    .any(|p| p.binding.member.is_none() && p.binding.module_path == module)
                && one.confidence == ResolutionConfidence::Exact
                && export_matches(export, one.target)
                && self.anonymous_target_supported(one.target)
                && self.proof_imports_match(&site.caller.file, &proof.imports)
            {
                outcome.anonymous_certificate = Some(Certificate {
                    site: site.clone(),
                    target: one.target.clone(),
                    evidence: proof.clone(),
                    export: Some((site.callee_name.clone(), export.clone())),
                });
            }
        }
        outcome
    }
}

fn terminal_imports_proven(value: &crate::ast::JsFollow, imports: &[ImportEvidence]) -> bool {
    match value {
        crate::ast::JsFollow::Callable(_) => true,
        crate::ast::JsFollow::ImportLocal(local) => imports
            .iter()
            .any(|p| p.binding.local == *local && p.binding.member.is_some()),
        crate::ast::JsFollow::NamespaceMember { module_path, .. } => imports
            .iter()
            .any(|p| p.binding.module_path == *module_path && p.binding.member.is_none()),
    }
}
fn binding_imports_proven(binding: &JsLocalBinding, imports: &[ImportEvidence]) -> bool {
    match binding {
        JsLocalBinding::AliasImport { local } => imports
            .iter()
            .any(|p| p.binding.local == *local && p.binding.member.is_some()),
        JsLocalBinding::AliasNamespaceMember { module_path, .. } => imports
            .iter()
            .any(|p| p.binding.module_path == *module_path && p.binding.member.is_none()),
        JsLocalBinding::Returned { hook, .. } => terminal_imports_proven(hook, imports),
        _ => true,
    }
}

fn export_matches(
    export: &crate::ast::js_ts::exports::ResolvedJsExport,
    target: &FunctionId,
) -> bool {
    export.file == target.file
        && export.local_name == target.name
        && export.span == Some((target.start_line, target.end_line))
}
impl CallGraph {
    pub(crate) fn js_ts_props_export_matches(
        &self,
        site: &CallSite,
        target: &FunctionId,
        parsed: &ParsedFile,
    ) -> bool {
        let file = &site.caller.file;
        let local = match &site.local_binding {
            JsLocalBinding::NamespaceImport { module_path } => {
                return self.js_ts_props_namespace_export_matches(
                    site,
                    target,
                    parsed,
                    module_path,
                );
            }
            JsLocalBinding::AliasNamespaceMember {
                module_path,
                member,
            } => {
                return self
                    .resolve_js_ts_member_module(module_path, file)
                    .and_then(|module| self.js_ts_resolved_exports.get(&module))
                    .and_then(|exports| exports.get(member))
                    .is_some_and(|export| {
                        export_matches(export, target)
                            && !export.via_unresolved_star
                            && (!export.wrapped || site.jsx_element)
                    });
            }
            JsLocalBinding::AliasImport { local } => local,
            JsLocalBinding::Unproven(reason) if reason == "import" => &site.callee_name,
            _ => return false,
        };
        self.js_ts_exports
            .get(file)
            .is_some_and(|exports| exports.esm_named_imports.contains(local))
            && self
                .import_bindings
                .get(file)
                .and_then(|bindings| {
                    bindings.iter().find(|binding| {
                        binding.eligible
                            && binding.local == *local
                            && binding.kind == crate::call_graph::ImportBindingKind::MemberImport
                    })
                })
                .and_then(|binding| {
                    let (_, export) = self.anonymous_import_export(site, binding, target)?;
                    // A certified alias needs a further proof (#1256).
                    let certified = self.js_ts_certified_module(&binding.module_path, file);
                    (!certified || self.js_ts_certified_props_admitted(site, binding, &export))
                        .then_some(export)
                })
                .is_some_and(|export| {
                    !export.via_unresolved_star && (!export.wrapped || site.jsx_element)
                })
    }

    fn anonymous_target_supported(&self, target: &FunctionId) -> bool {
        self.js_anonymous
            .files
            .get(&target.file)
            .and_then(|f| f.owners.get(target))
            .copied()
            .unwrap_or(false)
    }
    fn anonymous_import_export(
        &self,
        site: &CallSite,
        binding: &ImportBinding,
        target: &FunctionId,
    ) -> Option<(String, crate::ast::js_ts::exports::ResolvedJsExport)> {
        let (file, exports) = self.js_ts_import_module(&binding.module_path, &site.caller.file)?;
        let member = binding.member.as_ref()?;
        let export = exports.get(&file)?.get(member)?;
        export_matches(export, target).then(|| (member.clone(), export.clone()))
    }
    /// Re-export barrels contribute environments to the proof, including uniqueness branches.
    fn anonymous_module_supported(&self, file: &str, seen: &mut BTreeSet<String>) -> bool {
        if !seen.insert(file.to_string()) {
            return true;
        }
        if !self
            .js_anonymous
            .files
            .get(file)
            .is_some_and(|f| f.program_supported)
        {
            return false;
        }
        let Some(facts) = self.js_ts_exports.get(file) else {
            return false;
        };
        let reexports = facts.named.values().filter_map(|v| match v {
            crate::ast::js_ts::exports::JsExportTarget::ReExport { module_path, .. }
            | crate::ast::js_ts::exports::JsExportTarget::ImportForward { module_path, .. } => {
                Some(module_path)
            }
            _ => None,
        });
        facts.star_reexports.iter().chain(reexports).all(|module| {
            self.resolve_js_ts_member_module(module, file)
                .is_some_and(|next| self.anonymous_module_supported(&next, seen))
        })
    }
}

impl CallGraph {
    pub(crate) fn anonymous_local_outcome(
        &self,
        caller: &FunctionId,
        name: &str,
        terminal: &crate::ast::JsTerminal,
        site: &CallSite,
    ) -> ResolutionOutcome<'_> {
        self.certify_anonymous_site(
            site,
            self.js_ts_local_callable(caller, name, terminal, site),
        )
    }
    pub(crate) fn anonymous_import_outcome(
        &self,
        caller: &FunctionId,
        binding: &ImportBinding,
        site: &CallSite,
    ) -> ResolutionOutcome<'_> {
        self.certify_anonymous_import(
            site,
            binding,
            self.js_ts_import_member_outcome(caller, binding, site),
        )
    }
}
