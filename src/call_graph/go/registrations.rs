//! Go functions that are handed on, not called: `C{Run: serve}`, `c.Run = serve`, `use(serve)`,
//! `[]F{serve}`, `var run = serve`, with `pkg.Serve` for `serve` as well (P5 S2, #1326).

use super::binding_memo::{NameMemo, NamesAt};
use super::import_index::{dir_of, go_reads, GoMemberKind};
use crate::ast::go::qualifier_scope::GoBindingKind;
use crate::ast::go::registration::{GoLiteralOwner, GoRegistrationCandidate, GoRegistrationForm};
use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, FunctionId};
use crate::languages::Language;
use crate::resolution::go::build_profile::go_builds_together;
use crate::resolution::go::type_name::GoTypePackage;
use std::{cell::OnceCell, collections::BTreeMap};
use tree_sitter::Node;

/// The place of the name that hands a function on. The bytes keep two on one line apart.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub struct RegistrationSite {
    pub file: String,
    pub line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// One Go function that is handed on, as a value.
///
/// It is no `CallSite`: as one it would be a certain call. Navigation shows it as a
/// `callback_registration` edge (NameOnly, `NavigationIndex::build_resolved_call_edges`), and a
/// call through a function field reads `field_key`, and nothing else (`resolve_call_site_full`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct RegistrationRecord {
    /// The function around the place, or the value of a package-level `var` (`var cmd`), or the
    /// function literal in it. A value without a call is no caller of the graph otherwise.
    pub enclosing: FunctionId,
    pub target: FunctionId,
    pub site: RegistrationSite,
    /// The function field that a call may read the target from. Only `T{Run: serve}` and
    /// `t.Run = serve` in a declared function have one, and only if the owner is known.
    pub field_key: Option<(crate::resolution::GoOwnerIdentity, String)>,
    /// The name of the field, for the reader of the row. No call reads it.
    pub field: Option<String>,
}

/// Where a registration stands.
struct Registrar<'a, 'memo> {
    parsed: &'a ParsedFile,
    id: FunctionId,
    node: Node<'a>,
    names: &'memo OnceCell<NameMemo<'a>>,
    /// A declared function. In a package-level `var` no registration is a target of a call.
    declared: bool,
}

impl CallGraph {
    pub(in crate::call_graph) fn clear_go_registrations(&mut self) {
        self.go_registrations.clear();
        self.go_registration_shadowed_skips = 0;
        self.go_registration_ambiguous_owner_skips = 0;
        self.go_registration_unknown_owner_recorded = 0;
        self.go_bare_value_ref_ambiguous = 0;
    }

    /// Records the functions that the declared functions and the package-level `var` values of
    /// `files` hand on. Needs the whole program (declarations, import facts, the function table), so
    /// every build computes the records anew.
    pub fn apply_go_registrations(&mut self, files: &BTreeMap<String, ParsedFile>) {
        self.clear_go_registrations();
        for (file, parsed) in files.iter().filter(|(_, p)| p.language == Language::Go) {
            let names = OnceCell::new();
            for node in parsed.all_functions() {
                if parsed.language.function_name(&node).is_some() {
                    self.apply_go_function_registrar(parsed, file, node, &names, true);
                }
            }
            for node in parsed.go_package_literals() {
                self.apply_go_function_registrar(parsed, file, node, &names, false);
            }
            for (value, name) in parsed.go_package_values() {
                let (start_line, end_line) = parsed.node_line_range(&value);
                let id = FunctionId {
                    file: file.clone(),
                    name,
                    start_line,
                    end_line,
                };
                self.apply_go_registrar(&Registrar {
                    parsed,
                    id,
                    node: value,
                    names: &names,
                    declared: false,
                });
            }
        }
    }

    fn apply_go_function_registrar<'a>(
        &mut self,
        parsed: &'a ParsedFile,
        file: &str,
        node: Node<'a>,
        names: &OnceCell<NameMemo<'a>>,
        declared: bool,
    ) {
        let Some(id) = crate::anon_owner::identity(parsed, &node, file) else {
            return;
        };
        self.apply_go_registrar(&Registrar {
            parsed,
            id,
            node,
            names,
            declared,
        });
    }

    fn apply_go_registrar(&mut self, registrar: &Registrar<'_, '_>) {
        let mut candidates = registrar.parsed.go_registration_candidates(&registrar.node);
        candidates.sort_unstable_by_key(|candidate| candidate.start_byte);
        for candidate in candidates {
            self.apply_go_registration_candidate(registrar, candidate);
        }
    }

    /// The name of the field that the registration at this place hands `target` to.
    pub(crate) fn go_registered_field(
        &self,
        enclosing: &FunctionId,
        target: &FunctionId,
        span: (usize, usize),
    ) -> Option<&str> {
        // The records are sorted by these parts first.
        let first = RegistrationRecord {
            enclosing: enclosing.clone(),
            target: target.clone(),
            site: RegistrationSite::default(),
            field_key: None,
            field: None,
        };
        let at = |r: &RegistrationRecord| (r.site.start_byte, r.site.end_byte);
        self.go_registrations
            .range(first..)
            .take_while(|r| r.enclosing == *enclosing && r.target == *target)
            .find(|r| at(r) == span)?
            .field
            .as_deref()
    }

    /// Resolve one P5 field key against all visible declaration snapshots.
    /// `Err` means the owner is unknown. `Ok(None)` means the owner is known and the field
    /// cannot be proven func-typed.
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

    /// The function that `package.name` means in `file`: exactly one, in a package of the
    /// repository that an import of the file binds.
    fn go_imported_function(&self, file: &str, package: &str, name: &str) -> Option<FunctionId> {
        let free = self.functions.get(name)?.iter();
        let mut free = free
            .filter(|id| !self.method_owners.contains_key(id))
            .peekable();
        free.peek()?;
        let GoTypePackage::Package { dir, clause } = self.go_type_names().package_of(file, package)
        else {
            return None;
        };
        let own = self.go_file_profiles.get(file)?;
        let mut visible = free.filter(|id| {
            dir_of(&id.file) == dir
                && go_reads(super::import_index::base_of(&id.file))
                && self.go_file_profiles.get(&id.file).is_some_and(|profile| {
                    !profile.is_test_file
                        && profile.package_clause == clause
                        && go_builds_together(own, profile)
                })
        });
        let target = visible.next()?.clone();
        visible.next().is_none().then_some(target)
    }

    /// Use a struct declaration when available. For an unread qualified type, an exported key
    /// can be a field if it does not name a variable or constant here.
    fn go_key_is_field(
        &self,
        file: &str,
        type_name: &str,
        name: &str,
        key_is_local: impl FnOnce() -> bool,
    ) -> bool {
        let clause = |file| Some(self.go_file_profiles.get(file)?.package_clause.clone());
        let (package_dir, package_clause, type_name) = match type_name.rsplit_once('.') {
            None => (Some(dir_of(file).to_string()), clause(file), type_name),
            Some((package, type_name)) => match self.go_type_names().package_of(file, package) {
                GoTypePackage::Package { dir, clause } => (Some(dir), Some(clause), type_name),
                _ => {
                    return name.starts_with(char::is_uppercase)
                        && !key_is_local()
                        && !self
                            .go_import_facts
                            .index
                            .package_files(file)
                            .any(|sibling| {
                                sibling.members.iter().any(|member| {
                                    member.name == name
                                        && matches!(
                                            member.kind,
                                            GoMemberKind::Var | GoMemberKind::Const
                                        )
                                })
                            });
                }
            },
        };
        let (Some(package_dir), Some(package_clause)) = (package_dir, package_clause) else {
            return false;
        };
        self.go_field_types
            .contains_key(&crate::resolution::GoOwnerIdentity {
                package_dir,
                package_clause,
                name: type_name.to_string(),
            })
    }

    /// Records the candidate if its name is a function here and not a local.
    fn apply_go_registration_candidate(
        &mut self,
        registrar: &Registrar<'_, '_>,
        candidate: GoRegistrationCandidate,
    ) {
        let Registrar { parsed, id, .. } = registrar;
        let file = &id.file;
        let name = &candidate.value_name;
        let target = match &candidate.package {
            Some(package) => self.go_imported_function(file, package, name),
            None => crate::resolution::resolve_go_bare_value_ref(
                &self.functions,
                &self.method_owners,
                &self.go_file_profiles,
                &mut self.go_bare_value_ref_ambiguous,
                file,
                name,
            ),
        };
        let Some(target) = target else { return };
        let names = registrar.names.get_or_init(|| NameMemo::new(parsed));
        // The value, its literal's type and its key share a scope.
        let binding_at_site = |name: &str| names.binding(name, candidate.start_byte);
        let first = candidate.package.as_deref().unwrap_or(name);
        let binding = binding_at_site(first);
        let unknown = matches!(binding.kind, GoBindingKind::Unknown(_));
        // In a file that cannot be read exactly the older search decides.
        let seen = || {
            let (line, byte) = (candidate.line, candidate.start_byte);
            parsed.receiver_type_in_fn(&registrar.node, first, line, byte, true)
        };
        if binding.is_local() || unknown && seen().1 > 0 {
            self.go_registration_shadowed_skips += 1;
            return;
        }
        if candidate.package.is_some()
            && !matches!(
                binding.kind,
                GoBindingKind::ImportAlias(_) | GoBindingKind::ImportDefault(_)
            )
        {
            return;
        }
        let mut field = None;
        let mut field_key = None;
        match &candidate.form {
            GoRegistrationForm::LiteralKey {
                name,
                owner,
                written_type,
            } => {
                let local_owner = matches!(owner, GoLiteralOwner::Named(ty) if !ty.contains('.') && binding_at_site(ty).is_local());
                let written_type = written_type.as_deref().filter(|_| registrar.declared);
                match written_type.filter(|_| !local_owner) {
                    Some(ty) => match self.go_func_field_key(ty, file, name) {
                        Ok(None) if unknown => return,
                        Ok(key) => field_key = key,
                        Err(()) => self.go_registration_unknown_owner_recorded += 1,
                    },
                    None if unknown => return,
                    None => {}
                }
                let is_field = match owner {
                    GoLiteralOwner::Named(ty) => {
                        !local_owner
                            && self.go_key_is_field(file, ty, name, || {
                                binding_at_site(name).is_local()
                            })
                    }
                    GoLiteralOwner::InlineStruct => true,
                    GoLiteralOwner::Other => false,
                };
                field = is_field.then(|| name.clone());
            }
            GoRegistrationForm::FieldAssignment {
                operand_name,
                field_name,
                assign_line,
                assign_start_byte,
            } => {
                if unknown && !registrar.declared {
                    return;
                }
                let key = match parsed.receiver_type_in_fn(
                    &registrar.node,
                    operand_name,
                    *assign_line,
                    *assign_start_byte,
                    true,
                ) {
                    (Some((owner, _)), 1) => self.go_func_field_key(&owner, file, field_name),
                    _ => Err(()),
                };
                let Ok(Some(key)) = key else {
                    self.go_registration_ambiguous_owner_skips += 1;
                    return;
                };
                field_key = registrar.declared.then_some(key);
                field = Some(field_name.clone());
            }
            GoRegistrationForm::BareArgument if registrar.declared => {}
            GoRegistrationForm::BareArgument | GoRegistrationForm::Unnamed => {
                if unknown {
                    return;
                }
            }
        }
        self.go_registrations.insert(RegistrationRecord {
            enclosing: id.clone(),
            target,
            site: RegistrationSite {
                file: file.clone(),
                line: candidate.line,
                start_byte: candidate.start_byte,
                end_byte: candidate.end_byte,
            },
            field_key,
            field,
        });
    }
}
