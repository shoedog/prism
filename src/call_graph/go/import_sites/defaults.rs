//! Which package names the unnamed ("default") import specs of a Go file bind (#1088).
//!
//! The name of a default spec is a package clause of a directory its path names, so each spec
//! is a candidate for every `q.F()` of the file that no alias or local declaration takes. The
//! answer depends on the file and the index alone; it is computed once per file, on the first
//! resolved site, because callers of the resolution ask for the same sites many times.

use super::{GoFileImports, GoStoredName};
use crate::call_graph::go::import_index::{plain_import_path, GoImportIndex};
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Default)]
pub(crate) struct GoFileDefaults {
    /// Package clause -> the specs with a directory where the file sees that clause.
    binders: BTreeMap<String, Vec<usize>>,
    /// The specs with a visible file that has a parse error and no clause: it may carry any.
    damaged: Vec<usize>,
    /// Every default spec's path was read and is plain (`import "C"` is no candidate).
    pub(crate) plain: bool,
    /// An input the build did not read may hide a directory or a file of one of them.
    pub(crate) incomplete: bool,
}

impl GoFileDefaults {
    fn of(index: &GoImportIndex, caller: &str, file: &GoFileImports) -> Self {
        let mut out = Self {
            plain: true,
            ..Self::default()
        };
        let clause = index.clause_of(caller);
        for (n, spec) in file.specs.iter().enumerate() {
            if spec.name != GoStoredName::Default || spec.is_pseudo_c() {
                continue;
            }
            let Some(path) = spec.path.as_deref() else {
                out.plain = false;
                continue;
            };
            out.plain &= plain_import_path(path);
            out.incomplete |= index.incomplete_for(path, caller);
            let mut damaged = false;
            for dir in &index.lookup(path).dirs {
                for file in index.importable(dir, caller, clause) {
                    match &file.clause {
                        Some(clause) => {
                            let specs = out.binders.entry(clause.clone()).or_default();
                            if specs.last() != Some(&n) {
                                specs.push(n);
                            }
                        }
                        None => damaged |= file.parse_error,
                    }
                }
            }
            if damaged {
                out.damaged.push(n);
            }
        }
        out
    }

    /// The default specs that bind `q`, in source order.
    pub(crate) fn binders(&self, q: &str) -> &[usize] {
        self.binders.get(q).map_or(&[], Vec::as_slice)
    }

    /// Whether a spec that does not bind `q` may do so: one of its files is damaged.
    pub(crate) fn damaged_for(&self, q: &str) -> bool {
        let binders = self.binders(q);
        self.damaged.iter().any(|n| !binders.contains(n))
    }
}

/// The lazily computed value, no part of the stored facts or of their equality.
#[derive(Debug, Clone, Default)]
pub(crate) struct GoDefaultsCell(OnceLock<GoFileDefaults>);

impl PartialEq for GoDefaultsCell {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for GoDefaultsCell {}

impl GoFileImports {
    /// The defaults of this file, whose path is `caller`, over the index of the same facts.
    pub(crate) fn defaults(&self, index: &GoImportIndex, caller: &str) -> &GoFileDefaults {
        let cell = &self.defaults.0;
        cell.get_or_init(|| GoFileDefaults::of(index, caller, self))
    }
}
