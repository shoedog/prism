use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

type Names = BTreeMap<String, BTreeSet<String>>;

#[derive(Default)]
pub(super) struct Changes {
    pub(super) bindings: Names,
    pub(super) slots: Names,
}

impl Changes {
    pub(super) fn rebound(&self, file: &str, name: &str) -> bool {
        self.bindings
            .get(file)
            .is_some_and(|names| names.contains(name))
    }

    pub(super) fn mutated(&self, file: &str, name: &str) -> bool {
        self.rebound(file, name)
            || self
                .slots
                .get(file)
                .is_some_and(|names| names.contains(name))
    }
}

#[derive(Default)]
pub(in crate::resolution::python::constructors) struct Writes {
    pub(super) repository: Changes,
    pub(super) scoped: BTreeMap<String, Vec<(Range<usize>, Changes)>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::resolution::python::constructors) enum SiteChange {
    None,
    Slot,
    Binding,
}

impl Writes {
    pub(in crate::resolution::python::constructors) fn rebound(
        &self,
        file: &str,
        name: &str,
    ) -> bool {
        self.repository.rebound(file, name)
    }

    pub(in crate::resolution::python::constructors) fn mutated(
        &self,
        file: &str,
        name: &str,
    ) -> bool {
        self.repository.mutated(file, name)
    }

    pub(in crate::resolution::python::constructors) fn at(
        &self,
        site: &crate::call_graph::CallSite,
        file: &str,
        class: &str,
    ) -> SiteChange {
        let caller = site.caller.file.as_str();
        self.scoped
            .get(caller)
            .into_iter()
            .flatten()
            .filter(|(range, _)| range.contains(&site.start_byte))
            .map(|(_, changes)| {
                if changes.rebound(file, class) || changes.rebound(caller, &site.callee_name) {
                    SiteChange::Binding
                } else if changes.mutated(file, class) || changes.mutated(caller, &site.callee_name)
                {
                    SiteChange::Slot
                } else {
                    SiteChange::None
                }
            })
            .max()
            .unwrap_or(SiteChange::None)
    }
}
