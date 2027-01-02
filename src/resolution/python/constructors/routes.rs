use super::{stdlib, Module, Universe, Value};
use std::collections::BTreeSet;

#[derive(PartialEq, Eq)]
pub(super) enum Route {
    File(String),
    Outside,
    Unproved,
}

pub(super) fn route(module: &str, paths: &BTreeSet<String>) -> Route {
    if !module.split('.').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .enumerate()
                .all(|(i, b)| b == b'_' || b.is_ascii_alphabetic() || (i > 0 && b.is_ascii_digit()))
    }) {
        return Route::Unproved;
    }
    let mut prefix = String::new();
    let mut parts = module.split('.').peekable();
    let top = parts.peek().copied().unwrap_or_default();
    let stem = module.replace('.', "/");
    if stdlib::module(top) {
        return if has_root(top, paths) {
            Route::Unproved
        } else {
            Route::Outside
        };
    }
    while let Some(part) = parts.next() {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(part);
        if paths.contains(&format!("{prefix}/"))
            || extension_at(&prefix, paths)
            || extension_at(&format!("{prefix}/__init__"), paths)
            || parts.peek().is_some() && paths.contains(&format!("{prefix}.py"))
        {
            return Route::Unproved;
        }
    }
    let flat = format!("{stem}.py");
    let package = format!("{stem}/__init__.py");
    match (paths.contains(&flat), paths.contains(&package)) {
        (true, true) => Route::Unproved,
        (true, false) => Route::File(flat),
        (false, true) => Route::File(package),
        (false, false) if has_root(top, paths) => Route::Unproved,
        (false, false) => Route::Outside,
    }
}

pub(super) fn extension_at(stem: &str, paths: &BTreeSet<String>) -> bool {
    let prefix = format!("{stem}.");
    let bytecode = format!("{stem}.pyc");
    paths
        .range(prefix.clone()..)
        .take_while(|p| p.starts_with(&prefix))
        .any(|p| p.ends_with(".pyd") || p.ends_with(".so") || p == &bytecode)
}

pub(super) fn has_root(name: &str, paths: &BTreeSet<String>) -> bool {
    let dir = format!("{name}/");
    extension_at(name, paths)
        || paths.contains(&format!("{name}.py"))
        || paths
            .range(dir.clone()..)
            .next()
            .is_some_and(|p| p.starts_with(&dir))
}

pub(super) fn import_path(file: &str, module: &str) -> Option<String> {
    if !module.starts_with('.') {
        return Some(module.to_owned());
    }
    let level = module.bytes().take_while(|&b| b == b'.').count();
    let (dir, _) = file.rsplit_once('/')?;
    let mut parts: Vec<_> = dir.split('/').collect();
    parts.truncate(parts.len().checked_sub(level - 1)?);
    if parts.is_empty() {
        return None;
    }
    let relative = &module[level..];
    if !relative.is_empty() {
        parts.push(relative);
    }
    Some(parts.join("."))
}

pub(super) fn regular_packages(file: &str, paths: &BTreeSet<String>) -> bool {
    file.match_indices('/')
        .all(|(end, _)| paths.contains(&format!("{}/__init__.py", &file[..end])))
}

impl Universe<'_> {
    pub(super) fn constructor_route(&self, module: &str) -> Route {
        let top = module.split('.').next().unwrap_or_default();
        // An alternate regular package can redirect the whole route. A nested
        // flat module only competes when its suffix matches the full import.
        if self.alternate_package_names.contains(top) || self.has_alternate_module(module) {
            return Route::Unproved;
        }
        match self.import_route(module) {
            Route::File(file) if regular_packages(&file, self.paths) => Route::File(file),
            _ => Route::Unproved,
        }
    }

    // A present declaration must name the same submodule that Python would load
    // on a from-import. A class or other attribute can occupy that name instead.
    pub(super) fn package_hop(&self, package: &str, submodule: &str) -> Option<(String, bool)> {
        let init = format!("{}/__init__.py", package.replace('.', "/"));
        let child = format!("{package}.{submodule}");
        if !self.paths.contains(&init) {
            return Some((child, false));
        }
        let facts = self.modules.get(init.as_str())?;
        if facts.suite.damaged(submodule)
            || facts.globals.contains(submodule)
            || self.writes.rebound(&init, submodule)
            || facts.suite.names.contains_key("__getattr__")
        {
            return None;
        }
        if !facts.suite.names.contains_key(submodule) {
            return facts.suite.stars.is_empty().then_some((child, false));
        }
        let Value::Import { module, member } = facts.unique(submodule)?.value else {
            return None;
        };
        let resolved = import_path(&init, module)?;
        ((resolved.as_str(), member) == (package, Some(submodule))
            || (resolved.as_str(), member) == (child.as_str(), None))
            .then_some((child, true))
    }

    /// `from package import submodule` where only the star imports of the package's
    /// `__init__` leave a doubt: every star names a file, and none of them binds the name.
    pub(super) fn stars_leave_out(
        &self,
        package: &str,
        submodule: &str,
        files: &mut BTreeSet<String>,
    ) -> bool {
        let mut pending = vec![format!("{}/__init__.py", package.replace('.', "/"))];
        let mut seen = BTreeSet::new();
        while let Some(file) = pending.pop() {
            if !seen.insert(file.clone()) {
                continue;
            }
            let Some(facts) = self.modules.get(file.as_str()) else {
                return false;
            };
            files.insert(file.clone());
            if !facts.normalized_names
                || facts.suite.damaged(submodule)
                || facts.globals.contains(submodule)
                || self.writes.rebound(&file, submodule)
                || facts.suite.names.contains_key("__getattr__")
                || facts.suite.names.contains_key(submodule)
            {
                return false;
            }
            for star in &facts.suite.stars {
                let from = star.child_by_field_name("module_name");
                let source = from
                    .and_then(|from| import_path(&file, facts.file.node_text(&from)))
                    .map(|source| self.import_route(&source));
                let Some(Route::File(source)) = source else {
                    return false;
                };
                pending.push(source);
            }
        }
        true
    }

    fn constructor_hop(&self, package: &str, submodule: &str) -> Option<(String, bool)> {
        let (child, declared) = self.package_hop(package, submodule)?;
        let init = format!("{}/__init__.py", package.replace('.', "/"));
        let facts = self.modules.get(init.as_str())?;
        (facts.normalized_names && !self.writes.import_rebound(&init, submodule))
            .then_some((child, declared))
    }

    pub(super) fn constructor_member(
        &self,
        file: &str,
        expression: &str,
        at: usize,
    ) -> Option<(String, String)> {
        let module = self.modules.get(file)?;
        let (head, _) = expression.split_once('.')?;
        let (parent, imported, suffix) = module.import_binding(expression, at)?;
        if self.writes.import_rebound(file, head)
            || self.sibling_module(file, parent)
            || parent.starts_with('.') && !regular_packages(file, self.paths)
        {
            return None;
        }
        let absolute = import_path(file, parent)?;
        let mut package = absolute.as_str();
        // A dotted import alias may read intermediate attributes from the
        // parent package as Python obtains the alias.
        if imported.is_none() {
            for (end, _) in absolute.match_indices('.') {
                let member = absolute[end + 1..].split('.').next()?;
                self.constructor_hop(&absolute[..end], member)?;
            }
        }
        let mut hops = imported.into_iter().chain(suffix.split('.')).peekable();
        let mut loaded = String::new();
        while let Some(name) = hops.next() {
            if hops.peek().is_none() {
                return Some((package.to_owned(), name.to_owned()));
            }
            let (child, declared) = self.constructor_hop(package, name)?;
            if !declared
                && !(loaded.is_empty() && imported.is_some())
                && !self.loads_submodule(module, head, &child, at)
            {
                return None;
            }
            loaded = child;
            package = &loaded;
        }
        None
    }
    fn loads_submodule(&self, origin: &Module<'_>, head: &str, module: &str, at: usize) -> bool {
        origin.suite.names.get(head).is_some_and(|entries| {
            entries.iter().any(|binding| {
                let node = binding.statement;
                if !binding.direct || node.kind() != "import_statement" || node.end_byte() > at {
                    return false;
                }
                let mut cursor = node.walk();
                let found = node
                    .children_by_field_name("name", &mut cursor)
                    .any(|name| {
                        let name = name.child_by_field_name("name").unwrap_or(name);
                        let name = origin.file.node_text(&name);
                        let loads = name == module
                            || name
                                .strip_prefix(module)
                                .is_some_and(|rest| rest.starts_with('.'));
                        loads
                            && matches!(self.constructor_route(name), Route::File(file)
                        if self.modules.contains_key(file.as_str()))
                    });
                found
            })
        })
    }
}
