//! The package a qualified name `q.T` of a Go file means in a type or as a callee (#1088,
//! slice 1d): the file's own import specs and the directories their paths name, never the
//! last segment of a path.

use super::build_profile::GoBuildProfile;
use crate::call_graph::go::import_index::{plain_import_path, GoCoverage, GoLookupKind};
use crate::call_graph::go::import_sites::{GoImportFacts, GoSiteBinding, GoStoredName};
use crate::call_graph::CallGraph;
use crate::resolution::{
    resolve_go_owner_identity_with_mode, GoOwnerIdentity, GoOwnerResolutionMode,
};
use std::collections::{BTreeMap, BTreeSet};

/// What the lookup of a qualified name reads.
#[derive(Clone, Copy)]
pub(crate) struct GoTypeNames<'a> {
    pub(crate) import_facts: &'a GoImportFacts,
    pub(crate) imports: &'a BTreeMap<String, BTreeMap<String, String>>,
    pub(crate) package_basenames: &'a BTreeMap<String, BTreeSet<String>>,
    pub(crate) profiles: &'a BTreeMap<String, GoBuildProfile>,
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
    /// The facts cannot say: a partial build, a path the index does not vouch for, a loss or
    /// a parse error. The caller keeps the lookup by the spelled import map.
    Unread,
}

impl CallGraph {
    pub(crate) fn go_type_names(&self) -> GoTypeNames<'_> {
        GoTypeNames {
            import_facts: &self.go_import_facts,
            imports: &self.imports,
            package_basenames: &self.go_package_basenames,
            profiles: &self.go_file_profiles,
        }
    }
}

impl GoTypeNames<'_> {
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

    /// The owner by the spelled import map and the module graph's directory of the path.
    pub(crate) fn spelled_owner(self, text: &str, file: &str) -> Option<GoOwnerIdentity> {
        resolve_go_owner_identity_with_mode(
            text,
            file,
            self.imports,
            self.package_basenames,
            self.profiles,
            GoOwnerResolutionMode::ReceiverExact,
        )
    }

    /// The package of `q` in `file`, under the premises of the call class
    /// (`go_unproved_premise`), but for the doubt about an import that cannot bind `q`. A type name has no nearer `q`, Go would reject it; a callee
    /// has `callee_is_of_import`.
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
        let Some(path) = spec.path.as_deref() else {
            return GoTypePackage::Unread;
        };
        if !plain_import_path(path) || index.incomplete_for(path, file) {
            return GoTypePackage::Unread;
        }
        let lookup = index.lookup(path);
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
            (Some(clause), true) if clause == q || spec.name != GoStoredName::Default => {
                GoTypePackage::Package {
                    dir: dir.clone(),
                    clause: clause.to_string(),
                }
            }
            _ => GoTypePackage::Refused,
        }
    }

    /// Whether the qualifier of the call at `span` can be an import: no declaration of the
    /// file is nearer. A call without a stored binding has not been read as shadowed.
    pub(crate) fn callee_is_of_import(self, file: &str, span: (usize, usize)) -> bool {
        let binding = self
            .import_facts
            .files
            .get(file)
            .and_then(|imports| imports.sites.get(&span));
        !matches!(
            binding,
            Some(GoSiteBinding::Local(_) | GoSiteBinding::PackageLevel)
        )
    }
}
