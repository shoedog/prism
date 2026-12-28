//! The class of a Go `q.F()` site under the identity cut (go-calls slice 1, rule 6d.1,
//! steps 1 to 4; issue #1088). `import_route.rs` turns the class into edges. The class reads
//! only serialized state: the `CallGraph`'s import facts
//! (`go_import_facts`), its function table and the legacy import map.
//!
//! 1. ENTRY: a local declaration of `q` at the site is no import (`Shadowed`); a
//!    package-level declaration or no binding at all is no import (`NotImport`).
//! 2. SPEC: an alias binds `q`; a readable default spec binds it when some directory of its
//!    lookup holds a file the caller can see with package clause `q` (the path's last
//!    segment is never read). `import "C"` is the cgo pseudo package. No spec binds `q`: the
//!    legacy map's entry for `q` drops the site, else it is no import call.
//! 3. CANDIDATES: per binding spec and directory, the functions named F without receiver
//!    in the files the caller can see (clause `q` only, for a default spec), without the
//!    files no build compiles together with the caller's (`go_package_files`).
//! 4. GRADE: Exact (one spec, an IDENTITY lookup of one directory, one candidate, nothing
//!    else in doubt), Pool (the same with two or more candidates), NameOnly with reasons,
//!    or a drop.
//!
//! A definitive class (`Exact`, `Pool`, any `Drop`) stands only when every premise of
//! `CallGraph::go_unproved_premise` is proved; otherwise it is `Unknown(<first unproved
//! premise>)`: nothing is Exact and nothing is removed. That function is the closed list.
//!
//! The class covers CALLS only (`q.F(..)` sites); qualified type keys (`q.T` in a type
//! position) keep their own lookup.

use super::build_profile::go_builds_together;
use crate::call_graph::go::import_index::{
    dir_of, plain_import_path, GoCoverage, GoInventoryFile, GoLookupKind, GoMemberKind,
};
use crate::call_graph::go::import_sites::{GoFileDefaults, GoSiteBinding, GoStoredName};
use crate::call_graph::{CallGraph, CallSite, FunctionId};
use std::collections::BTreeSet;

/// Why a site that entered the rung drops.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoImportDrop {
    /// `C.F()` with `import "C"`.
    PseudoC,
    /// No spec binds `q`, while the legacy map has an entry for it.
    NoBinder,
    /// A binding spec names no repository directory.
    External,
    /// Only a file outside the graph declares `F` (one a review did not load).
    OutsideGraph,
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
    /// One spec, one directory, two or more function declarations: build alternatives.
    Pool,
    NameOnly,
    Drop(GoImportDrop),
    /// No definitive class: the first unproved premise
    /// (`CallGraph::go_unproved_premise`).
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

    /// Whether the targets are several declarations of one proved directory: each build
    /// compiles one of them, also when a clause or a variable of the name adds a doubt.
    pub(super) fn is_build_alternatives(&self) -> bool {
        let other = |why: &&str| matches!(*why, "no_module_path" | "binding_unknown");
        self.targets.len() > 1 && self.dirs.len() == 1 && !self.reasons.iter().any(|r| other(&r))
    }

    /// `exact`, `pool`, `nameonly`, `drop`, `shadowed` or `not_import`.
    #[cfg_attr(not(test), allow(dead_code))] // the row tests read it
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
                GoImportDrop::NoBinder => "ImportExternal:no_binder".into(),
                GoImportDrop::External => "ImportExternal".into(),
                GoImportDrop::OutsideGraph => "ImportOutsideGraph".into(),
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

/// The rule's reading of a site, before its premises are checked.
pub(super) struct Reading<'a> {
    pub(super) class: GoImportClass,
    /// The candidates the caller's own build excludes. An unproved premise removes nothing, so
    /// they join its edges.
    pub(super) excluded: Vec<FunctionId>,
    caller: &'a str,
    /// The import path of every alias spec the site may bind. `None`: a literal that was not
    /// read (an escape).
    named: Vec<Option<&'a str>>,
    /// The site may bind any default spec of the file (except `import "C"`).
    defaults: Option<&'a GoFileDefaults>,
    /// `binding_at` answered for the qualifier.
    binding_known: bool,
    /// No file the reading depends on holds a parse error.
    targets_parsed: bool,
    /// The unloaded files of every directory that gave a candidate were read.
    targets_read: bool,
    /// The class rests on what the caller's own package declares, and an unread input may
    /// hide a file of it.
    own_incomplete: bool,
}

impl CallGraph {
    /// The identity cut's class of `site`; `None` when the site is not a Go `q.F(..)` with a
    /// bare identifier qualifier (or the facts were not computed for this graph).
    pub(crate) fn go_import_class(&self, site: &CallSite) -> Option<GoImportClass> {
        let reading = self.go_import_reading(site, self.go_import_facts.site_binding(site)?)?;
        Some(match self.go_unproved_premise(&reading) {
            Some(premise) => GoImportClass::of(GoImportOutcome::Unknown(premise)),
            None => reading.class,
        })
    }

    /// The first unproved premise of a site's class: the closed list a definitive class
    /// (`Exact`, `Pool`, any `Drop`) rests on. Nothing else gives `Unknown`.
    ///
    /// - `partial_build`: the parsed files and the loader's inventory are one complete load
    ///   (`GoCoverage::Full`: the loader's record, its file set, its `LoadId` on every file),
    ///   or a review whose unloaded siblings were read (`GoCoverage::Review`), then in every
    ///   directory that gave a candidate. Asked of every class.
    /// - A shadowed qualifier, a package-level name and a name nothing in the file block binds
    ///   rest on the caller file alone: the other premises are not asked of them.
    /// - `module_path_unread`: every `go.mod` the loader saw outside `testdata`
    ///   and `vendor` gives its module path, or only cuts its directory out
    ///   (`GoModules::cuts_out_only`). Any other is a loss for the whole repository.
    /// - `path_not_one_to_one`: no path the loader saw needed a lossy normalisation. One that
    ///   did is a loss for the whole repository.
    /// - `import_path_not_plain`: every import path the site may bind was read and is plain
    ///   (`plain_import_path`).
    /// - `inventory_incomplete`: no input the build did not read may hide, from the caller
    ///   file, a directory or a declaration of an import path the site may bind.
    /// - `target_parse_error`: no visible file of a directory the reading used holds a parse
    ///   error.
    /// - `binding_unknown`: the qualifier's binding is known. A `NameOnly` class carries this
    ///   doubt itself, as a reason, and `NotImport` claims nothing.
    pub(super) fn go_unproved_premise(&self, reading: &Reading<'_>) -> Option<&'static str> {
        let index = &self.go_import_facts.index;
        if index.coverage == GoCoverage::Partial || !reading.targets_read {
            return Some("partial_build");
        }
        if matches!(
            reading.class.outcome,
            GoImportOutcome::Shadowed(_)
                | GoImportOutcome::NotImport("package_level" | "unresolved")
        ) {
            return None;
        }
        if index.unread_go_mods > 0 {
            return Some("module_path_unread");
        }
        if index.lossy_paths > 0 {
            return Some("path_not_one_to_one");
        }
        let mut named = reading.named.iter();
        if !named.all(|path| path.is_some_and(plain_import_path))
            || reading.defaults.is_some_and(|defaults| !defaults.plain)
        {
            return Some("import_path_not_plain");
        }
        let mut named = reading.named.iter().flatten();
        if reading.own_incomplete
            || named.any(|path| index.incomplete_for(path, reading.caller))
            || reading.defaults.is_some_and(|defaults| defaults.incomplete)
        {
            return Some("inventory_incomplete");
        }
        if !reading.targets_parsed {
            return Some("target_parse_error");
        }
        let claims = !matches!(
            reading.class.outcome,
            GoImportOutcome::NameOnly | GoImportOutcome::NotImport(_)
        );
        (claims && !reading.binding_known).then_some("binding_unknown")
    }

    /// Steps 1 to 4 of the rule.
    pub(super) fn go_import_reading<'a>(
        &'a self,
        site: &'a CallSite,
        binding: &GoSiteBinding,
    ) -> Option<Reading<'a>> {
        let facts = &self.go_import_facts;
        let q = site.qualifier.as_deref()?;
        let name = site.callee_name.as_str();
        let caller = site.caller.file.as_str();
        let file = facts.files.get(caller)?;
        let specs = &file.specs;
        let caller_clause = facts.index.clause_of(caller);
        let mut reading = Reading {
            class: GoImportClass::of(GoImportOutcome::NotImport("no_binder")),
            excluded: Vec::new(),
            caller,
            named: Vec::new(),
            defaults: None,
            binding_known: true,
            targets_parsed: true,
            targets_read: true,
            own_incomplete: false,
        };
        // A dot import may declare an exported `q`: `no_binder`, neither an import nor a
        // declaration is excluded.
        let dotted = q.starts_with(char::is_uppercase)
            && specs.iter().any(|spec| spec.name == GoStoredName::Dot);
        let aliases: &[usize] = match binding {
            GoSiteBinding::Local(kind, _) => {
                reading.class = GoImportClass::of(GoImportOutcome::Shadowed(kind.clone()));
                return Some(reading);
            }
            GoSiteBinding::PackageLevel => {
                reading.class = GoImportClass::of(GoImportOutcome::NotImport("package_level"));
                return Some(reading);
            }
            GoSiteBinding::Unresolved => {
                // Without a default import only a dot import or the package may declare `q`.
                let mut own = facts.index.package_files(caller);
                if !dotted || own.any(|f| f.declares(q)) {
                    reading.class = GoImportClass::of(GoImportOutcome::NotImport("unresolved"));
                }
                return Some(reading);
            }
            GoSiteBinding::Alias(n) => std::slice::from_ref(n),
            GoSiteBinding::Default(_) => &[],
            GoSiteBinding::Unknown { aliases, .. } => {
                reading.binding_known = false;
                aliases
            }
        };
        if aliases.is_empty() && q == "C" && specs.iter().any(|s| s.is_pseudo_c()) {
            reading.class = GoImportClass::of(GoImportOutcome::Drop(GoImportDrop::PseudoC));
            return Some(reading);
        }
        // (spec path, aliased)
        let mut binders: Vec<(&str, bool)> = Vec::new();
        for n in aliases {
            let path = specs.get(*n)?.path.as_deref();
            reading.named.push(path);
            binders.extend(path.map(|path| (path, true)));
        }
        if aliases.is_empty() {
            // Every default spec of the file is a candidate.
            let defaults = file.defaults(&facts.index, caller);
            reading.defaults = Some(defaults);
            // A damaged file may carry the clause `q`.
            reading.targets_parsed = !defaults.damaged_for(q);
            for n in defaults.binders(q) {
                binders.extend(specs.get(*n)?.path.as_deref().map(|path| (path, false)));
            }
        }
        let legacy = self.imports.get(caller);
        if !binders.is_empty() {
            self.grade(&mut reading, &binders, caller, caller_clause, q, name);
        } else if !aliases.is_empty() || legacy.is_some_and(|map| map.contains_key(q)) {
            // An alias without a read path stays a drop until the premises refuse it. No
            // import declares a name the caller's package declares.
            let mut own = facts.index.package_files(caller);
            if aliases.is_empty() && own.any(|f| f.declares(q)) {
                reading.class = GoImportClass::of(GoImportOutcome::NotImport("package_level"));
            } else if !aliases.is_empty() || !dotted {
                reading.class = GoImportClass::of(GoImportOutcome::Drop(GoImportDrop::NoBinder));
            }
        } else if site.receiver_materialized {
            // A file with a parse error has no binding facts, but the receiver scan proved
            // `q` a local.
            reading.class = GoImportClass::of(GoImportOutcome::NotImport("local_receiver"));
        } else {
            self.unbound(&mut reading, dotted, q);
        }
        Some(reading)
    }

    /// No spec binds `q`, and nothing in the caller's file declares it. A declaration of the
    /// caller's package may, or a dot import; otherwise `q` is the package name of an import
    /// whose directory is not in the repository (`redis` of `"other.test/redis/v9"`), never
    /// the type of that name another package declares.
    fn unbound(&self, reading: &mut Reading<'_>, dotted: bool, q: &str) {
        let index = &self.go_import_facts.index;
        let caller = reading.caller;
        let own = || index.package_files(caller);
        if own().any(|f| f.declares(q)) {
            reading.class = GoImportClass::of(GoImportOutcome::NotImport("package_level"));
            return;
        }
        if dotted {
            return;
        }
        reading.class = GoImportClass::of(GoImportOutcome::Drop(GoImportDrop::NoBinder));
        reading.targets_read = index.directory_is_read(dir_of(caller));
        reading.targets_parsed &= own().all(|f| !f.parse_error);
        reading.own_incomplete = index.package_incomplete_for(caller);
    }

    /// The files of `dir` the caller may import, and those of them no build compiles with the
    /// caller's file. The latter are no part of the package for it (a `linux` caller never meets
    /// the `windows` alternative, nor its clause) when another file declares `name`; without
    /// one every file is in the first list, since a call no build compiles prefers no
    /// declaration.
    fn go_package_files(
        &self,
        dir: &str,
        caller: &str,
        caller_clause: Option<&str>,
        name: &str,
    ) -> (Vec<&GoInventoryFile>, Vec<&GoInventoryFile>) {
        let index = &self.go_import_facts.index;
        let files = index.importable(dir, caller, caller_clause);
        let profiles = &self.go_file_profiles;
        let own = profiles.get(caller).filter(|own| own.is_constrained());
        let Some(own) = own.filter(|_| files.len() > 1) else {
            return (files, Vec::new());
        };
        let apart = |file: &GoInventoryFile| {
            let read = || profiles.get(&join(dir, &file.base));
            let profile = file.outside_build.as_ref().or_else(read);
            profile.is_some_and(|profile| !go_builds_together(own, profile))
        };
        let declares = |file: &GoInventoryFile| {
            file.declares(name)
                || file.outside.as_ref().is_some_and(|fs| fs.contains(name))
                || self
                    .go_functions_of(&join(dir, &file.base), name)
                    .next()
                    .is_some()
        };
        if !files.iter().any(|file| declares(file) && !apart(file)) {
            return (files, Vec::new());
        }
        let mixed = files.iter().any(|file| file.clause != files[0].clause);
        let stays = |file: &&GoInventoryFile| !((mixed || declares(file)) && apart(file));
        files.into_iter().partition(stays)
    }

    /// The package-level functions `name` of the graph's file `path`.
    fn go_functions_of<'a>(
        &'a self,
        path: &'a str,
        name: &str,
    ) -> impl Iterator<Item = &'a FunctionId> {
        let named = self.functions.get(name).into_iter().flatten();
        named.filter(move |id| id.file == path && !self.method_owners.contains_key(*id))
    }

    /// Steps 3 and 4 over the binding specs.
    fn grade(
        &self,
        reading: &mut Reading<'_>,
        binders: &[(&str, bool)],
        caller: &str,
        caller_clause: Option<&str>,
        q: &str,
        name: &str,
    ) {
        let index = &self.go_import_facts.index;
        let mut funcs: BTreeSet<(String, FunctionId)> = BTreeSet::new();
        let mut others: BTreeSet<(String, GoMemberKind)> = BTreeSet::new();
        let mut why: BTreeSet<&'static str> = BTreeSet::new();
        let mut excluded = Vec::new();
        let mut all_dirs = Vec::new();
        let mut named = false;
        for (path, aliased) in binders {
            let lookup = index.lookup(path);
            if lookup.kind == GoLookupKind::None {
                let mut class = GoImportClass::of(GoImportOutcome::Drop(GoImportDrop::External));
                class.name_in_repository = self
                    .functions
                    .get(name)
                    .is_some_and(|ids| ids.iter().any(|id| !self.method_owners.contains_key(id)));
                reading.class = class;
                return;
            }
            named |= lookup.kind == GoLookupKind::Named;
            for dir in &lookup.dirs {
                all_dirs.push(dir.clone());
                let mut clauses = BTreeSet::new();
                let (files, apart) = self.go_package_files(dir, caller, caller_clause, name);
                for file in apart {
                    if *aliased || file.clause.as_deref() == Some(q) {
                        let path = join(dir, &file.base);
                        excluded.extend(self.go_functions_of(&path, name).cloned());
                    }
                }
                for file in files {
                    reading.targets_parsed &= !file.parse_error;
                    if !aliased && file.clause.as_deref() != Some(q) {
                        if !file.is_test() {
                            why.insert("clause_mixed");
                        }
                        continue;
                    }
                    // An alias takes whichever package the build finds there.
                    if !file.is_test() && clauses.insert(&file.clause) && clauses.len() > 1 {
                        why.insert("clause_mixed");
                    }
                    let path = join(dir, &file.base);
                    if file.outside.as_ref().is_some_and(|fs| fs.contains(name)) {
                        why.insert("unloaded_declaration");
                    }
                    for id in self.go_functions_of(&path, name) {
                        funcs.insert((target_key(&id.file, id.start_line, name), id.clone()));
                    }
                    for member in file.members.iter().filter(|m| m.name == name) {
                        others.insert((target_key(&path, member.line, name), member.kind));
                    }
                }
            }
        }
        let candidates = funcs.iter().map(|(_, id)| id).chain(&excluded);
        let mut dirs = candidates.map(|id| dir_of(&id.file));
        reading.targets_read = dirs.all(|dir| index.directory_is_read(dir));
        reading.excluded = excluded;
        let mut class = GoImportClass::of(GoImportOutcome::Exact);
        class.dirs = all_dirs;
        if funcs.is_empty() {
            class.outcome = GoImportOutcome::Drop(match others.iter().next() {
                _ if why.contains("unloaded_declaration") => GoImportDrop::OutsideGraph,
                Some((_, kind)) => GoImportDrop::MemberIs(*kind),
                None => GoImportDrop::MemberNotFound,
            });
            let not_found = GoImportOutcome::Drop(GoImportDrop::MemberNotFound);
            class.member_test_only = class.outcome == not_found
                && self.functions.get(name).is_some_and(|ids| {
                    ids.iter().any(|id| {
                        id.file.ends_with("_test.go")
                            && !self.method_owners.contains_key(id)
                            && class.dirs.iter().any(|d| d == dir_of(&id.file))
                    })
                });
            reading.class = class;
            return;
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
        if !reading.binding_known {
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
        reading.class = class;
    }
}

impl CallGraph {
    /// Whether the qualifier of `site` spells a name an import spec of its file binds in
    /// source: an explicit alias (whatever its literal), `C` for `import "C"`, or the package
    /// clause a readable default spec's directory witnesses. The census population of
    /// `shadowed_import_name`; the last path segment of a literal is never read.
    pub(crate) fn go_site_spells_import_name(&self, site: &CallSite) -> bool {
        let Some(q) = site.qualifier.as_deref() else {
            return false;
        };
        let caller = site.caller.file.as_str();
        let facts = &self.go_import_facts;
        let Some(file) = facts.files.get(caller) else {
            return false;
        };
        file.specs.iter().any(|spec| match &spec.name {
            GoStoredName::Alias(alias) => alias == q,
            GoStoredName::Default => spec.is_pseudo_c() && q == "C",
            GoStoredName::Dot | GoStoredName::Blank => false,
        }) || !file.defaults(&facts.index, caller).binders(q).is_empty()
    }
}

#[path = "import_route.rs"]
mod route;

#[cfg(test)]
#[path = "import_identity_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
#[path = "import_identity_inputs_tests.rs"]
mod inputs_tests;

#[cfg(test)]
#[path = "import_identity_narrow_tests.rs"]
mod narrow_tests;

#[cfg(test)]
#[path = "import_identity_premise_tests.rs"]
mod premise_tests;

#[cfg(test)]
#[path = "import_route_tests.rs"]
mod route_tests;

#[cfg(test)]
#[path = "import_route_review_tests.rs"]
mod route_review_tests;

#[cfg(test)]
#[path = "import_route_parity_tests.rs"]
mod route_parity_tests;

#[cfg(test)]
#[path = "import_route_pool_tests.rs"]
mod route_pool_tests;

#[cfg(test)]
#[path = "type_name_tests.rs"]
mod type_name_tests;

#[cfg(test)]
#[path = "asserted_operand_tests.rs"]
mod asserted_operand_tests;
#[cfg(test)]
#[path = "embedded_implementer_tests.rs"]
mod embedded_implementer_tests;
#[cfg(test)]
#[path = "interface_dispatch_tests.rs"]
mod interface_dispatch_tests;
#[cfg(test)]
#[path = "receiver_base_tests.rs"]
mod receiver_base_tests;
#[cfg(test)]
#[path = "receiver_field_tests.rs"]
mod receiver_field_tests;
#[cfg(test)]
#[path = "receiver_scope_tests.rs"]
mod receiver_scope_tests;
