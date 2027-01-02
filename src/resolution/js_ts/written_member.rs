//! `Q.m()` through an imported name `Q`. Rung R3 takes the functions named `m` of a file or
//! directory that is spelled like the module (#985). That is a guess, so it reports NameOnly,
//! unless the source writes the member down:
//!
//! - `Q` is a named or default import, its module resolves to one file, the export facts lead to
//!   one value, and that value (a `const` object literal, a class) writes `m`
//!   (`ast/js_ts/written_member.rs`). Then that function is the one target, Exact
//!   `import_member`, and the other functions of the same name go.
//! - `Q` is a namespace import and the export facts prove its member `m`.
//!
//! As in #891, the demotion changes only the reported grade: the targets stay, and the data
//! flow decides by the binding grade (`resolve_call_site_binding`).
use crate::ast::js_ts::exports::{JsExportTarget, MAX_REEXPORT_DEPTH};
use crate::call_graph::{CallGraph, CallSite, FunctionId, ImportBindingKind, JsLocalBinding};
use crate::resolution::{exact, ResolutionKind, ResolutionOutcome, ResolvedCallee};

impl CallGraph {
    /// The function that the source writes as member `m` of the imported value `qualifier`.
    pub(in crate::resolution) fn js_ts_written_member_outcome(
        &self,
        site: &CallSite,
        qualifier: &str,
    ) -> Option<ResolutionOutcome<'_>> {
        let caller = &site.caller.file;
        let member = &site.callee_name;
        if self
            .js_anonymous
            .imported_member_written(caller, qualifier, member)
            || !self
                .js_ts_exports
                .get(caller)?
                .esm_named_imports
                .contains(qualifier)
        {
            return None;
        }
        let binding = self.import_bindings.get(caller)?.iter().find(|binding| {
            binding.local == qualifier
                && binding.eligible
                && binding.kind == ImportBindingKind::MemberImport
        })?;
        // A walk that follows its own hops takes no entry of a workspace package (#352).
        if self.js_ts_package_module(&binding.module_path, caller) {
            return None;
        }
        let (file, _) = self.js_ts_import_module(&binding.module_path, caller)?;
        if !self.js_ts_written_member_step(caller, &binding.module_path, &file) {
            return None;
        }
        let name = binding.member.as_deref()?;
        let id = self.js_ts_exported_member(&file, name, member, 0)??;
        let target = self.functions.get(&id.name)?.iter().find(|f| *f == id)?;
        Some(ResolutionOutcome::hit(exact(
            vec![target],
            ResolutionKind::ImportMember,
        )))
    }

    /// `Some(None)`: `file` does not export `name`. `None`: it exports something else, or that
    /// cannot be read.
    fn js_ts_exported_member(
        &self,
        file: &str,
        name: &str,
        member: &str,
        depth: usize,
    ) -> Option<Option<&FunctionId>> {
        let facts = self.js_ts_exports.get(file)?;
        if facts.conflicted.contains(name) || self.js_anonymous.member_export_conflicted(file, name)
        {
            return None;
        }
        if let Some((true, id)) = self.js_anonymous.written_member(file, name, member) {
            return Some(Some(id));
        }
        let next = |module: &str, name: &str| {
            if depth == MAX_REEXPORT_DEPTH {
                return None;
            }
            let to = self.resolve_js_ts_member_module(module, file)?;
            if !self.js_ts_written_member_step(file, module, &to) {
                return None;
            }
            // A barrel can import and mutate the same value even when its
            // export uses `from` or a star instead of naming the local alias.
            let changed = self
                .import_bindings
                .get(file)
                .into_iter()
                .flatten()
                .any(|binding| {
                    binding.kind == ImportBindingKind::MemberImport
                        && binding.member.as_deref() == Some(name)
                        && self
                            .js_anonymous
                            .imported_member_written(file, &binding.local, member)
                        && (binding.module_path == module
                            || self
                                .resolve_js_ts_member_module(&binding.module_path, file)
                                .as_deref()
                                == Some(to.as_str()))
                });
            if changed {
                return None;
            }
            self.js_ts_exported_member(&to, name, member, depth + 1)
        };
        match facts.named.get(name) {
            Some(
                JsExportTarget::ReExport {
                    module_path,
                    imported,
                }
                | JsExportTarget::ImportForward {
                    module_path,
                    imported,
                },
            ) => {
                return next(module_path, imported).filter(Option::is_some);
            }
            // The export list and `export default R` name the local value.
            Some(
                JsExportTarget::Local(local)
                | JsExportTarget::UnprovenLocal(local)
                | JsExportTarget::Class(local),
            ) => {
                let written = self.js_anonymous.written_member(file, local, member)?;
                return Some(Some(&written.1));
            }
            Some(_) => return None,
            None if name == "default" => return None,
            None => {}
        }
        // As in skipped_star, a skipped expression can hide a claim. Skipped
        // declarators already have explicit claim rows, so local names alone do
        // not compete with a star.
        if !self.js_anonymous.member_export_syntax_complete(file)
            || facts.skipped_expr_count > facts.skipped_decl_reasons.values().sum()
        {
            return None;
        }
        let mut found = None;
        for module in &facts.star_reexports {
            let hit = next(module, name)?;
            if hit.is_some() && found.is_some() && hit != found {
                return None;
            }
            found = found.or(hit);
        }
        Some(found)
    }

    fn js_ts_written_member_step(&self, from: &str, spec: &str, to: &str) -> bool {
        if !super::routes::is_relative(spec.trim()) {
            return true;
        }
        if self
            .js_anonymous
            .strict_member_steps
            .as_ref()
            .is_some_and(|steps| !steps.get(from).is_some_and(|specs| specs.contains(spec)))
        {
            return false;
        }
        const JS: [&str; 4] = [".js", ".jsx", ".mjs", ".cjs"];
        const TS: [&str; 4] = [".ts", ".tsx", ".mts", ".cts"];
        for (exts, twins) in [(JS, TS), (TS, JS)] {
            if let Some(stem) = exts.iter().find_map(|ext| to.strip_suffix(ext)) {
                return !twins
                    .iter()
                    .any(|ext| self.indexed_files.contains(&format!("{stem}{ext}")));
            }
        }
        true
    }

    /// Whether only a spelling chose this target of a call through an imported name.
    pub(in crate::resolution) fn js_ts_member_name_guess(
        &self,
        site: &CallSite,
        callee: &ResolvedCallee<'_>,
    ) -> bool {
        callee.kind == ResolutionKind::ImportQualified
            && self.js_anonymous.parsed_js_family(&site.caller.file)
            && !self.js_ts_namespace_export_matches(site, callee.target)
            && !self.js_ts_namespace_member_is(site, callee.target)
    }

    /// `N.m()` for a namespace import: the proof per export that `const h = N.m; h()` uses. The
    /// whole-module proof above refuses a module with one export that it cannot read. An
    /// `export *` that was not read could name `m` too, so it proves nothing here.
    fn js_ts_namespace_member_is(&self, site: &CallSite, target: &FunctionId) -> bool {
        let JsLocalBinding::NamespaceImport { module_path } = &site.local_binding else {
            return false;
        };
        let member = &site.callee_name;
        self.js_ts_alias_member_outcome(module_path, member, site)
            .is_some_and(|proven| proven.resolved.iter().any(|one| one.target == target))
            && self
                .resolve_js_ts_member_module(module_path, &site.caller.file)
                .and_then(|module| self.js_ts_resolved_exports.get(&module)?.get(member))
                .is_some_and(|export| !export.via_unresolved_star)
    }
}
