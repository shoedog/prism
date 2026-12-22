//! The class of a Go `q.F()` site under the identity cut (go-calls slice 1, rule 6d.1,
//! steps 1 to 4; issue #1088). PR 1b computes the class and counts it; no rung applies it
//! yet (PR 1c). The class reads only serialized state: the `CallGraph`'s import facts
//! (`go_import_facts`), its function table and the legacy import map.
//!
//! 1. ENTRY: a local declaration of `q` at the site keeps today's outcome (`Shadowed`); a
//!    package-level declaration or no binding at all is no import (`NotImport`).
//! 2. SPEC: an alias binds `q`; a readable default spec binds it when some directory of its
//!    lookup holds a file the caller can see with package clause `q` (the path's last
//!    segment is never read). `import "C"` is the cgo pseudo package. An escaped alias
//!    literal is unreadable. No spec binds `q`: the legacy map's entry for `q` drops the
//!    site, else it is no import call.
//! 3. CANDIDATES: per binding spec and directory, the functions named F without receiver
//!    in the files the caller can see (clause `q` only, for a default spec).
//! 4. GRADE: Exact (one spec, an IDENTITY lookup of one directory, one candidate, nothing
//!    else in doubt), Pool (the same with two or more candidates), NameOnly with reasons,
//!    or a drop.
//!
//! The class is computed only over a complete repository load (review round 2, closed by
//! construction): a build without the loader's inventory or over a subset of its files (every
//! review build, scoped or not, and every direct subset) gives every site
//! `Unknown(partial_build)`. Over a full load, a loss the loader recorded under the module root
//! of an import path the site's binding or candidate default specs name (any kind and name,
//! `repo_loader/go_inventory.rs`) gives `Unknown(inventory_incomplete)`, and a visible file
//! with a parse error `Unknown(target_parse_error)`.
//!
//! The class covers CALLS only (`q.F(..)` sites); qualified type keys (`q.T` in a type
//! position) are classified by slice 1c.

use crate::call_graph::go::import_index::{base_of, dir_of, GoLookupKind, GoMemberKind};
use crate::call_graph::go::import_sites::{GoSiteBinding, GoStoredName};
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use std::collections::BTreeSet;

/// Why a site that entered the rung drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoImportDrop {
    /// `C.F()` with `import "C"`.
    PseudoC,
    /// An alias spec whose literal holds an escape.
    SpecUnreadable,
    /// No spec binds `q`, while the legacy map has an entry for it.
    NoBinder,
    /// A binding spec names no repository directory.
    External,
    /// The directories declare `F` only as a package-level `var`, `const` or `type`.
    MemberIs(GoMemberKind),
    /// No declaration of `F` among the files the caller can see.
    MemberNotFound,
}

/// The rule's answer for one site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoImportOutcome {
    /// The qualifier is a local at the site (named by kind): not in the rung.
    Shadowed(String),
    /// Not an import call (a package-level declaration, nothing binds `q`, or no spec binds it).
    NotImport(&'static str),
    Exact,
    /// One spec, one directory, two or more function declarations.
    Pool,
    NameOnly,
    Drop(GoImportDrop),
    /// No definitive class, today's outcome stands: a partial build (`partial_build`), a loss
    /// under the module root of a named import path (`inventory_incomplete`), a visible file
    /// with a parse error (`target_parse_error`).
    Unknown(&'static str),
}

/// The class of a site, with what the trace counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoImportClass {
    pub(crate) outcome: GoImportOutcome,
    /// NameOnly reasons, sorted, then `several_declarations` when there are two or more.
    pub(crate) reasons: Vec<&'static str>,
    /// Candidate functions (Exact: one; Pool and NameOnly: every one), sorted.
    pub(crate) targets: Vec<FunctionId>,
    /// The directories of the binding specs' lookups.
    pub(crate) dirs: Vec<String>,
    /// For a `MemberNotFound` drop: `F` is declared only in `_test.go` files of those
    /// directories that the caller cannot see.
    pub(crate) member_test_only: bool,
    /// For an `External` drop: some function named `F` exists in the repository.
    pub(crate) name_in_repository: bool,
    /// For `Unknown(inventory_incomplete)`: every covering loss is a type-known non-Go file
    /// (`GoInventoryLoss::type_known_non_go`).
    pub(crate) type_known_losses_only: bool,
}

impl GoImportClass {
    fn of(outcome: GoImportOutcome) -> Self {
        Self {
            outcome,
            reasons: Vec::new(),
            targets: Vec::new(),
            dirs: Vec::new(),
            member_test_only: false,
            name_in_repository: false,
            type_known_losses_only: false,
        }
    }

    /// `exact`, `pool`, `nameonly`, `drop`, `shadowed` or `not_import`.
    #[cfg_attr(not(test), allow(dead_code))] // the row tests read it; PR 1c's route will
    pub(crate) fn outcome_label(&self) -> &'static str {
        match self.outcome {
            GoImportOutcome::Shadowed(_) => "shadowed",
            GoImportOutcome::NotImport(_) => "not_import",
            GoImportOutcome::Exact => "exact",
            GoImportOutcome::Pool => "pool",
            GoImportOutcome::NameOnly => "nameonly",
            GoImportOutcome::Drop(_) => "drop",
            GoImportOutcome::Unknown(_) => "unknown",
        }
    }

    /// NameOnly: the reasons joined by `+`; a drop: `DropReason[:detail]`; Unknown: its
    /// reason; else empty.
    pub(crate) fn reason_label(&self) -> String {
        match self.outcome {
            GoImportOutcome::Unknown(reason) => reason.into(),
            GoImportOutcome::NameOnly => self.reasons.join("+"),
            GoImportOutcome::Drop(drop) => match drop {
                GoImportDrop::PseudoC => "ImportExternal:pseudo_c".into(),
                GoImportDrop::SpecUnreadable => "ImportExternal:spec_unreadable".into(),
                GoImportDrop::NoBinder => "ImportExternal:no_binder".into(),
                GoImportDrop::External => "ImportExternal".into(),
                GoImportDrop::MemberIs(kind) => format!("UnknownName:member_is_{}", kind.as_str()),
                GoImportDrop::MemberNotFound => "UnknownName:member_not_found".into(),
            },
            _ => String::new(),
        }
    }
}

/// `file:line:name`, the order of the reference model.
fn target_key(file: &str, line: usize, name: &str) -> String {
    format!("{file}:{line}:{name}")
}

fn join(dir: &str, base: &str) -> String {
    if dir.is_empty() {
        base.to_string()
    } else {
        format!("{dir}/{base}")
    }
}

impl CallGraph {
    /// The identity cut's class of `site`; `None` when the site is not a Go `q.F(..)` with a
    /// bare identifier qualifier (or the facts were not computed for this graph).
    pub(crate) fn go_import_class(&self, site: &CallSite) -> Option<GoImportClass> {
        let facts = &self.go_import_facts;
        let binding = facts.site_binding(site)?;
        let q = site.qualifier.as_deref()?;
        let name = site.callee_name.as_str();
        let caller = site.caller.file.as_str();
        let specs = &facts.files.get(caller)?.specs;
        let index = &facts.index;
        if !index.full {
            return Some(GoImportClass::of(GoImportOutcome::Unknown("partial_build")));
        }
        let caller_clause = self.go_caller_clause(caller);
        let caller_clause = caller_clause.as_deref();
        let pseudo_c = || q == "C" && specs.iter().any(|s| s.is_pseudo_c());
        let mut unknown = false;
        // (spec path, aliased); `None` path: unreadable alias literal.
        let mut binders: Vec<(Option<&str>, bool)> = Vec::new();
        let defaults: &[usize] = match binding {
            GoSiteBinding::Local(kind) => {
                return Some(GoImportClass::of(GoImportOutcome::Shadowed(kind.clone())))
            }
            GoSiteBinding::PackageLevel => {
                return Some(GoImportClass::of(GoImportOutcome::NotImport(
                    "package_level",
                )))
            }
            GoSiteBinding::Unresolved => {
                return Some(GoImportClass::of(GoImportOutcome::NotImport("unresolved")))
            }
            GoSiteBinding::Alias(n) => {
                binders.push((specs.get(*n)?.path.as_deref(), true));
                &[]
            }
            GoSiteBinding::Default(list) => list,
            GoSiteBinding::Unknown {
                aliases, defaults, ..
            } => {
                unknown = true;
                for n in aliases {
                    binders.push((specs.get(*n)?.path.as_deref(), true));
                }
                if aliases.is_empty() {
                    defaults
                } else {
                    &[]
                }
            }
        };
        if binders.is_empty() && pseudo_c() {
            return Some(GoImportClass::of(GoImportOutcome::Drop(
                GoImportDrop::PseudoC,
            )));
        }
        if matches!(binders.first(), Some((None, _))) {
            return Some(GoImportClass::of(GoImportOutcome::Drop(
                GoImportDrop::SpecUnreadable,
            )));
        }
        // Every import path the site may bind: the binding specs and the readable default
        // specs (before any witness is read).
        let named = binders.iter().filter_map(|(path, _)| *path).chain(
            defaults
                .iter()
                .filter_map(|n| specs.get(*n))
                .filter(|spec| spec.name == GoStoredName::Default)
                .filter_map(|spec| spec.path.as_deref())
                .filter(|path| *path != "C"),
        );
        let mut covered: Option<bool> = None;
        for path in named {
            if let Some(type_known) = index.losses_covering(path) {
                covered = Some(covered.unwrap_or(true) && type_known);
            }
        }
        if let Some(type_known_only) = covered {
            let mut class = GoImportClass::of(GoImportOutcome::Unknown("inventory_incomplete"));
            class.type_known_losses_only = type_known_only;
            return Some(class);
        }
        for n in defaults {
            let Some(path) = specs.get(*n).and_then(|s| s.path.as_deref()) else {
                continue;
            };
            if path == "C" || specs[*n].name != GoStoredName::Default {
                continue;
            }
            match self.go_default_spec_witness(path, caller, caller_clause, q) {
                Witness::Binds => binders.push((Some(path), false)),
                // A damaged file may carry the clause `q`.
                Witness::Unseen(reason) => {
                    return Some(GoImportClass::of(GoImportOutcome::Unknown(reason)))
                }
                Witness::None => {}
            }
        }
        if binders.is_empty() {
            let legacy = self
                .imports
                .get(caller)
                .is_some_and(|map| map.contains_key(q));
            return Some(GoImportClass::of(if legacy {
                GoImportOutcome::Drop(GoImportDrop::NoBinder)
            } else {
                GoImportOutcome::NotImport("no_binder")
            }));
        }
        Some(self.grade(&binders, caller, caller_clause, q, name, unknown))
    }

    /// Steps 3 and 4 over the binding specs.
    fn grade(
        &self,
        binders: &[(Option<&str>, bool)],
        caller: &str,
        caller_clause: Option<&str>,
        q: &str,
        name: &str,
        unknown: bool,
    ) -> GoImportClass {
        let index = &self.go_import_facts.index;
        let mut funcs: BTreeSet<(String, FunctionId)> = BTreeSet::new();
        let mut others: BTreeSet<(String, GoMemberKind)> = BTreeSet::new();
        let mut why: BTreeSet<&'static str> = BTreeSet::new();
        let mut all_dirs = Vec::new();
        let mut named = false;
        let mut incomplete: BTreeSet<&'static str> = BTreeSet::new();
        for (path, aliased) in binders {
            let lookup = index.lookup(path.unwrap_or_default());
            if lookup.kind == GoLookupKind::None {
                let mut class = GoImportClass::of(GoImportOutcome::Drop(GoImportDrop::External));
                class.name_in_repository = self
                    .functions
                    .get(name)
                    .is_some_and(|ids| ids.iter().any(|id| !self.method_owners.contains_key(id)));
                return class;
            }
            named |= lookup.kind == GoLookupKind::Named;
            for dir in &lookup.dirs {
                all_dirs.push(dir.clone());
                for file in index.visible(dir, caller, caller_clause) {
                    if file.parse_error {
                        incomplete.insert("target_parse_error");
                    }
                    if !aliased && file.clause.as_deref() != Some(q) {
                        if !file.is_test() {
                            why.insert("clause_mixed");
                        }
                        continue;
                    }
                    let path = join(dir, &file.base);
                    for id in self.functions.get(name).into_iter().flatten() {
                        if id.file == path && !self.method_owners.contains_key(id) {
                            funcs.insert((target_key(&id.file, id.start_line, name), id.clone()));
                        }
                    }
                    for member in file.members.iter().filter(|m| m.name == name) {
                        others.insert((target_key(&path, member.line, name), member.kind));
                    }
                }
            }
        }
        let mut class = GoImportClass::of(GoImportOutcome::Exact);
        class.dirs = all_dirs;
        if let Some(reason) = incomplete.into_iter().next() {
            class.outcome = GoImportOutcome::Unknown(reason);
            return class;
        }
        if funcs.is_empty() {
            class.outcome = GoImportOutcome::Drop(match others.iter().next() {
                Some((_, kind)) => GoImportDrop::MemberIs(*kind),
                None => GoImportDrop::MemberNotFound,
            });
            class.member_test_only = others.is_empty()
                && self.functions.get(name).is_some_and(|ids| {
                    ids.iter().any(|id| {
                        id.file.ends_with("_test.go")
                            && !self.method_owners.contains_key(id)
                            && class.dirs.iter().any(|d| d == dir_of(&id.file))
                    })
                });
            return class;
        }
        if binders.len() > 1 {
            why.insert("two_specs");
        }
        if class.dirs.len() > 1 {
            why.insert("several_directories");
        }
        if named {
            why.insert("no_module_path");
        }
        if !others.is_empty() {
            why.insert("kind_conflict");
        }
        if unknown {
            why.insert("binding_unknown");
        }
        class.targets = funcs.into_iter().map(|(_, id)| id).collect();
        let several = class.targets.len() > 1;
        class.reasons = why.into_iter().collect();
        if several && class.reasons.is_empty() {
            class.outcome = GoImportOutcome::Pool;
        } else if several || !class.reasons.is_empty() {
            if several {
                class.reasons.push("several_declarations");
            }
            class.outcome = GoImportOutcome::NameOnly;
        }
        class
    }
}

/// Whether a readable default spec binds `q` at a caller.
enum Witness {
    /// A file the caller can see in a directory of the spec's lookup has package clause `q`.
    Binds,
    /// No such file, but a visible file with a parse error and no clause may be one.
    Unseen(&'static str),
    None,
}

impl CallGraph {
    /// The package clause of the Go file `caller`, from the index.
    fn go_caller_clause(&self, caller: &str) -> Option<String> {
        let facts = self.go_import_facts.index.dirs.get(dir_of(caller))?;
        facts
            .files
            .iter()
            .find(|f| f.base == base_of(caller))
            .and_then(|f| f.clause.clone())
    }

    fn go_default_spec_witness(
        &self,
        path: &str,
        caller: &str,
        caller_clause: Option<&str>,
        q: &str,
    ) -> Witness {
        let index = &self.go_import_facts.index;
        let lookup = index.lookup(path);
        let mut unseen = None;
        for dir in &lookup.dirs {
            let visible = index.visible(dir, caller, caller_clause);
            if visible.iter().any(|f| f.clause.as_deref() == Some(q)) {
                return Witness::Binds;
            }
            if visible.iter().any(|f| f.parse_error && f.clause.is_none()) {
                unseen.get_or_insert("target_parse_error");
            }
        }
        unseen.map_or(Witness::None, Witness::Unseen)
    }

    /// Whether the qualifier of `site` spells a name an import spec of its file binds in
    /// source: an explicit alias (whatever its literal), `C` for `import "C"`, or the package
    /// clause a readable default spec's directory witnesses. The census population of
    /// `shadowed_import_name`; the last path segment of a literal is never read.
    pub(crate) fn go_site_spells_import_name(&self, site: &CallSite) -> bool {
        let Some(q) = site.qualifier.as_deref() else {
            return false;
        };
        let caller = site.caller.file.as_str();
        let Some(file) = self.go_import_facts.files.get(caller) else {
            return false;
        };
        let caller_clause = self.go_caller_clause(caller);
        file.specs.iter().any(|spec| match &spec.name {
            GoStoredName::Alias(alias) => alias == q,
            GoStoredName::Default if spec.is_pseudo_c() => q == "C",
            GoStoredName::Default => spec.path.as_deref().is_some_and(|path| {
                matches!(
                    self.go_default_spec_witness(path, caller, caller_clause.as_deref(), q),
                    Witness::Binds
                )
            }),
            GoStoredName::Dot | GoStoredName::Blank => false,
        })
    }
}

#[cfg(test)]
#[path = "import_identity_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "import_identity_inputs_tests.rs"]
mod inputs_tests;

#[cfg(test)]
#[path = "import_identity_narrow_tests.rs"]
mod narrow_tests;
