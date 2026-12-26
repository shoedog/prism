//! Props of a JSX element through a certified alias import (#1256): the proof beside the
//! certified export table, which follows stars and longer chains.

use crate::ast::js_ts::exports::{JsExportTarget, ResolvedJsExport};
use crate::call_graph::{
    is_js_ts_relative_specifier, resolve_js_ts_relative_module, CallGraph, CallSite, ImportBinding,
};

impl CallGraph {
    /// Whether the props of `site` may be bound to `export`, the identity the certified table
    /// answered for `binding`. All of these hold:
    /// - the site is a JSX element without a qualifier;
    /// - the route of the import has no bundler table elsewhere that maps it to another file;
    /// - the export is not wrapped and passed no unresolved star;
    /// - the certified file names the member itself: as its own declaration, which is the
    ///   target's file, or as one relative named re-export of the target file's own declaration.
    pub(super) fn js_ts_certified_props_admitted(
        &self,
        site: &CallSite,
        binding: &ImportBinding,
        export: &ResolvedJsExport,
    ) -> bool {
        site.jsx_element
            && site.qualifier.is_none()
            && !export.wrapped
            && !export.via_unresolved_star
            && self.js_ts_certified_route_proved(site, binding, export) == Some(true)
    }

    /// The route part of the proof. `None` refuses like `Some(false)`.
    fn js_ts_certified_route_proved(
        &self,
        site: &CallSite,
        binding: &ImportBinding,
        export: &ResolvedJsExport,
    ) -> Option<bool> {
        let key = (site.caller.file.clone(), binding.module_path.clone());
        if self
            .js_module_routes
            .rows
            .get(&key)?
            .limits
            .bundler_elsewhere
        {
            return Some(false);
        }
        let (certified, _) = self.js_ts_import_module(&binding.module_path, &site.caller.file)?;
        let member = binding.member.as_deref()?;
        Some(match self.js_ts_named_export(&certified, member)? {
            JsExportTarget::ReExport {
                module_path,
                imported,
            } => {
                is_js_ts_relative_specifier(module_path)
                    && resolve_js_ts_relative_module(module_path, &certified, &self.indexed_files)
                        .is_some_and(|hop| hop == export.file)
                    && self
                        .js_ts_named_export(&export.file, imported)
                        .is_some_and(is_own_declaration)
            }
            own => is_own_declaration(own) && certified == export.file,
        })
    }

    /// The explicit named export `name` of `file`, unless the file claims it twice. A star is
    /// never an answer.
    fn js_ts_named_export(&self, file: &str, name: &str) -> Option<&JsExportTarget> {
        let facts = self.js_ts_exports.get(file)?;
        facts
            .named
            .get(name)
            .filter(|_| !facts.conflicted.contains(name))
    }
}

/// An unwrapped callable the file itself declares: the one kind of entry that carries the span
/// the identity is matched by. An `ImportForward`, a class, an unproven claim and a wrapper are
/// not.
fn is_own_declaration(target: &JsExportTarget) -> bool {
    matches!(target, JsExportTarget::VerifiedLocal { .. })
}
