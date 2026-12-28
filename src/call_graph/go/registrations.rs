//! Go functions that a value hands on: `C{Run: serve}`, `c.Run = serve`, `use(serve)` (P5 S2).

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId, RegistrationRecord, RegistrationSite};
use std::collections::{BTreeMap, BTreeSet};

impl CallGraph {
    pub(in crate::call_graph) fn clear_go_registrations(&mut self) {
        self.go_registrations.clear();
        self.go_registration_shadowed_skips = 0;
        self.go_registration_ambiguous_owner_skips = 0;
        self.go_registration_unknown_owner_recorded = 0;
        self.go_bare_value_ref_ambiguous = 0;
    }

    /// P5 S2: scan `files` for recognized Go function-value registrations
    /// (composite-literal keyed field, field assignment, bare call argument)
    /// and record them in `go_registrations`. Whole-program derived (needs
    /// declaration snapshots already applied by `apply_go_interface_dispatch`,
    /// and target resolution needs the complete `functions`/`method_owners`
    /// index) — clears and recomputes from
    /// scratch, never incrementally patched.
    ///
    /// Walks `parsed.all_functions()` per file (the same per-function
    /// iteration convention Phase 1/2 and `apply_go_embedding_promotion` use)
    /// so `caller_id` falls out naturally — no line-based `enclosing_function`
    /// lookup (spec: prefer the existing per-function extraction convention).
    pub fn apply_go_registrations(&mut self, files: &BTreeMap<String, ParsedFile>) {
        self.clear_go_registrations();
        if !files
            .values()
            .any(|p| p.language == crate::languages::Language::Go)
        {
            return;
        }
        for (file_path, parsed) in files {
            if parsed.language != crate::languages::Language::Go {
                continue;
            }
            for func_node in parsed.all_functions() {
                let func_name = match parsed.language.function_name(&func_node) {
                    Some(n) => parsed.node_text(&n).to_string(),
                    None => continue,
                };
                let (start, end) = parsed.node_line_range(&func_node);
                let caller_id = FunctionId {
                    file: file_path.clone(),
                    name: func_name,
                    start_line: start,
                    end_line: end,
                };
                let all_lines: BTreeSet<usize> = (start..=end).collect();
                for cand in parsed.go_registration_candidates(&func_node, &all_lines) {
                    self.apply_go_registration_candidate(parsed, &func_node, &caller_id, cand);
                }
            }
        }
    }

    /// Resolve one P5 field key against all visible declaration snapshots.
    /// `Err` means the owner itself is unknown (composite literals retain the
    /// legacy nav-only fallback); `Ok(None)` means a known owner whose visible
    /// field cannot be proven func-typed and must not register.
    fn go_func_field_key(
        &self,
        owner_type_text: &str,
        caller_file: &str,
        field_name: &str,
    ) -> Result<Option<(crate::resolution::GoOwnerIdentity, String)>, ()> {
        let owner = crate::resolution::resolve_go_owner_identity(
            owner_type_text,
            caller_file,
            &self.imports,
            &self.go_package_basenames,
            &self.go_file_profiles,
        )
        .ok_or(())?;
        let Some(declarations) = self.go_field_types.get(&owner) else {
            return Err(());
        };
        let selected = crate::resolution::go::owner_partition::select_struct_field(
            &owner,
            caller_file,
            owner_type_text,
            field_name,
            declarations,
            &self.go_file_profiles,
        );
        Ok(selected
            .value
            .as_deref()
            .is_some_and(|ty| self.go_field_type_is_func(&owner, ty))
            .then(|| (owner, field_name.to_string())))
    }

    /// One raw S2 candidate -> zero or one `RegistrationRecord`, applying the
    /// shared gates (target resolution, shadow check) and the per-form owner
    /// recovery / field-typing gate.
    fn apply_go_registration_candidate(
        &mut self,
        parsed: &ParsedFile,
        func_node: &tree_sitter::Node,
        caller_id: &FunctionId,
        cand: crate::ast::GoRegistrationCandidate,
    ) {
        use crate::ast::GoRegistrationForm;
        use crate::resolution::resolve_go_bare_value_ref;

        // Shared gate (ALL forms): the value must resolve to a known in-repo
        // free function via same-package/import helpers (never bare
        // cross-package matching), and must not be shadowed by a local
        // binding in the enclosing function (checked with the SAME Go
        // binding machinery `receiver_type_in_fn` uses for receiver recovery,
        // src/ast/receiver_typing.rs — a real local-binding check, not a same-file/package
        // substitute; spec-review MAJOR).
        let Some(target) = resolve_go_bare_value_ref(
            &self.functions,
            &self.method_owners,
            &self.go_file_profiles,
            &mut self.go_bare_value_ref_ambiguous,
            &caller_id.file,
            &cand.value_name,
        ) else {
            return;
        };
        let (_, binding_count) = parsed.receiver_type_in_fn(
            func_node,
            &cand.value_name,
            cand.line,
            cand.start_byte,
            true,
        );
        if binding_count > 0 {
            self.go_registration_shadowed_skips += 1;
            return;
        }

        let site = RegistrationSite {
            file: caller_id.file.clone(),
            line: cand.line,
            start_byte: cand.start_byte,
            end_byte: cand.end_byte,
        };

        let field_key = match &cand.form {
            GoRegistrationForm::CompositeLiteralField {
                struct_type_text,
                field_name,
            } => match self.go_func_field_key(struct_type_text, &caller_id.file, field_name) {
                Ok(Some(key)) => Some(key),
                Ok(None) => return,
                Err(()) => {
                    // Unknown/ambiguous struct: fall back to recording WITHOUT
                    // a field key (nav-only, never feeds S3).
                    self.go_registration_unknown_owner_recorded += 1;
                    None
                }
            },
            GoRegistrationForm::FieldAssignment {
                operand_name,
                field_name,
                assign_line,
                assign_start_byte,
            } => {
                let (type_found, op_bindings) = parsed.receiver_type_in_fn(
                    func_node,
                    operand_name,
                    *assign_line,
                    *assign_start_byte,
                    true,
                );
                let Some((operand_type, _)) = type_found else {
                    self.go_registration_ambiguous_owner_skips += 1;
                    return;
                };
                if op_bindings != 1 {
                    self.go_registration_ambiguous_owner_skips += 1;
                    return;
                }
                match self.go_func_field_key(&operand_type, &caller_id.file, field_name) {
                    Ok(Some(key)) => Some(key),
                    _ => {
                        self.go_registration_ambiguous_owner_skips += 1;
                        return;
                    }
                }
            }
            GoRegistrationForm::CallArgument => None,
        };

        self.go_registrations.insert(RegistrationRecord {
            enclosing: caller_id.clone(),
            target,
            site,
            field_key,
        });
    }
}
