//! PR 0x (#1088): a Go bare call never leaves the caller's package.
//!
//! Go looks an unqualified identifier up in the blocks around it: the function's own scopes,
//! the file block (imports), the package block and the universe block (builtins such as
//! `new`). Another package's declarations are never in scope under their bare name; they are
//! reached through a qualified identifier `p.F`, which binds on an earlier rung, or through a
//! dot import (`import . "p"`), which puts p's EXPORTED names into the importing file's block.
//!
//! The hook runs after R4 (same file) and R4.5 (same directory, filtered by the file names Go
//! reads (`declares_for`), package clause, build constraints and `_test.go` visibility) found no function of the name in the caller's
//! package. Certificate for the drop: the caller is a Go file and either the name is
//! unexported (its first letter is not upper case), so no dot import can supply it, or the
//! graph proves it collected the caller file's dot-import facts
//! (`go_dot_import_facts_files`) and the file has no dot import. A lightweight graph
//! (`build_skeleton`, `build_direct_subset`, after `remove_files` or `merge`) holds no such
//! proof, so an exported name keeps the earlier route there. Then the call names a local value, a parameter, a builtin, a conversion or a
//! function value, never a function of another package, and the repository-wide rung (R5,
//! `free_single` / `free_multi`) must not bind it. Otherwise the site keeps the earlier route.
//!
//! The hook acts only when the free pool holds a Go function (necessarily of another package
//! here). A pool of other-language functions keeps the earlier route, where the family filter
//! already drops it, so `go_bare_call_outside_package_drop` counts exactly the sites this rule
//! changes.

use crate::call_graph::go::import_index::{base_of, dir_of, go_reads};
use crate::call_graph::{CallGraph, FunctionId};
use crate::languages::Language;
use crate::resolution::{DropReason, ResolutionOutcome, ResolutionTelemetry};

impl CallGraph {
    /// Called after R4 and R4.5 found no function of `name` in the caller's package; `free`
    /// is the repository-wide free pool R5 would bind. `Some` is the drop; `None` keeps the
    /// earlier route (R5): for a pool with no Go function, or a name a dot import of the
    /// caller's file may supply.
    pub(crate) fn go_bare_call_outside_package(
        &self,
        caller_file: &str,
        name: &str,
        free: &[&FunctionId],
    ) -> Option<ResolutionOutcome<'_>> {
        let go_candidate = free
            .iter()
            .any(|f| Language::from_path(&f.file) == Some(Language::Go));
        let dot_import = self
            .go_dot_import_facts_files
            .contains(caller_file)
            .then(|| self.go_dot_import_files.contains(caller_file));
        if !go_candidate || dot_import_may_supply(dot_import, name) {
            return None;
        }
        let telemetry = ResolutionTelemetry {
            go_bare_call_outside_package_drop: 1,
            ..ResolutionTelemetry::default()
        };
        Some(ResolutionOutcome::dropped_with_telemetry(
            DropReason::UnknownName,
            telemetry,
        ))
    }
}

/// Whether `file` stands beside the Go file `caller` as a candidate for a bare name: it lies in
/// the same directory and is no Go file Go ignores (`_x.go`, `.x.go`: no part of the package).
/// A caller Go itself ignores is built from files named by hand, so there every file counts. A
/// file of another language stays; the family filter judges it.
pub(crate) fn declares_for(caller: &str, file: &str) -> bool {
    let ignored = |path: &str| path.ends_with(".go") && !go_reads(base_of(path));
    dir_of(file) == dir_of(caller) && (!ignored(file) || ignored(caller))
}

/// A dot import supplies exported names only (Go spec, "Import declarations" and "Exported
/// identifiers": the first character is a Unicode upper case letter). `char::is_uppercase`
/// also accepts `Other_Uppercase` characters, which cannot begin a Go identifier, so it never
/// answers "cannot supply" for a name Go would export. `dot_import` is the caller file's
/// collected fact (`Some(has_dot_import)`), or `None` when the graph holds no proof that it was
/// collected; only `Some(false)` rules a dot import out.
fn dot_import_may_supply(dot_import: Option<bool>, name: &str) -> bool {
    dot_import != Some(false) && name.chars().next().is_some_and(char::is_uppercase)
}

#[cfg(test)]
mod tests {
    use super::dot_import_may_supply;

    #[test]
    fn only_an_exported_name_in_a_dot_import_file_may_come_from_it() {
        assert!(dot_import_may_supply(Some(true), "Helper"));
        assert!(dot_import_may_supply(Some(true), "Ñame"));
        assert!(!dot_import_may_supply(Some(true), "helper"));
        assert!(!dot_import_may_supply(Some(true), "_Helper"));
        assert!(!dot_import_may_supply(Some(true), "ñame"));
        assert!(!dot_import_may_supply(Some(true), ""));
        assert!(!dot_import_may_supply(Some(false), "Helper"));
        // No proof the facts were collected: an exported name may still be dot-imported.
        assert!(dot_import_may_supply(None, "Helper"));
        assert!(!dot_import_may_supply(None, "helper"));
    }
}
