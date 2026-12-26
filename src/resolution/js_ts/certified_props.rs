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
        if !site.jsx_element
            || site.qualifier.is_some()
            || export.wrapped
            || export.via_unresolved_star
        {
            return false;
        }
        let key = (site.caller.file.clone(), binding.module_path.clone());
        let Some(row) = self.js_module_routes.rows.get(&key) else {
            return false;
        };
        if row.limits.bundler_elsewhere {
            return false;
        }
        let Some((certified, _)) =
            self.js_ts_import_module(&binding.module_path, &site.caller.file)
        else {
            return false;
        };
        let Some(member) = binding.member.as_deref() else {
            return false;
        };
        match self.js_ts_named_export(&certified, member) {
            Some(JsExportTarget::ReExport {
                module_path,
                imported,
            }) => {
                is_js_ts_relative_specifier(module_path)
                    && resolve_js_ts_relative_module(module_path, &certified, &self.indexed_files)
                        .is_some_and(|hop| hop == export.file)
                    && self
                        .js_ts_named_export(&export.file, imported)
                        .is_some_and(is_own_declaration)
            }
            Some(own) => is_own_declaration(own) && certified == export.file,
            None => false,
        }
    }

    /// The explicit named export `name` of `file`, unless the file claims it twice. A star is
    /// never an answer.
    fn js_ts_named_export(&self, file: &str, name: &str) -> Option<&JsExportTarget> {
        let facts = self.js_ts_exports.get(file)?;
        if facts.conflicted.contains(name) {
            return None;
        }
        facts.named.get(name)
    }
}

/// An unwrapped callable the file itself declares: the one kind of entry that carries the span
/// the identity is matched by. An `ImportForward`, a class, an unproven claim and a wrapper are
/// not.
fn is_own_declaration(target: &JsExportTarget) -> bool {
    matches!(target, JsExportTarget::VerifiedLocal { .. })
}
