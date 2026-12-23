//! Counted refusals of the Python static import binding rule (DESIGN section 5.3).

use super::{ParsedFile, PythonBindings, Reason};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    sync::Once,
};
use tree_sitter::Node;

#[derive(Clone, Copy)]
pub(super) enum Capture<'a> {
    Silent,
    Value,
    Callee(Node<'a>),
}

/// Counted reasons in predicate order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ImportRefusalReason {
    GetattrModule,
    StarImport,
    GlobalWrite,
    MultiWrite,
    NestedSingle,
    SubmoduleShadow,
    ModuleDescriptorName,
    ClassPrivateName,
    ClassBodyImport,
}

impl From<ImportRefusalReason> for Reason {
    fn from(reason: ImportRefusalReason) -> Self {
        match reason {
            ImportRefusalReason::GetattrModule => Self::GetattrModule,
            ImportRefusalReason::StarImport => Self::StarImport,
            ImportRefusalReason::GlobalWrite => Self::GlobalWrite,
            ImportRefusalReason::MultiWrite => Self::MultiWrite,
            ImportRefusalReason::NestedSingle => Self::NestedSingle,
            ImportRefusalReason::SubmoduleShadow => Self::SubmoduleShadow,
            ImportRefusalReason::ModuleDescriptorName => Self::ModuleDescriptorName,
            ImportRefusalReason::ClassPrivateName => Self::ClassPrivateName,
            ImportRefusalReason::ClassBodyImport => Self::ClassBodyImport,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ImportRefusal {
    pub reason: ImportRefusalReason,
    pub file: String,
    pub start_byte: usize,
    pub end_byte: usize,
}

type Span = (String, usize, usize);
/// What a refusal resolved to: (file path, node id) of each definition or allocation.
pub(crate) type Subjects = BTreeSet<(String, usize)>;
pub(super) type ImportRefusals = RefCell<BTreeMap<Span, (ImportRefusalReason, Subjects)>>;

impl PythonBindings<'_> {
    pub(super) fn record_import_refusal(
        &self,
        file: &ParsedFile,
        span: Node<'_>,
        reason: ImportRefusalReason,
        subjects: Subjects,
    ) {
        let mut refusals = self.refusals.borrow_mut();
        let entry = refusals
            .entry((file.path.clone(), span.start_byte(), span.end_byte()))
            .or_insert((reason, Subjects::new()));
        entry.0 = entry.0.min(reason);
        entry.1.extend(subjects);
    }

    /// After fact extraction, return one refusal per capture or no-effect call span.
    pub(crate) fn import_refusals(&self) -> Vec<ImportRefusal> {
        self.refusals_where(|_| true)
    }

    /// The refusals whose subject a candidate registration or mount uses.
    pub(crate) fn reported_import_refusals(&self) -> Vec<ImportRefusal> {
        self.refusals_where(|s| !self.candidates.borrow().is_disjoint(s))
    }

    fn refusals_where(&self, keep: impl Fn(&Subjects) -> bool) -> Vec<ImportRefusal> {
        self.refusals
            .borrow()
            .iter()
            .filter(|(_, (_, subjects))| keep(subjects))
            .map(
                |((file, start_byte, end_byte), (reason, _))| ImportRefusal {
                    file: file.clone(),
                    start_byte: *start_byte,
                    end_byte: *end_byte,
                    reason: *reason,
                },
            )
            .collect()
    }
}

/// A package whose export set stayed open because a star import in its initializer chain can
/// load a submodule through a literal `__all__` (issue #1015): the package and the child.
pub(super) type StarAll = RefCell<Option<(String, String)>>;

impl PythonBindings<'_> {
    /// The one-line note for a proof withheld through the star-`__all__` path, if one was.
    pub(crate) fn star_all_note(&self) -> Option<String> {
        let (package, child) = self.star_all.borrow().clone()?;
        Some(format!(
            "prism: a route proof was withheld: a star import of package '{package}' can load a submodule through __all__ that installs '{child}' (https://github.com/shoedog/prism/issues/1015)"
        ))
    }
}

/// Write `note` through `write` the first time `once` is asked; stdout is never used.
pub(crate) fn note_once(once: &Once, note: &str, write: impl FnOnce(&str)) {
    once.call_once(|| write(note));
}

/// The process-wide guard of the star-`__all__` note.
pub(crate) fn emit_star_all_note(note: &str) {
    static ONCE: Once = Once::new();
    // Best effort: the review's request-read load computes this listing too, and a stderr
    // nobody reads must not abort it.
    note_once(&ONCE, note, |line| {
        let _ = std::io::Write::write_fmt(&mut std::io::stderr(), format_args!("{line}\n"));
    });
}
