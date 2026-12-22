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
    /// The inventory the class reads is incomplete where it matters (a `go.mod` or a
    /// directory the loader could not read, a skipped `.go` file in a lookup directory, a
    /// file a subset build did not load): no definitive class, today's outcome stands.
    #[allow(dead_code)] // RED stub: produced by the fix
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
        let caller_clause = index.dirs.get(dir_of(caller)).and_then(|d| {
            d.files
                .iter()
                .find(|f| f.base == base_of(caller))
                .and_then(|f| f.clause.clone())
        });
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
        for n in defaults {
            let Some(path) = specs.get(*n).and_then(|s| s.path.as_deref()) else {
                continue;
            };
            if path == "C" || specs[*n].name != GoStoredName::Default {
                continue;
            }
            let lookup = index.lookup(path);
            let witnessed = lookup.dirs.iter().any(|dir| {
                index
                    .visible(dir, caller, caller_clause)
                    .0
                    .iter()
                    .any(|f| f.clause.as_deref() == Some(q))
            });
            if witnessed {
                binders.push((Some(path), false));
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
                let (visible, skipped) = index.visible(dir, caller, caller_clause);
                if skipped {
                    why.insert("inventory_skipped");
                }
                for file in visible {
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

impl CallGraph {
    /// Whether the qualifier of `site` spells an import name of its file: the census
    /// population of `shadowed_import_name`.
    pub(crate) fn go_site_spells_import_name(&self, site: &CallSite) -> bool {
        let q = site.qualifier.as_deref().unwrap_or_default();
        self.imports
            .get(&site.caller.file)
            .is_some_and(|map| map.contains_key(q))
    }
}

#[cfg(test)]
#[path = "import_identity_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "import_identity_inputs_tests.rs"]
mod inputs_tests;
