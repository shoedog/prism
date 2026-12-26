use super::bindings::{children, plain_string, Value};
use super::mutations::Changes;
use super::{import_path, routes, Route, Universe};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Clone)]
pub(super) enum Base<'a> {
    Class(&'a str, Node<'a>),
    Outside(String, String),
}

#[derive(Clone)]
enum Lookup<'a> {
    Found(Base<'a>),
    Absent,
    Unknown,
}

#[derive(Default)]
pub(super) struct Exports<'a> {
    seen: BTreeMap<(String, String), Lookup<'a>>,
    constructor: bool,
    test_changes: Option<&'a Changes>,
}

impl<'a> Exports<'a> {
    pub(super) fn dependencies(&self) -> impl Iterator<Item = String> + '_ {
        self.seen.keys().flat_map(|(path, _)| {
            std::iter::once(path.clone()).chain(
                path.match_indices('/')
                    .map(|(slash, _)| format!("{}/__init__.py", &path[..slash])),
            )
        })
    }

    pub(super) fn constructors(test_changes: Option<&'a Changes>) -> Self {
        Self {
            constructor: true,
            test_changes,
            ..Self::default()
        }
    }

    pub(super) fn class(
        &mut self,
        universe: &'a Universe<'a>,
        path: &str,
        module: &str,
        member: &str,
    ) -> Option<(&'a str, &'a str)> {
        let Lookup::Found(Base::Class(file, class)) = universe.imported(path, module, member, self)
        else {
            return None;
        };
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
        if self.sibling_module(path, module) {
            return Lookup::Unknown;
        }
        let route = if exports.constructor {
            if module.starts_with('.') && !routes::regular_packages(path, self.paths) {
                return Lookup::Unknown;
            }
            self.constructor_route(&absolute)
        } else {
            self.import_route(&absolute)
        };
        match route {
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
        if exports.constructor
            && (!module.suite.stars.is_empty()
                || self.writes.import_rebound(path, name)
                || exports.test_changes.is_some_and(|changes| {
                    changes.rebound(path, name) || changes.slot(path, name)
                })
                // An imported child can replace the package attribute.
                || package.is_some_and(|dir| routes::has_root(&format!("{dir}/{name}"), self.paths)))
        {
            return Lookup::Unknown;
        }
        let mut result = if module.suite.names.contains_key(name) {
            match module.suite.single(name).map(|binding| binding.value) {
                Some(Value::Class(class)) => Lookup::Found(Base::Class(path, class)),
                Some(Value::Import {
                    module,
                    member: Some(member),
                }) if !exports.constructor || package.is_some() => {
                    // A declared binding whose import cannot be proved still competes.
                    match self.imported(path, module, member, exports) {
                        Lookup::Found(base) => Lookup::Found(base),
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
            let Some(absolute) = import_path(path, module.file.node_text(&from)) else {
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
            match self.exported(&source, name, exports) {
                Lookup::Absent => {}
                found @ Lookup::Found(_) if matches!(result, Lookup::Absent) => result = found,
                _ => return Lookup::Unknown,
            }
        }
        result
    }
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
