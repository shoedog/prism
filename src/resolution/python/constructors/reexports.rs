use super::bindings::{children, Value};
use super::{import_path, Route, Universe};
use std::collections::BTreeSet;
use tree_sitter::Node;

pub(super) enum Base<'a> {
    Class(&'a str, Node<'a>),
    Outside(String, String),
}

enum Lookup<'a> {
    Found(Base<'a>),
    Absent,
    Unknown,
}

impl<'a> Universe<'a> {
    pub(super) fn imported_base(
        &'a self,
        path: &str,
        module: &str,
        name: &str,
    ) -> Option<Base<'a>> {
        if let Lookup::Found(base) = self.imported(path, module, name, &mut BTreeSet::new()) {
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
        active: &mut BTreeSet<(String, String)>,
    ) -> Lookup<'a> {
        let Some(absolute) = import_path(path, module) else {
            return Lookup::Unknown;
        };
        match self.import_route(&absolute) {
            Route::File(path) => self.exported(&path, name, active),
            Route::Outside if !module.starts_with('.') && !self.has_alternate_module(&absolute) => {
                Lookup::Found(Base::Outside(absolute, name.to_owned()))
            }
            _ => Lookup::Unknown,
        }
    }

    fn exported(
        &'a self,
        path: &str,
        name: &str,
        active: &mut BTreeSet<(String, String)>,
    ) -> Lookup<'a> {
        let key = (path.to_owned(), name.to_owned());
        if !active.insert(key.clone()) {
            return Lookup::Unknown;
        }
        let lookup = self.exported_inner(path, name, active);
        active.remove(&key);
        lookup
    }

    fn exported_inner(
        &'a self,
        path: &str,
        name: &str,
        active: &mut BTreeSet<(String, String)>,
    ) -> Lookup<'a> {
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
        let mut result = if module.suite.names.contains_key(name) {
            match module.suite.single(name).map(|binding| binding.value) {
                Some(Value::Class(class)) => Lookup::Found(Base::Class(path, class)),
                Some(Value::Import {
                    module,
                    member: Some(member),
                }) => {
                    // A declared binding whose import cannot be proved still competes.
                    match self.imported(path, module, member, active) {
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
            if provider.file.tree.root_node().has_error() {
                return Lookup::Unknown;
            }
            if private_star_name(name, provider) && !self.mutated(&source, "__all__") {
                continue;
            }
            match self.exported(&source, name, active) {
                Lookup::Absent => {}
                found @ Lookup::Found(_) if matches!(result, Lookup::Absent) => result = found,
                _ => return Lookup::Unknown,
            }
        }
        result
    }
}

fn private_star_name(name: &str, module: &super::Module<'_>) -> bool {
    let Some(entries) = module.suite.names.get("__all__") else {
        return name.starts_with('_');
    };
    if module.file.source.matches("__all__").count() != 1 || module.globals.contains("__all__") {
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
    value.named_child_count() == 0
        || children(value).all(|item| {
            if item.kind() != "string" {
                return false;
            }
            let literal = module.file.node_text(&item);
            literal
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .or_else(|| {
                    literal
                        .strip_prefix('\'')
                        .and_then(|s| s.strip_suffix('\''))
                })
                .is_some_and(|item| !item.contains('\\') && item != name)
        })
}
