use super::bindings::{children, descendants, imports, plain_string, Binding, Value};
use super::class_decorators;
use super::mutations::Changes;
use super::{import_path, routes, FunctionId, Module, Route, Universe};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Clone)]
pub(super) enum Base<'a> {
    Class(&'a str, Node<'a>),
    Outside(String, String),
}

#[derive(Clone)]
enum Lookup<'a> {
    Found(Base<'a>),
    Function(&'a str, Node<'a>),
    Absent,
    Unknown,
}

#[derive(Default)]
pub(super) struct Exports<'a> {
    seen: BTreeMap<(String, String), Lookup<'a>>,
    constructor: bool,
    functions: bool,
    overload_stubs: Option<&'a BTreeSet<FunctionId>>,
    /// The wide reading, for a base class of `super()`: star imports are asked as well.
    wide: bool,
    test_changes: Option<&'a Changes>,
    /// In the wide reading, files beyond the asked modules that can change the answer: those
    /// looked for, which may appear, and the star sources and their packages read for `quiet`.
    files: BTreeSet<String>,
}

impl<'a> Exports<'a> {
    /// The modules asked, and every `__init__.py` above one.
    fn asked(&self) -> impl Iterator<Item = String> + '_ {
        self.seen
            .keys()
            .flat_map(|(path, _)| std::iter::once(path.clone()).chain(package_inits(path)))
    }

    pub(super) fn dependencies(&self) -> impl Iterator<Item = String> + '_ {
        self.asked().chain(self.files.iter().cloned())
    }

    /// `stem.py` and `stem/__init__.py` were looked for by the wide reading.
    fn look_for(&mut self, stem: &str) {
        if self.wide {
            self.files.insert(format!("{stem}.py"));
            self.files.insert(format!("{stem}/__init__.py"));
        }
    }

    pub(super) fn constructors(test_changes: Option<&'a Changes>) -> Self {
        Self {
            constructor: true,
            test_changes,
            ..Self::default()
        }
    }

    pub(super) fn returns_to(
        universe: &'a Universe<'a>,
        path: &str,
        module: &str,
        member: &str,
        name: &str,
    ) -> Option<FunctionId> {
        let mut exports = Self {
            functions: true,
            ..Self::constructors(None)
        };
        let Lookup::Function(file, def) = universe.imported(path, module, member, &mut exports)
        else {
            return None;
        };
        let id = crate::anon_owner::emitted_identity(universe.modules[file].file, &def, file)?;
        (file == path && id.name == name).then_some(id)
    }

    pub(super) fn overloads(stubs: &'a BTreeSet<FunctionId>) -> Self {
        Self {
            functions: true,
            overload_stubs: Some(stubs),
            ..Self::constructors(None)
        }
    }

    pub(super) fn overloaded_function(
        &mut self,
        universe: &'a Universe<'a>,
        path: &str,
        module: &str,
        member: &str,
    ) -> Option<FunctionId> {
        let Lookup::Function(file, def) = universe.imported(path, module, member, self) else {
            return None;
        };
        let id = crate::anon_owner::emitted_identity(universe.modules[file].file, &def, file)?;
        self.overload_stubs?
            .iter()
            .any(|stub| stub.file == id.file && stub.name == id.name)
            .then_some(id)
    }

    fn overload_implementation(
        &self,
        path: &str,
        module: &Module<'a>,
        name: &str,
    ) -> Option<Binding<'a>> {
        let stubs = self.overload_stubs?;
        let mut bindings = module
            .suite
            .names
            .get(name)?
            .iter()
            .copied()
            .filter(|binding| {
                !matches!(binding.value, Value::Function(_))
                    || !crate::resolution::python::accessors::function_id(
                        path,
                        module.file,
                        &binding.statement,
                    )
                    .is_some_and(|id| stubs.contains(&id))
            });
        let binding = bindings.next()?;
        (binding.direct && !binding.statement.has_error() && bindings.next().is_none())
            .then_some(binding)
    }

    /// The third reading: every class the name can stand for, through star imports and
    /// re-exports of any module, has to be one class node.
    pub(super) fn bases(test_changes: Option<&'a Changes>) -> Self {
        Self {
            wide: true,
            ..Self::constructors(test_changes)
        }
    }

    /// The file and node of the class that `member` of `module`, read from `path`, stands for.
    pub(super) fn base(
        &mut self,
        universe: &'a Universe<'a>,
        path: &str,
        module: &str,
        member: &str,
    ) -> Option<(&'a str, Node<'a>)> {
        let Lookup::Found(Base::Class(file, class)) = universe.imported(path, module, member, self)
        else {
            return None;
        };
        (!self.wide || universe.quiet(self)).then_some((file, class))
    }

    pub(super) fn class(
        &mut self,
        universe: &'a Universe<'a>,
        path: &str,
        module: &str,
        member: &str,
    ) -> Option<(&'a str, &'a str)> {
        let (file, class) = self.base(universe, path, module, member)?;
        let name = class.child_by_field_name("name")?;
        Some((file, universe.modules[file].file.node_text(&name)))
    }
}

impl<'a> Universe<'a> {
    pub(super) fn imported_base(
        &'a self,
        path: &str,
        module: &str,
        name: &str,
    ) -> Option<Base<'a>> {
        if let Lookup::Found(base) = self.imported(path, module, name, &mut Exports::default()) {
            Some(base)
        } else {
            None
        }
    }

    fn imported(
        &'a self,
        path: &str,
        module: &str,
        name: &str,
        exports: &mut Exports<'a>,
    ) -> Lookup<'a> {
        let Some(absolute) = import_path(path, module) else {
            return Lookup::Unknown;
        };
        match self.route_from(path, module, &absolute, exports) {
            Route::File(path) => self.exported(&path, name, exports),
            Route::Outside
                if !exports.constructor
                    && !module.starts_with('.')
                    && !self.has_alternate_module(&absolute) =>
            {
                Lookup::Found(Base::Outside(absolute, name.to_owned()))
            }
            _ => Lookup::Unknown,
        }
    }

    /// The route of `from module import ..` in `path`, `absolute` being the module it spells.
    fn route_from(
        &self,
        path: &str,
        module: &str,
        absolute: &str,
        exports: &mut Exports<'a>,
    ) -> Route {
        let route = if self.sibling_module(path, module)
            || exports.constructor
                && module.starts_with('.')
                && !routes::regular_packages(path, self.paths)
        {
            Route::Unproved
        } else if exports.constructor {
            self.constructor_route(absolute)
        } else {
            self.import_route(absolute)
        };
        if !matches!(route, Route::File(_)) {
            exports.look_for(&absolute.replace('.', "/"));
        }
        route
    }

    fn exported(&'a self, path: &str, name: &str, exports: &mut Exports<'a>) -> Lookup<'a> {
        let key = (path.to_owned(), name.to_owned());
        if let Some(lookup) = exports.seen.get(&key) {
            return lookup.clone();
        }
        exports.seen.insert(key.clone(), Lookup::Unknown);
        let lookup = self.exported_inner(path, name, exports);
        exports.seen.insert(key, lookup.clone());
        lookup
    }

    fn exported_inner(&'a self, path: &str, name: &str, exports: &mut Exports<'a>) -> Lookup<'a> {
        let Some((&path, module)) = self.modules.get_key_value(path) else {
            return Lookup::Unknown;
        };
        if !module.normalized_names
            || module.globals.contains(name)
            || self.mutated(path, name)
            || module.suite.damaged(name)
        {
            return Lookup::Unknown;
        }
        let package = path.strip_suffix("/__init__.py");
        let child = package.map(|dir| format!("{dir}/{name}"));
        if let Some(child) = &child {
            exports.look_for(child);
        }
        if exports.constructor
            && (!exports.wide && !module.suite.stars.is_empty()
                || self.writes.import_rebound(path, name)
                || exports.test_changes.is_some_and(|changes| {
                    changes.rebound(path, name) || changes.slot(path, name)
                })
                // An imported child can replace the package attribute.
                || child.is_some_and(|child| routes::has_root(&child, self.paths)))
        {
            return Lookup::Unknown;
        }
        let mut result = if module.suite.names.contains_key(name) {
            match module
                .suite
                .single(name)
                .or_else(|| exports.overload_implementation(path, module, name))
            {
                Some(Binding {
                    value: Value::Function(_),
                    statement,
                    ..
                }) if exports.functions
                    && class_decorators::preserves_binding(self, path, statement) =>
                {
                    Lookup::Function(path, statement)
                }
                Some(Binding {
                    value: Value::Class(class),
                    ..
                }) => Lookup::Found(Base::Class(path, class)),
                Some(Binding {
                    value:
                        Value::Import {
                            module,
                            member: Some(member),
                        },
                    ..
                }) if !exports.constructor
                    || exports.wide
                    || exports.functions
                    || package.is_some() =>
                {
                    // A declared binding whose import cannot be proved still competes.
                    match self.imported(path, module, member, exports) {
                        found @ (Lookup::Found(_) | Lookup::Function(..)) => found,
                        _ => Lookup::Unknown,
                    }
                }
                _ => Lookup::Unknown,
            }
        } else if module.suite.names.contains_key("__getattr__") {
            Lookup::Unknown
        } else {
            Lookup::Absent
        };
        for star in &module.suite.stars {
            let Some(from) = star.child_by_field_name("module_name") else {
                return Lookup::Unknown;
            };
            if star.parent() != Some(module.file.tree.root_node()) || star.has_error() {
                return Lookup::Unknown;
            }
            let from = module.file.node_text(&from);
            let found = if exports.wide {
                // As `from source import name`; `__all__` leaves no class out.
                self.imported(path, from, name, exports)
            } else {
                let Some(absolute) = import_path(path, from) else {
                    return Lookup::Unknown;
                };
                let Route::File(source) = self.import_route(&absolute) else {
                    return Lookup::Unknown;
                };
                let Some(provider) = self.modules.get(source.as_str()) else {
                    return Lookup::Unknown;
                };
                if private_star_name(name, provider) && !self.mutated(&source, "__all__") {
                    continue;
                }
                self.exported(&source, name, exports)
            };
            match found {
                Lookup::Absent => {}
                Lookup::Found(_) if matches!(result, Lookup::Absent) => result = found,
                Lookup::Found(Base::Class(file, class))
                    if exports.wide
                        && matches!(&result, Lookup::Found(Base::Class(first, node))
                            if *first == file && node.start_byte() == class.start_byte()) => {}
                _ => return Lookup::Unknown,
            }
        }
        result
    }

    /// Whether every module asked, and every `__init__.py` above one, answers an import as its
    /// code reads: it has no hook and does not rewrite what it is, and no star source of it can
    /// hand it one of these names. In a cycle a package can be asked before its own binding ran.
    fn quiet(&'a self, exports: &mut Exports<'a>) -> bool {
        let mut pending: Vec<_> = exports
            .asked()
            .filter(|path| self.paths.contains(path))
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(path) = pending.pop() {
            if !seen.insert(path.clone()) {
                continue;
            }
            let Some(module) = self.modules.get(path.as_str()) else {
                return false;
            };
            if !module.normalized_names
                || module.handles_imports()
                || MODULE_NAMES
                    .iter()
                    .any(|name| self.may_bind_global(&path, module, name))
            {
                return false;
            }
            for star in &module.suite.stars {
                let Some(from) = star.child_by_field_name("module_name") else {
                    return false;
                };
                let from = module.file.node_text(&from);
                let Some(absolute) = import_path(&path, from) else {
                    return false;
                };
                let Route::File(source) = self.route_from(&path, from, &absolute, exports) else {
                    return false;
                };
                for dependency in package_inits(&source).chain(std::iter::once(source.clone())) {
                    exports.files.insert(dependency.clone());
                    pending.push(dependency);
                }
                if !self
                    .modules
                    .get(source.as_str())
                    .is_some_and(|module| self.plain_all(&source, module))
                {
                    return false;
                }
            }
        }
        true
    }

    /// The module binds `name`, declares it `global`, or a visible write gives it.
    fn may_bind_global(&self, path: &str, module: &Module<'_>, name: &str) -> bool {
        module.suite.names.contains_key(name)
            || module.suite.damaged(name)
            || module.globals.contains(name)
            || self.writes.import_rebound(path, name)
            || self.mutated(path, name)
    }

    /// No `__all__`, or one plain list or tuple of plain strings without a dunder name, and no
    /// visible write to it.
    fn plain_all(&self, path: &str, module: &Module<'_>) -> bool {
        !module.globals.contains("__all__")
            && !module.suite.damaged("__all__")
            && !self.writes.import_rebound(path, "__all__")
            && !self.mutated(path, "__all__")
            && *module.plain_all.get_or_init(|| plain_all_list(module.file))
    }
}

fn package_inits(path: &str) -> impl Iterator<Item = String> + '_ {
    path.match_indices('/')
        .map(|(slash, _)| format!("{}/__init__.py", &path[..slash]))
}

impl Module<'_> {
    /// The code uses `sys.modules` or a name that says where imports lead.
    pub(super) fn handles_imports(&self) -> bool {
        *self
            .import_machinery
            .get_or_init(|| import_machinery(self.file))
    }
}

fn import_machinery(file: &ParsedFile) -> bool {
    let names = [
        "__path__",
        "__spec__",
        "__package__",
        "__import__",
        "meta_path",
    ];
    if !file.source.contains("modules") && !names.iter().any(|name| file.source.contains(name)) {
        return false;
    }
    let mut sys_names = BTreeSet::from(["sys"]);
    let mut modules_receivers = BTreeSet::new();
    for node in descendants(file.tree.root_node()) {
        match node.kind() {
            "identifier" if names.contains(&file.node_text(&node)) => return true,
            "import_statement" | "import_from_statement" => {
                for (local, value) in imports(node, file) {
                    let Value::Import {
                        module: "sys",
                        member,
                    } = value
                    else {
                        continue;
                    };
                    if member == Some("modules") {
                        return true;
                    }
                    if member.is_none() {
                        sys_names.insert(local);
                    }
                }
            }
            "attribute"
                if node
                    .child_by_field_name("attribute")
                    .is_some_and(|attr| file.node_text(&attr) == "modules") =>
            {
                let mut object = node.child_by_field_name("object");
                while let Some(paren) =
                    object.filter(|node| node.kind() == "parenthesized_expression")
                {
                    object = children(paren).next();
                }
                if let Some(name) = object.filter(|node| node.kind() == "identifier") {
                    modules_receivers.insert(file.node_text(&name));
                }
            }
            _ => {}
        }
    }
    !sys_names.is_disjoint(&modules_receivers)
}

/// The names that say what a module is or how it is looked up.
const MODULE_NAMES: [&str; 5] = [
    "__getattr__",
    "__path__",
    "__package__",
    "__spec__",
    "__name__",
];

/// The uses of the name `__all__` in the syntax tree are none, or the one target of a plain list.
fn plain_all_list(file: &ParsedFile) -> bool {
    if !file.source.contains("__all__") {
        return true;
    }
    let root = file.tree.root_node();
    let mut uses = descendants(root)
        .filter(|node| node.kind() == "identifier" && file.node_text(node) == "__all__");
    let Some(name) = uses.next() else {
        return true;
    };
    let assignment = name.parent().filter(|node| {
        node.kind() == "assignment"
            && !node.has_error()
            && node.child_by_field_name("left") == Some(name)
            && node.parent().and_then(|statement| statement.parent()) == Some(root)
    });
    uses.next().is_none()
        && assignment
            .and_then(|node| node.child_by_field_name("right"))
            .filter(|value| matches!(value.kind(), "list" | "tuple"))
            .is_some_and(|value| {
                children(value).all(|item| {
                    plain_string(file, item)
                        .is_some_and(|item| !(item.starts_with("__") && item.ends_with("__")))
                })
            })
}

pub(super) fn private_star_name(name: &str, module: &super::Module<'_>) -> bool {
    if module.suite.damaged("__all__")
        || module.globals.contains("__all__")
        || !module.suite.stars.is_empty()
    {
        return false;
    }
    let Some(entries) = module.suite.names.get("__all__") else {
        return name.starts_with('_');
    };
    if module.file.source.matches("__all__").count() != 1 {
        return false;
    }
    let [entry] = entries.as_slice() else {
        return false;
    };
    if entry.statement.kind() != "assignment"
        || entry.statement.parent().and_then(|stmt| stmt.parent())
            != Some(module.file.tree.root_node())
    {
        return false;
    }
    let Some(value) = entry
        .statement
        .child_by_field_name("right")
        .filter(|node| matches!(node.kind(), "list" | "tuple"))
    else {
        return false;
    };
    children(value).all(|item| plain_string(module.file, item).is_some_and(|item| item != name))
}
