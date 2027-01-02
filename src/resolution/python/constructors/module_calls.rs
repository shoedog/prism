//! Exact `m.f()` links through a direct module import (#1087).

use super::bindings::ancestors;
use super::mutations::{special_slot, Changes};
use super::routes::{has_root, regular_packages};
use super::{import_path, source_call, CallGraph, CallSiteOrigin, FunctionId, Module, Position};
use super::{Route, Suite, Universe, Value};
use crate::ast::ParsedFile;
use crate::call_graph::CallSite;
use crate::resolution::python::local_names::{FileScopes, Read};
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use std::collections::BTreeMap;
use tree_sitter::Node;

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct ModuleCalls(BTreeMap<String, BTreeMap<Position, FunctionId>>);

pub(super) fn index<'a>(universe: &Universe<'a>, cg: &CallGraph) -> ModuleCalls {
    let mut out = ModuleCalls::default();
    if universe.listing_failed {
        return out;
    }
    let test_writes = test_writes_by_file(universe);
    let proofs_for = |calling_test_writes| {
        Proofs::new(
            universe,
            &cg.python_local_names,
            &test_writes,
            calling_test_writes,
        )
    };
    let mut shared = proofs_for(&[]);
    let mut test_proofs = BTreeMap::new();
    let mut source_routes = SourceRoutes::default();
    let mut bodies = BTreeMap::new();
    for (caller, sites) in &cg.calls {
        let file = caller.file.as_str();
        let (Some(module), Some(scopes)) =
            (universe.modules.get(file), cg.python_local_names.get(file))
        else {
            continue;
        };
        if !module.normalized_names || module.file.tree.root_node().has_error() {
            continue;
        }
        let proofs = match test_writes.get(file) {
            Some(changes) => test_proofs
                .entry(file)
                .or_insert_with(|| proofs_for(changes.as_slice())),
            None => &mut shared,
        };
        for site in sites {
            if site.origin != CallSiteOrigin::Source
                || site.source_callee_name.is_some()
                || !site.qualifier.as_ref().is_some_and(|q| !q.contains('.'))
                || !cg.functions.contains_key(&site.callee_name)
            {
                continue;
            }
            let Some((call, _)) = source_call(site, module.file) else {
                continue;
            };
            let Some(head) = receiver(call, module.file) else {
                continue;
            };
            if crate::resolution::python::bare_import::private(&site.callee_name)
                && ancestors(call).any(|node| node.kind() == "class_definition")
            {
                continue;
            }
            let Some(import) =
                proofs.imported_module(file, module, scopes, call, head, &mut bodies)
            else {
                continue;
            };
            let Some(target) = proofs.target(&import, &site.callee_name, &mut source_routes) else {
                continue;
            };
            out.0
                .entry(file.to_owned())
                .or_default()
                .insert((site.start_byte, site.end_byte), target);
        }
    }
    out
}

fn receiver<'a>(call: Node<'a>, file: &'a ParsedFile) -> Option<&'a str> {
    let op = call.child_by_field_name("function")?;
    if op.kind() != "attribute" {
        return None;
    }
    let object = op.child_by_field_name("object")?;
    (object.kind() == "identifier").then(|| file.node_text(&object))
}

/// The nearest executing function body; the call graph has no record of a module-level
/// call. A class suite reads its own namespace. Definition headers can have different scopes.
fn executing_body(call: Node<'_>, has_scope: bool) -> Option<Node<'_>> {
    let mut child = call;
    for parent in ancestors(call) {
        match parent.kind() {
            "function_definition" if parent.child_by_field_name("body") == Some(child) => {
                return Some(child);
            }
            "function_definition" | "class_definition" | "decorator" => return None,
            "lambda"
            | "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression"
                if !has_scope =>
            {
                return None
            }
            _ => child = parent,
        }
    }
    None
}

struct ModuleImport {
    module: String,
    reads: AttributeReads,
}

enum AttributeReads {
    None,
    Last,
    All,
}

#[derive(Default)]
struct SourceRoutes<'a>(BTreeMap<String, Option<&'a str>>);

impl<'a> SourceRoutes<'a> {
    fn get(&mut self, universe: &Universe<'a>, module: &str) -> Option<&'a str> {
        if let Some(&path) = self.0.get(module) {
            return path;
        }
        let path = match universe.constructor_route(module) {
            Route::File(path) => universe
                .modules
                .get_key_value(path.as_str())
                .map(|(&path, _)| path),
            _ => None,
        };
        self.0.insert(module.to_owned(), path);
        path
    }
}

type TestWrites<'u, 'a> = BTreeMap<&'a str, Vec<&'u Changes>>;

/// A file sees its own test writes and writes from the packages that load it.
fn test_writes_by_file<'u, 'a>(universe: &'u Universe<'a>) -> TestWrites<'u, 'a> {
    let tests = &universe.writes.tests;
    let packages: BTreeMap<_, _> = tests
        .iter()
        .filter_map(|(file, changes)| Some((file.strip_suffix("/__init__.py")?, changes)))
        .collect();
    if packages.is_empty() {
        return tests
            .iter()
            .filter_map(|(file, changes)| {
                let (&path, _) = universe.modules.get_key_value(file.as_str())?;
                Some((path, vec![changes]))
            })
            .collect();
    }
    universe
        .modules
        .keys()
        .filter_map(|&file| {
            let stem = file.strip_suffix("/__init__.py").unwrap_or(file);
            let changes: Vec<_> = tests
                .get(file)
                .into_iter()
                .chain(
                    stem.match_indices('/')
                        .filter_map(|(end, _)| packages.get(&stem[..end]).copied()),
                )
                .collect();
            (!changes.is_empty()).then_some((file, changes))
        })
        .collect()
}

struct Proofs<'u, 'a> {
    universe: &'u Universe<'a>,
    scopes: &'u BTreeMap<String, FileScopes>,
    test_writes: &'u TestWrites<'u, 'a>,
    calling_test_writes: &'u [&'u Changes],
    routes: BTreeMap<String, Option<&'a str>>,
    packages: BTreeMap<String, bool>,
    attributes: BTreeMap<String, bool>,
    dotted: BTreeMap<String, bool>,
    targets: BTreeMap<(&'a str, String), Option<FunctionId>>,
}

impl<'u, 'a> Proofs<'u, 'a> {
    fn new(
        universe: &'u Universe<'a>,
        scopes: &'u BTreeMap<String, FileScopes>,
        test_writes: &'u TestWrites<'u, 'a>,
        calling_test_writes: &'u [&'u Changes],
    ) -> Self {
        Self {
            universe,
            scopes,
            test_writes,
            calling_test_writes,
            routes: BTreeMap::new(),
            packages: BTreeMap::new(),
            attributes: BTreeMap::new(),
            dotted: BTreeMap::new(),
            targets: BTreeMap::new(),
        }
    }

    fn changed(&self, file: &str, name: &str) -> bool {
        // The shared write census interprets these spellings as class slots.
        special_slot(name)
            || std::iter::once(&self.universe.writes.repository)
                .chain(self.calling_test_writes.iter().copied())
                .chain(self.test_writes.get(file).into_iter().flatten().copied())
                .any(|changes| changes.rebound(file, name) || changes.any_name(file))
    }

    fn imported_module(
        &self,
        file: &'a str,
        module: &Module<'a>,
        scopes: &FileScopes,
        call: Node<'a>,
        head: &str,
        bodies: &mut BTreeMap<(&'a str, usize), Suite<'a>>,
    ) -> Option<ModuleImport> {
        if head.starts_with('_') && !head.starts_with("__") && head[1..].contains("__") {
            return None;
        }
        let read = scopes.read(call.start_byte(), head);
        if matches!(read, Some(Read::Other)) {
            return None;
        }
        let body = executing_body(call, read.is_some())?;
        let local = matches!(read, Some(Read::Imports(_)));
        if module.namespace(Some(scopes)).escapes() {
            return None;
        }
        let binding = match read {
            Some(Read::Imports(_)) => bodies
                .entry((file, body.start_byte()))
                .or_insert_with(|| Suite::read(body, module.file))
                .single(head)?,
            Some(Read::Module) => {
                if self.changed(file, head) {
                    return None;
                }
                module
                    .unique(head)
                    .filter(|_| module.suite.stars.is_empty())?
            }
            _ => return None,
        };
        if binding.statement.end_byte() > call.start_byte() {
            return None;
        }
        let Value::Import { module, member } = binding.value else {
            return None;
        };
        let spelled: String = module.split_whitespace().collect();
        if self.universe.sibling_module(file, &spelled)
            || spelled.starts_with('.') && !regular_packages(file, self.universe.paths)
        {
            return None;
        }
        let mut module = import_path(file, &spelled)?;
        let reads = if let Some(member) = member {
            module.push('.');
            module.push_str(member);
            AttributeReads::Last
        } else if module.contains('.') {
            AttributeReads::All
        } else {
            AttributeReads::None
        };
        if !local && self.has_child(file, head) {
            let dir = file.strip_suffix("/__init__.py")?.replace('/', ".");
            if module != format!("{dir}.{head}") {
                return None;
            }
        }
        Some(ModuleImport { module, reads })
    }

    fn target(
        &mut self,
        import: &ModuleImport,
        name: &str,
        source_routes: &mut SourceRoutes<'a>,
    ) -> Option<FunctionId> {
        let path = self.route(&import.module, source_routes)?;
        let attributes = match import.reads {
            AttributeReads::None => true,
            AttributeReads::Last => self.attribute(&import.module),
            AttributeReads::All => self.dotted_attributes(&import.module),
        };
        if !attributes {
            return None;
        }
        let key = (path, name.to_owned());
        if let Some(target) = self.targets.get(&key) {
            return target.clone();
        }
        let target = self.definition(path, name);
        self.targets.insert(key, target.clone());
        target
    }

    fn route(&mut self, module: &str, source_routes: &mut SourceRoutes<'a>) -> Option<&'a str> {
        if let Some(path) = self.routes.get(module) {
            return *path;
        }
        let path = source_routes.get(self.universe, module).filter(|path| {
            let stem = path.strip_suffix("/__init__.py").unwrap_or(path);
            stem.rsplit_once('/')
                .is_none_or(|(package, _)| self.load_package(package, source_routes))
                && self.module_is_stable(path)
        });
        self.routes.insert(module.to_owned(), path);
        path
    }

    /// Loading a package needs its path and registry entry, independent of any
    /// later read of a child attribute.
    fn load_package(&mut self, package: &str, source_routes: &mut SourceRoutes<'a>) -> bool {
        if let Some(&loaded) = self.packages.get(package) {
            return loaded;
        }
        let init = format!("{package}/__init__.py");
        let loaded = package
            .rsplit_once('/')
            .is_none_or(|(parent, _)| self.load_package(parent, source_routes))
            && self
                .universe
                .modules
                .get(init.as_str())
                .is_some_and(|facts| {
                    facts.normalized_names
                        && !facts.file.tree.root_node().has_error()
                        && !facts.path_changed
                        && !facts.suite.names.contains_key("__path__")
                        && !facts.globals.contains("__path__")
                        && !self.changed(&init, "__path__")
                        && !facts.namespace(self.scopes.get(&init)).registry
                });
        self.packages.insert(package.to_owned(), loaded);
        loaded
    }

    fn dotted_attributes(&mut self, module: &str) -> bool {
        let Some((parent, _)) = module.rsplit_once('.') else {
            return true;
        };
        if let Some(&proved) = self.dotted.get(module) {
            return proved;
        }
        let proved = self.dotted_attributes(parent) && self.attribute(module);
        self.dotted.insert(module.to_owned(), proved);
        proved
    }

    fn attribute(&mut self, module: &str) -> bool {
        if let Some(&proved) = self.attributes.get(module) {
            return proved;
        }
        let proved = module.rsplit_once('.').is_some_and(|(parent, child)| {
            let init = format!("{}/__init__.py", parent.replace('.', "/"));
            let Some(facts) = self.universe.modules.get(init.as_str()) else {
                return false;
            };
            let namespace = facts.namespace(self.scopes.get(&init));
            facts.suite.stars.is_empty()
                && !facts.globals.contains("__getattr__")
                && !namespace.own
                && !self.changed(&init, "__getattr__")
                && !self.changed(&init, child)
                && self.universe.package_hop(parent, child).is_some()
        });
        self.attributes.insert(module.to_owned(), proved);
        proved
    }

    fn module_is_stable(&self, path: &str) -> bool {
        let module = &self.universe.modules[path];
        module.normalized_names
            && !module.file.tree.root_node().has_error()
            && !module.path_changed
            && module.suite.stars.is_empty()
            && !module.suite.names.contains_key("__getattr__")
            && !module.globals.contains("__getattr__")
            && !module.namespace(self.scopes.get(path)).escapes()
            && !self.changed(path, "__getattr__")
            && !self.changed(path, "__path__")
    }

    fn definition(&self, path: &'a str, name: &str) -> Option<FunctionId> {
        // Importing the same-named child can install it over the package's definition.
        if self.changed(path, name) || self.has_child(path, name) {
            return None;
        }
        let module = &self.universe.modules[path];
        let binding = module.unique(name)?;
        let Value::Function(def) = binding.value else {
            return None;
        };
        (binding.statement == def)
            .then(|| crate::anon_owner::emitted_identity(module.file, &def, path))
            .flatten()
    }

    fn has_child(&self, file: &str, name: &str) -> bool {
        file.strip_suffix("/__init__.py")
            .is_some_and(|dir| has_root(&format!("{dir}/{name}"), self.universe.paths))
    }
}

impl CallGraph {
    pub(crate) fn admit_python_module_call<'a>(
        &'a self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if site.origin != CallSiteOrigin::Source || site.source_callee_name.is_some() {
            return outcome;
        }
        let target = self
            .python_constructors
            .module_calls
            .0
            .get(&site.caller.file)
            .and_then(|sites| sites.get(&(site.start_byte, site.end_byte)));
        let Some(target) = target else {
            return outcome;
        };
        if matches!(outcome.resolved.as_slice(), [callee]
            if callee.target == target && callee.confidence == ResolutionConfidence::Exact)
        {
            return outcome;
        }
        outcome.drop = None;
        outcome.resolved = vec![ResolvedCallee {
            target,
            confidence: ResolutionConfidence::Exact,
            kind: ResolutionKind::ImportQualified,
        }];
        outcome
    }
}
