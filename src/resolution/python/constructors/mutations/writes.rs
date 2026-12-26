use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeMap<String, BTreeSet<String>>;

#[derive(Default)]
pub(in crate::resolution::python::constructors) struct Changes {
    pub(super) bindings: Names,
    pub(super) slots: Names,
}

impl Changes {
    pub(in crate::resolution::python::constructors) fn rebound(
        &self,
        file: &str,
        name: &str,
    ) -> bool {
        self.bindings
            .get(file)
            .is_some_and(|names| names.contains(name))
    }

    pub(super) fn extend(&mut self, other: Self) {
        for (file, names) in other.bindings {
            self.bindings.entry(file).or_default().extend(names);
        }
        for (file, names) in other.slots {
            self.slots.entry(file).or_default().extend(names);
        }
    }

    pub(in crate::resolution::python::constructors) fn slot(&self, file: &str, name: &str) -> bool {
        self.slots
            .get(file)
            .is_some_and(|names| names.contains(name))
    }

    pub(super) fn mutated(&self, file: &str, name: &str) -> bool {
        self.rebound(file, name) || self.slot(file, name)
    }
}

#[derive(Default)]
pub(in crate::resolution::python::constructors) struct Writes {
    pub(super) repository: Changes,
    pub(in crate::resolution::python::constructors) tests: BTreeMap<String, Changes>,
}

impl Writes {
    pub(in crate::resolution::python::constructors) fn rebound(
        &self,
        file: &str,
        name: &str,
    ) -> bool {
        self.repository.rebound(file, name)
    }

    // An import route may be traversed after a different file installs a
    // replacement in the module namespace.
    pub(in crate::resolution::python::constructors) fn import_rebound(
        &self,
        file: &str,
        name: &str,
    ) -> bool {
        self.rebound(file, name) || self.tests.values().any(|writes| writes.rebound(file, name))
    }

    pub(in crate::resolution::python::constructors) fn mutated(
        &self,
        file: &str,
        name: &str,
    ) -> bool {
        self.repository.mutated(file, name)
    }
}
