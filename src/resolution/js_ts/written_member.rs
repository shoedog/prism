//! `Q.m()` through an imported name `Q`. Rung R3 takes the functions named `m` of a file or
//! directory that is spelled like the module (#985). That is a guess, so it reports NameOnly,
//! unless the source writes the member down:
//!
//! - `Q` is a named or default import, its module resolves to one file, the export facts lead to
//!   one value, and that value (a `const` object literal, a class) writes `m`
//!   (`js_ts_written_member` in `ast`). Then that function is the one target, Exact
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
        let name = binding.member.as_deref()?;
        let id = self.js_ts_exported_member(&file, name, &site.callee_name, 0)??;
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
        if facts.conflicted.contains(name) {
            return None;
        }
        if let Some((true, id)) = self.js_anonymous.written_member(file, name, member) {
            return Some(Some(id));
        }
        let next = |module: &str, name: &str| {
            let file = self
                .resolve_js_ts_member_module(module, file)
                .filter(|_| depth < MAX_REEXPORT_DEPTH)?;
            self.js_ts_exported_member(&file, name, member, depth + 1)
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
            ) => return next(module_path, imported),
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
            None if name == "default" || facts.module_value_bindings.contains(name) => return None,
            None => {}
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
