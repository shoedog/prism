use super::*;
use crate::framework_entries::routes::receivers::EntryKind;
use std::collections::BTreeSet;
use std::ops::Bound::{Included, Unbounded};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModuleLocation<'a> {
    Missing,
    Ambiguous,
    Namespace,
    File(&'a str),
}

pub(in crate::framework_entries::routes::receivers) struct ModuleIndex<'a> {
    paths: BTreeSet<&'a str>,
    bases: BTreeSet<&'a str>,
    explicit: Option<(&'a str, &'a str, String)>,
    selecting_entry: bool,
}

impl<'a> ModuleIndex<'a> {
    pub(in crate::framework_entries::routes::receivers) fn new(
        paths: impl IntoIterator<Item = &'a str>,
        fastapi: bool,
        entry: Option<&EntryKind>,
    ) -> Self {
        let paths: BTreeSet<_> = paths.into_iter().collect();
        let mut bases = BTreeSet::new();
        if fastapi {
            for &path in &paths {
                let Some(package) = path.strip_suffix("/__init__.py") else {
                    continue;
                };
                // An initializer below a namespace directory can still belong to an
                // enclosing package. A gap in the initializer chain is not a new base.
                let outer_package = package
                    .match_indices('/')
                    .map(|(end, _)| &package[..end])
                    .find(|dir| paths.contains(format!("{dir}/__init__.py").as_str()))
                    .unwrap_or(package);
                if let Some((base, _)) = outer_package.rsplit_once('/') {
                    bases.insert(base);
                }
            }
        }
        let explicit = match entry {
            Some(EntryKind::Python {
                module,
                binding,
                factory: false,
            }) if fastapi => {
                let qualified = module.replace('.', "/");
                let mut matches = paths.iter().copied().filter_map(|path| {
                    let stem = module_stem(path)?;
                    let base = stem.strip_suffix(&qualified)?;
                    if base.is_empty() {
                        Some((path, base))
                    } else {
                        Some((path, base.strip_suffix('/')?))
                    }
                });
                matches
                    .next()
                    .filter(|_| matches.next().is_none())
                    .map(|(path, base)| (path, base, binding.clone()))
            }
            _ => None,
        };
        Self {
            paths,
            bases,
            explicit,
            selecting_entry: entry.is_some(),
        }
    }

    fn base(&self, path: &str) -> &'a str {
        if let Some((_, base, _)) = self.explicit {
            if base.is_empty()
                || path
                    .strip_prefix(base)
                    .is_some_and(|rest| rest.starts_with('/'))
            {
                return base;
            }
        }
        path.match_indices('/')
            .rev()
            .map(|(end, _)| &path[..end])
            .find_map(|dir| self.bases.get(dir).copied())
            .unwrap_or("")
    }

    fn locate(&self, path: &str) -> ModuleLocation<'a> {
        use ModuleLocation::*;
        if path
            .match_indices('/')
            .any(|(end, _)| self.paths.contains(format!("{}.py", &path[..end]).as_str()))
        {
            return Missing;
        }
        let module = self.paths.get(format!("{path}.py").as_str());
        let package = self.paths.get(format!("{path}/__init__.py").as_str());
        match (module, package) {
            (Some(_), Some(_)) => Ambiguous,
            (Some(file), None) | (None, Some(file)) => File(file),
            _ => {
                let prefix = format!("{path}/");
                if self
                    .paths
                    .range::<str, _>((Included(prefix.as_str()), Unbounded))
                    .next()
                    .is_some_and(|file| file.starts_with(&prefix))
                {
                    Namespace
                } else {
                    Missing
                }
            }
        }
    }
}

fn path_at_base<'p>(path: &'p str, base: &str) -> Option<&'p str> {
    if base.is_empty() {
        Some(path)
    } else {
        path.strip_prefix(base)?.strip_prefix('/')
    }
}

fn module_stem(path: &str) -> Option<&str> {
    let stem = path.strip_suffix(".py")?;
    Some(stem.strip_suffix("/__init__").unwrap_or(stem))
}

impl<'a> PythonBindings<'a> {
    pub(crate) fn python_paths(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.modules.paths.iter().copied()
    }

    pub(crate) fn module_base(&self, file: &ParsedFile) -> &'a str {
        self.modules.base(&file.path)
    }

    pub(crate) fn import_module(&self, file: &ParsedFile, node: Node<'_>) -> Option<String> {
        self.import_module_in_base(file, node, self.module_base(file))
    }

    pub(crate) fn import_module_in_base(
        &self,
        file: &ParsedFile,
        node: Node<'_>,
        base: &str,
    ) -> Option<String> {
        absolute_module(path_at_base(&file.path, base)?, source_path(file, node))
    }

    pub(crate) fn qualified_module(&self, file: &ParsedFile) -> Option<String> {
        self.qualified_module_in_base(file, self.module_base(file))
    }

    pub(crate) fn qualified_module_in_base(&self, file: &ParsedFile, base: &str) -> Option<String> {
        Some(module_stem(path_at_base(&file.path, base)?)?.replace('/', "."))
    }

    pub(crate) fn module_location(
        &self,
        from: Option<&ParsedFile>,
        module: &str,
    ) -> ModuleLocation<'a> {
        self.module_location_in_base(module, from.map_or("", |file| self.module_base(file)))
    }

    pub(crate) fn module_location_in_base(&self, module: &str, base: &str) -> ModuleLocation<'a> {
        use ModuleLocation::*;
        let path = module.replace('.', "/");
        if base.is_empty() {
            return self.modules.locate(&path);
        }
        let based = self.modules.locate(&format!("{base}/{path}"));
        if based == Missing {
            return Missing;
        }
        if path
            .match_indices('/')
            .map(|(end, _)| &path[..end])
            .chain([path.as_str()])
            .any(|prefix| self.modules.locate(prefix) != Missing)
        {
            return Ambiguous;
        }
        based
    }

    pub(crate) fn module_file(
        &self,
        from: Option<&ParsedFile>,
        module: &str,
    ) -> Option<&'a ParsedFile> {
        self.module_file_in_base(module, from.map_or("", |file| self.module_base(file)))
    }

    pub(crate) fn module_file_in_base(&self, module: &str, base: &str) -> Option<&'a ParsedFile> {
        let ModuleLocation::File(path) = self.module_location_in_base(module, base) else {
            return None;
        };
        self.files.get(path).copied()
    }

    pub(crate) fn source_module(&self, from: Option<&ParsedFile>, module: &str) -> bool {
        match self.module_location(from, module) {
            ModuleLocation::File(_) | ModuleLocation::Namespace => true,
            ModuleLocation::Ambiguous => self.fastapi,
            ModuleLocation::Missing => false,
        }
    }

    pub(crate) fn native_module(&self, from: &ParsedFile, module: &str) -> bool {
        let (root, native) = match self.fastapi {
            false => ("flask", matches!(module, "flask" | "flask.views")),
            true if matches!(module, "starlette" | "starlette.routing") => ("starlette", true),
            true => ("fastapi", matches!(module, "fastapi" | "fastapi.routing")),
        };
        native && self.unshadowed_external(from, root)
    }

    pub(super) fn unshadowed_external(&self, from: &ParsedFile, module: &str) -> bool {
        self.modules.locate(&module.replace('.', "/")) == ModuleLocation::Missing
            && self.module_location(Some(from), module) == ModuleLocation::Missing
    }

    pub(crate) fn scheduled_member(
        &self,
        file: &'a ParsedFile,
        name: &str,
        before: usize,
    ) -> Result<bool, ()> {
        let writes = &self.writes[file.path.as_str()];
        let root = file.tree.root_node();
        if !writes.module_sites("__getattr__").is_empty()
            || writes
                .wildcard(root)
                .iter()
                .any(|node| node.start_byte() < before)
        {
            return Err(());
        }
        if !writes
            .module_sites(name)
            .iter()
            .any(|node| node.start_byte() < before)
        {
            return Ok(false);
        }
        self.certify(file, root, name).map_err(|_| ())?;
        if self
            .reaching(file, root, name, before)
            .is_some_and(|node| direct(node, root))
        {
            Ok(true)
        } else {
            Err(())
        }
    }

    /// A direct, certified module binding to an app can seed a replay even when its
    /// constructor options or escape withhold route installation on that app.
    pub(crate) fn fastapi_entry(&self, file: &'a ParsedFile) -> bool {
        let module = file.tree.root_node();
        if module.has_error()
            || self
                .qualified_module(file)
                .as_deref()
                .and_then(|name| self.module_file(Some(file), name))
                .is_none_or(|owner| owner.path != file.path)
        {
            return false;
        }
        if self.modules.selecting_entry {
            return self
                .modules
                .explicit
                .as_ref()
                .is_some_and(|(path, _, name)| {
                    *path == file.path && self.fastapi_app_binding(file, name)
                });
        }
        self.writes[file.path.as_str()]
            .names(module)
            .any(|name| self.fastapi_app_binding(file, name))
    }

    fn fastapi_app_binding(&self, file: &'a ParsedFile, name: &str) -> bool {
        let module = file.tree.root_node();
        // #1059: "an object's escape refuses only that object's own registrations".
        // The allocation seeds module replay so imports can establish other objects' history.
        self.reaching(file, module, name, module.end_byte()).is_some_and(|node| {
            matches!(self.bound(PythonMember { file, node }, name, &SetupContext::default(), 24),
                PythonValue::Router(router) if node.kind() == "assignment"
                    && node.child_by_field_name("right").map(ungroup) == Some(router.allocation.node)
                    && router.kind == PythonKind::FastApiApp
                    && router.identity.file == file.path && router.identity.binding == name)
        })
    }
}
