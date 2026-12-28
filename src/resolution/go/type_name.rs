//! The package a qualified name `q.T` of a Go file means in a type or as a callee (#1088,
//! slice 1d): the file's own import specs and the directories their paths name, never the
//! last segment of a path.

use super::build_profile::GoBuildProfile;
use super::owner_partition::go_ignores;
use crate::ast::go::declared_local::GoCallRhs;
use crate::call_graph::go::import_index::{plain_import_path, GoCoverage, GoLookupKind};
use crate::call_graph::go::import_sites::{
    GoFileImports, GoImportFacts, GoSiteBinding, GoStoredName, GoStoredSpec,
};
use crate::call_graph::{CallGraph, FunctionId};
use crate::resolution::{
    dir_of, go_import_path_dir_key, resolve_go_owner_identity_with_mode, GoOwnerIdentity,
    GoOwnerResolutionMode,
};
use std::collections::{BTreeMap, BTreeSet};

/// What the lookup of a qualified name reads.
#[derive(Clone, Copy)]
pub(crate) struct GoTypeNames<'a> {
    pub(crate) import_facts: &'a GoImportFacts,
    pub(crate) value_files: Option<&'a BTreeMap<String, GoFileImports>>,
    pub(crate) imports: &'a BTreeMap<String, BTreeMap<String, String>>,
    pub(crate) package_basenames: &'a BTreeMap<String, BTreeSet<String>>,
    pub(crate) profiles: &'a BTreeMap<String, GoBuildProfile>,
    pub(crate) functions: &'a BTreeMap<String, Vec<FunctionId>>,
    pub(crate) method_owners: &'a BTreeMap<FunctionId, String>,
}

/// The package `q` binds in one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoTypePackage {
    Package {
        dir: String,
        clause: String,
    },
    /// An import with no directory in the repository.
    External,
    /// The import facts were read and do not name one package.
    Refused,
    /// The facts cannot say: a partial build, an unread `go.mod`, a path the index does not
    /// vouch for, a lost file, a file of the package whose clause is not read, or a directory
    /// the module graph names another way (`replace`). The caller keeps the lookup by the
    /// spelled import map. A syntax error elsewhere in a file is no such premise.
    Unread,
}

impl CallGraph {
    pub(crate) fn go_type_names(&self) -> GoTypeNames<'_> {
        GoTypeNames {
            import_facts: &self.go_import_facts,
            value_files: None,
            imports: &self.imports,
            package_basenames: &self.go_package_basenames,
            profiles: &self.go_file_profiles,
            functions: &self.functions,
            method_owners: &self.method_owners,
        }
    }
}

impl<'a> GoTypeNames<'a> {
    /// The owner a qualified type text or callee names in `file`. `None`: the import facts
    /// have no say (an unqualified name, `GoTypePackage::Unread`).
    pub(crate) fn owner(self, text: &str, file: &str) -> Option<Option<GoOwnerIdentity>> {
        let text = text.trim().trim_start_matches(['&', '*']).trim();
        let (q, name) = text.rsplit_once('.')?;
        if q.is_empty() || name.is_empty() || text.contains('[') {
            return None;
        }
        match self.package_of(file, q) {
            GoTypePackage::Package { dir, clause } => Some(Some(GoOwnerIdentity {
                package_dir: dir,
                package_clause: clause,
                name: name.to_string(),
            })),
            GoTypePackage::External | GoTypePackage::Refused => Some(None),
            GoTypePackage::Unread => None,
        }
    }

    /// The owner by the spelled import map and the module graph's directory of the path. The map
    /// has the last part of a path as the name of its import; without an alias that is right
    /// only for a package of this name.
    pub(crate) fn spelled_owner(self, text: &str, file: &str) -> Option<GoOwnerIdentity> {
        let owner = resolve_go_owner_identity_with_mode(
            text,
            file,
            self.imports,
            self.package_basenames,
            self.profiles,
            GoOwnerResolutionMode::ReceiverExact,
        )?;
        let text = text.trim().trim_start_matches(['&', '*']).trim();
        let Some((q, _)) = text.rsplit_once('.') else {
            return Some(owner);
        };
        let specs = &self.import_facts.files.get(file)?.specs;
        let alias = specs
            .iter()
            .find(|spec| matches!(&spec.name, GoStoredName::Alias(alias) if alias == q));
        // Another import of the file can have the alias: the map keeps one path for a name.
        let named = match alias {
            Some(spec) => spec.path.as_ref() == self.imports.get(file)?.get(q),
            None => owner.package_clause == q,
        };
        named.then_some(owner)
    }

    /// The package of `q` in `file`, under the premises of the call class
    /// (`go_unproved_premise`), but for the doubt about an import that cannot bind `q`. A type
    /// name has no nearer `q`, Go would reject it; a callee has `callee_is_package_level`.
    pub(crate) fn package_of(self, file: &str, q: &str) -> GoTypePackage {
        let index = &self.import_facts.index;
        let Some(imports) = self.import_facts.files.get(file) else {
            return GoTypePackage::Unread;
        };
        if index.coverage == GoCoverage::Partial
            || index.unread_go_mods > 0
            || index.lossy_paths > 0
        {
            return GoTypePackage::Unread;
        }
        let aliases: Vec<usize> = (0..imports.specs.len())
            .filter(|n| matches!(&imports.specs[*n].name, GoStoredName::Alias(a) if a == q))
            .collect();
        let binders = if aliases.is_empty() {
            // With one spec known to bind the name no other does (Go rejects the second), so
            // the doubt about another counts only without one. Its own is asked below.
            let defaults = imports.defaults(index, file);
            let doubt = !defaults.plain || defaults.incomplete || defaults.damaged_for(q);
            let binders = defaults.binders(q);
            if binders.len() != 1 && doubt {
                return GoTypePackage::Unread;
            }
            binders
        } else {
            aliases.as_slice()
        };
        let spec = match binders {
            [n] => &imports.specs[*n],
            [] => {
                let mut paths = imports.specs.iter().filter_map(|spec| spec.path.as_deref());
                if paths.any(|path| self.replaced(path)) {
                    return GoTypePackage::Unread;
                }
                let external = imports.specs.iter().any(|spec| {
                    spec.name == GoStoredName::Default
                        && spec.path.as_deref().is_some_and(|path| {
                            path.rsplit('/').next() == Some(q)
                                && index.lookup(path).kind == GoLookupKind::None
                        })
                });
                return if external {
                    GoTypePackage::External
                } else {
                    GoTypePackage::Refused
                };
            }
            _ => return GoTypePackage::Refused,
        };
        self.package_for_spec(file, spec, Some(q))
    }

    pub(crate) fn package_for_spec(
        self,
        file: &str,
        spec: &GoStoredSpec,
        default_name: Option<&str>,
    ) -> GoTypePackage {
        let index = &self.import_facts.index;
        let Some(path) = spec.path.as_deref() else {
            return GoTypePackage::Unread;
        };
        if !plain_import_path(path) || index.incomplete_for(path, file) {
            return GoTypePackage::Unread;
        }
        let lookup = index.lookup(path);
        if self.replaced(path) {
            return GoTypePackage::Unread;
        }
        let dir = match (lookup.kind, lookup.dirs.as_slice()) {
            (GoLookupKind::None, _) => return GoTypePackage::External,
            (GoLookupKind::Identity, [dir]) => dir,
            _ => return GoTypePackage::Refused,
        };
        if !index.directory_is_read(dir) {
            return GoTypePackage::Unread;
        }
        let mut clauses = BTreeSet::new();
        for member in index.importable(dir, file, index.clause_of(file)) {
            if member.is_test() {
                continue;
            }
            match &member.clause {
                Some(clause) => clauses.insert(clause.as_str()),
                None => return GoTypePackage::Unread,
            };
        }
        match (clauses.pop_first(), clauses.is_empty()) {
            (Some(clause), true)
                if default_name == Some(clause) || spec.name != GoStoredName::Default =>
            {
                GoTypePackage::Package {
                    dir: dir.clone(),
                    clause: clause.to_string(),
                }
            }
            _ => GoTypePackage::Refused,
        }
    }

    /// Whether the module graph names other directories for `path` than the import index does:
    /// a `replace` leads to a directory whose own module line is another.
    pub(crate) fn replaced(self, path: &str) -> bool {
        let graph = self.package_basenames.get(&go_import_path_dir_key(path));
        graph.is_some_and(|dirs| !dirs.iter().eq(&self.import_facts.index.lookup(path).dirs))
    }

    /// Whether the callee `F` or `q.F` of the call at `span` can be a function of a package: `q`
    /// is proved an import and `F` no local. Without import facts of the file nothing is read
    /// as shadowed.
    pub(crate) fn callee_is_package_level(
        self,
        callee: &str,
        file: &str,
        span: (usize, usize),
    ) -> bool {
        let Some(imports) = self.import_facts.files.get(file) else {
            return true;
        };
        if !callee.contains('.') {
            return !imports.local_callees.contains(&span);
        }
        matches!(
            imports.sites.get(&span),
            Some(GoSiteBinding::Alias(_) | GoSiteBinding::Default(_))
        )
    }

    /// Whether the package of `file` declares a function `name`, a `var` of a function not.
    pub(crate) fn declares_function(self, name: &str, file: &str) -> bool {
        let named = self.functions.get(name).into_iter().flatten();
        named
            .filter(|id| dir_of(&id.file) == dir_of(file))
            .any(|id| !go_ignores(file, &id.file) && !self.method_owners.contains_key(id))
    }

    /// Whether the call is `F(..)` of a local `F`.
    pub(crate) fn callee_is_local(self, rhs: &GoCallRhs, file: &str) -> bool {
        let imports = self.import_facts.files.get(file);
        imports.is_some_and(|imports| imports.local_callees.contains(&rhs.span))
    }

    /// The binding of the first name of the receiver in the call at `span`, or of the operand in
    /// the assertion there; `None` when the binder gave no answer.
    pub(crate) fn receiver_binding(
        self,
        file: &str,
        span: (usize, usize),
    ) -> Option<&'a GoSiteBinding> {
        let lookup = |imports: &'a GoFileImports| {
            [&imports.sites, &imports.bases, &imports.operands]
                .into_iter()
                .find_map(|bindings| bindings.get(&span))
        };
        // A value's receiver can contain a stored call.
        let binding = self
            .value_files
            .and_then(|values| lookup(values.get(file)?))
            .or_else(|| lookup(self.import_facts.files.get(file)?));
        binding.filter(|binding| !matches!(binding, GoSiteBinding::Unknown { .. }))
    }

    pub(crate) fn receiver_files(self) -> &'a BTreeMap<String, GoFileImports> {
        self.value_files.unwrap_or(&self.import_facts.files)
    }
}
