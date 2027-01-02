use std::collections::{BTreeMap, BTreeSet};

type Names = BTreeMap<String, BTreeSet<String>>;

#[derive(Clone, Default)]
pub(in crate::resolution::python::constructors) struct Changes {
    pub(super) bindings: Names,
    pub(super) slots: Names,
    pub(super) unknown_slots: Names,
    pub(super) methods: BTreeMap<(String, String), BTreeSet<String>>,
    pub(super) builtins: BTreeSet<String>,
    pub(super) outside: Names,
    pub(super) typing_overloads: BTreeSet<String>,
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

    /// A write to the module `file` whose name the source does not tell.
    pub(in crate::resolution::python::constructors) fn any_name(&self, file: &str) -> bool {
        self.rebound(file, "*")
    }

    pub(super) fn extend(&mut self, other: Self) {
        for (file, names) in other.bindings {
            self.bindings.entry(file).or_default().extend(names);
        }
        for (file, names) in other.slots {
            self.slots.entry(file).or_default().extend(names);
        }
        for (file, names) in other.unknown_slots {
            self.unknown_slots.entry(file).or_default().extend(names);
        }
        for (class, methods) in other.methods {
            self.methods.entry(class).or_default().extend(methods);
        }
        self.builtins.extend(other.builtins);
        self.typing_overloads.extend(other.typing_overloads);
        for (module, members) in other.outside {
            self.outside.entry(module).or_default().extend(members);
        }
    }

    pub(in crate::resolution::python::constructors) fn slot(&self, file: &str, name: &str) -> bool {
        self.slots
            .get(file)
            .is_some_and(|names| names.contains(name))
            || self.unknown_slot(file, name)
    }

    fn unknown_slot(&self, file: &str, name: &str) -> bool {
        self.unknown_slots
            .get(file)
            .is_some_and(|names| names.contains(name))
    }

    pub(super) fn mutated(&self, file: &str, name: &str) -> bool {
        self.rebound(file, name) || self.slot(file, name)
    }
}

#[derive(Clone, Default)]
pub(in crate::resolution::python::constructors) struct Writes {
    pub(in crate::resolution::python::constructors) repository: Changes,
    pub(in crate::resolution::python::constructors) tests: BTreeMap<String, Changes>,
}

impl Writes {
    pub(in crate::resolution::python::constructors) fn typing_overload_rebound(
        &self,
        module: &str,
    ) -> bool {
        std::iter::once(&self.repository)
            .chain(self.tests.values())
            .any(|changes| changes.typing_overloads.contains(module))
    }

    pub(in crate::resolution::python::constructors) fn outside_rebound(
        &self,
        module: &str,
        member: &str,
    ) -> bool {
        self.repository
            .outside
            .get(module)
            .is_some_and(|names| names.contains(member))
    }

    pub(in crate::resolution::python::constructors) fn method_slot(
        &self,
        file: &str,
        class: &str,
        method: &str,
    ) -> bool {
        let key = (file.to_owned(), class.to_owned());
        std::iter::once(&self.repository)
            .chain(self.tests.values())
            .any(|writes| {
                writes.unknown_slot(file, class)
                    || writes
                        .methods
                        .get(&key)
                        .is_some_and(|names| names.contains(method))
            })
    }

    pub(in crate::resolution::python::constructors) fn builtin_descriptor_rebound(
        &self,
        name: &str,
    ) -> bool {
        self.repository.builtins.contains(name)
            || self
                .tests
                .values()
                .any(|writes| writes.builtins.contains(name))
    }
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
