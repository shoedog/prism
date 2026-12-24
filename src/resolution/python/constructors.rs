//! S7: an execution link for a bare, module-bound Python class call.

use crate::ast::ParsedFile;
use crate::call_graph::{CallGraph, CallSite, CallSiteOrigin, FunctionId, ScopeGraphBuildInputs};
use crate::languages::Language;
use crate::resolution::{ResolutionConfidence, ResolutionKind, ResolutionOutcome, ResolvedCallee};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

mod bindings;
mod classes;
mod mutations;
mod reexports;
mod routes;
mod stdlib;

use bindings::{ancestors, children, Binding, Suite, Value};
use routes::{import_path, route, Route};

const INIT: &str = "__init__";
type Position = (usize, usize);

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct ConstructorCalls {
    // A present site with no target still rules out the ordinary callable ladder.
    sites: BTreeMap<String, BTreeMap<Position, (String, Option<FunctionId>)>>,
    incoming: BTreeMap<FunctionId, Vec<CallSite>>,
}

impl ConstructorCalls {
    fn site(&self, site: &CallSite) -> Option<&Option<FunctionId>> {
        if site.origin != CallSiteOrigin::Source
            || site.qualifier.is_some()
            || site.source_callee_name.is_some()
        {
            return None;
        }
        self.sites
            .get(&site.caller.file)?
            .get(&(site.start_byte, site.end_byte))
            .filter(|(spelling, _)| spelling == &site.callee_name)
            .map(|(_, target)| target)
    }

    pub(crate) fn class_binding(&self, site: &CallSite) -> bool {
        self.site(site).is_some()
    }

    pub(crate) fn target(&self, site: &CallSite) -> Option<&FunctionId> {
        self.site(site)?.as_ref()
    }

    pub(crate) fn incoming(&self) -> impl Iterator<Item = (&FunctionId, &CallSite)> {
        self.incoming
            .iter()
            .flat_map(|(target, sites)| sites.iter().map(move |site| (target, site)))
    }

    pub(crate) fn callers(&self, target: &FunctionId) -> impl Iterator<Item = &CallSite> {
        self.incoming.get(target).into_iter().flatten()
    }
}

struct Module<'a> {
    file: &'a ParsedFile,
    suite: Suite<'a>,
    globals: BTreeSet<&'a str>,
    normalized_names: bool,
    path_changed: bool,
}

impl<'a> Module<'a> {
    fn unique(&self, name: &str) -> Option<Binding<'a>> {
        // A star import can supply the name before its explicit declaration
        // executes, or replace it afterwards.
        if !self.normalized_names || self.globals.contains(name) || !self.suite.stars.is_empty() {
            return None;
        }
        self.suite.single(name)
    }

    fn class(&self, name: &str) -> Option<Node<'a>> {
        let Value::Class(node) = self.unique(name)?.value else {
            return None;
        };
        Some(node)
    }

    fn imported_member(&self, expression: &str, at: usize) -> Option<(String, String)> {
        let (head, tail) = expression.split_once('.').unwrap_or((expression, ""));
        if !self.normalized_names || self.globals.contains(head) || !self.suite.stars.is_empty() {
            return None;
        }
        let binding = self
            .suite
            .single(head)
            .or_else(|| self.suite.package_import(head, at))?;
        if binding.statement.end_byte() > at {
            return None;
        }
        let Value::Import { module, member } = binding.value else {
            return None;
        };
        let mut path = module.to_owned();
        let mut tail = tail.to_owned();
        if let Some(member) = member {
            if tail.is_empty() {
                return Some((path, member.to_owned()));
            }
            tail = format!("{member}.{tail}");
        }
        let (prefix, name) = tail.rsplit_once('.').unwrap_or(("", &tail));
        if name.is_empty() {
            return None;
        }
        if !prefix.is_empty() {
            path.push('.');
            path.push_str(prefix);
        }
        Some((path, name.to_owned()))
    }
}

struct Universe<'a> {
    modules: BTreeMap<&'a str, Module<'a>>,
    paths: &'a BTreeSet<String>,
    writes: mutations::Writes<'a>,
    alternate_modules: BTreeSet<String>,
}

impl Universe<'_> {
    fn mutated(&self, file: &str, class: &str) -> bool {
        self.writes
            .contains_key(&(file.to_owned(), class.to_owned()))
    }

    fn has_alternate_module(&self, module: &str) -> bool {
        !stdlib::module(module.split('.').next().unwrap_or_default())
            && self.alternate_modules.contains(&module.replace('.', "/"))
    }

    fn import_route(&self, module: &str) -> Route {
        let route = route(module, self.paths);
        if let Route::File(path) = &route {
            for (slash, _) in path.match_indices('/') {
                let init = format!("{}/__init__.py", &path[..slash]);
                if init != *path
                    && self.paths.contains(&init)
                    && !self.modules.get(init.as_str()).is_some_and(|module| {
                        !module.file.tree.root_node().has_error()
                            && !module.path_changed
                            && !self.mutated(&init, "__path__")
                    })
                {
                    return Route::Unproved;
                }
            }
        }
        route
    }

    fn descriptor(&self, path: &str, expr: &str) -> bool {
        let mut pending = vec![(path.to_owned(), expr.to_owned())];
        let mut seen = BTreeSet::new();
        while let Some((path, expression)) = pending.pop() {
            if !seen.insert((path.clone(), expression.clone())) {
                continue;
            }
            let module = &self.modules[path.as_str()];
            if let Some(class) = module.class(&expression) {
                if let Some(body) = class.child_by_field_name("body") {
                    if Suite::read(body, module.file)
                        .names
                        .get("__set_name__")
                        .is_some_and(|hooks| {
                            hooks.iter().any(|hook| {
                                !matches!(hook.value, Value::Function(_))
                                    || classes::mentions_init(module.file, hook.statement)
                            })
                        })
                    {
                        return true;
                    }
                }
                if let Some(bases) = class.child_by_field_name("superclasses") {
                    for base in children(bases) {
                        let base = if base.kind() == "subscript" {
                            base.child_by_field_name("value").unwrap_or(base)
                        } else {
                            base
                        };
                        if matches!(base.kind(), "identifier" | "attribute") {
                            pending.push((path.clone(), module.file.node_text(&base).to_owned()));
                        }
                    }
                }
            } else if let Some((import, name)) = module.imported_member(&expression, usize::MAX) {
                if let Some(Route::File(defining_file)) =
                    import_path(&path, &import).map(|import| self.import_route(&import))
                {
                    if self.modules.contains_key(defining_file.as_str()) {
                        pending.push((defining_file, name));
                    }
                }
            }
        }
        false
    }

    fn class_binding<'a>(
        &'a self,
        file: &'a str,
        name: &'a str,
        entries: &[Binding<'a>],
    ) -> Option<(&'a str, &'a str, bool)> {
        if entries.iter().all(|b| matches!(b.value, Value::Class(_))) {
            return Some((file, name, true));
        }
        let [binding] = entries else { return None };
        match binding.value {
            Value::Import {
                module,
                member: Some(member),
            } => {
                let absolute = import_path(file, module)?;
                let Route::File(path) = self.import_route(&absolute) else {
                    return None;
                };
                let (&path, module_facts) = self.modules.get_key_value(path.as_str())?;
                let bindings = module_facts.suite.names.get(member)?;
                bindings
                    .iter()
                    .all(|b| matches!(b.value, Value::Class(_)))
                    .then_some((path, member, !module.starts_with('.')))
            }
            _ => None,
        }
    }
}

fn function_at_call<'a>(site: &CallSite, module: &Module<'a>) -> Option<(Node<'a>, usize, usize)> {
    let file = module.file;
    let call = file
        .tree
        .root_node()
        .descendant_for_byte_range(site.start_byte, site.end_byte)?;
    if call.kind() != "call" || call.byte_range() != (site.start_byte..site.end_byte) {
        return None;
    }
    let op = call.child_by_field_name("function")?;
    if op.kind() != "identifier" || file.node_text(&op) != site.callee_name {
        return None;
    }
    let mut child = call;
    let mut function = None;
    let mut outer_start = 0;
    let mut class_body = None;
    let mut deferred_scope = false;
    let mut lookup = site.start_byte;
    for parent in ancestors(call) {
        match parent.kind() {
            "class_definition" | "function_definition" => {
                let body = parent.child_by_field_name("body")?;
                if child != body || parent.has_error() {
                    return None;
                }
                if children(parent).any(|n| n.kind() == "type_parameter") {
                    return None;
                }
                if parent.kind() == "function_definition" {
                    function.get_or_insert(parent);
                    outer_start = parent.start_byte();
                } else {
                    if site.callee_name == "__class__"
                        || site.callee_name.starts_with("__") && !site.callee_name.ends_with("__")
                    {
                        return None;
                    }
                    if function.is_none() {
                        if class_body.is_none() {
                            if deferred_scope
                                || parent
                                    .child_by_field_name("superclasses")
                                    .is_some_and(|bases| {
                                        children(bases)
                                            .any(|base| file.node_text(&base) != "object")
                                    })
                            {
                                return None;
                            }
                            class_body = Some(body);
                        }
                        lookup = parent
                            .parent()
                            .filter(|p| p.kind() == "decorated_definition")
                            .unwrap_or(parent)
                            .start_byte();
                    }
                    outer_start = parent.start_byte();
                }
            }
            "lambda"
            | "list_comprehension"
            | "set_comprehension"
            | "dictionary_comprehension"
            | "generator_expression"
                if function.is_none() =>
            {
                deferred_scope = true
            }
            "decorator" | "type" | "type_alias_statement" => return None,
            "decorated_definition" => outer_start = parent.start_byte(),
            _ => {}
        }
        child = parent;
    }
    if class_body.is_some_and(|body| {
        let suite = Suite::read(body, file);
        !suite.stars.is_empty() || suite.names.contains_key(site.callee_name.as_str())
    }) {
        return None;
    }
    Some((function?, outer_start, lookup))
}

impl CallGraph {
    pub(crate) fn prepare_python_constructor_scope(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
    ) {
        crate::build_pool::install(|| {
            self.python_local_names = super::local_names::extract(files.iter());
            self.apply_python_constructor_calls(files, inputs);
        });
    }

    pub(crate) fn apply_python_constructor_calls(
        &mut self,
        files: &BTreeMap<String, ParsedFile>,
        inputs: Option<&ScopeGraphBuildInputs>,
    ) {
        self.python_constructors = ConstructorCalls::default();
        if !files.values().any(|file| file.language == Language::Python) {
            return;
        }
        let convention;
        let paths = if let Some(listed) = inputs.and_then(|i| i.python_source_paths.as_deref()) {
            listed
        } else {
            convention = files.keys().cloned().collect();
            &convention
        };
        let roots = paths
            .iter()
            .filter_map(|path| {
                path.split_once('/')
                    .map(|(root, _)| root)
                    .or_else(|| path.strip_suffix(".py"))
            })
            .collect();
        let mut writes = mutations::Writes::new();
        let modules = files
            .iter()
            .filter(|(_, file)| file.language == Language::Python)
            .map(|(path, file)| {
                let root = file.tree.root_node();
                let (globals, path_changed) =
                    mutations::collect(path, file, paths, &roots, &mut writes);
                (
                    path.as_str(),
                    Module {
                        file,
                        suite: Suite::read(root, file),
                        globals,
                        path_changed,
                        normalized_names: file.source.is_ascii()
                            || !super::local_names::extract::has_non_ascii_identifier(
                                &root,
                                file.source.as_bytes(),
                            ),
                    },
                )
            })
            .collect();
        let alternate_modules = paths
            .iter()
            .filter_map(|p| {
                let stem = p
                    .strip_suffix("/__init__.py")
                    .or_else(|| p.strip_suffix(".py"))?;
                Some(
                    stem.match_indices('/')
                        .map(move |(i, _)| stem[i + 1..].to_owned()),
                )
            })
            .flatten()
            .collect();
        let universe = Universe {
            modules,
            paths,
            writes,
            alternate_modules,
        };
        let mut memo = BTreeMap::new();
        let mut bindings = BTreeMap::new();
        let mut index = ConstructorCalls::default();
        for (caller, sites) in &self.calls {
            let Some(module) = universe.modules.get(caller.file.as_str()) else {
                continue;
            };
            let scope = self.python_local_names.get(&caller.file);
            for site in sites {
                if site.origin != CallSiteOrigin::Source
                    || site.qualifier.is_some()
                    || site.source_callee_name.is_some()
                {
                    continue;
                }
                let name = site.callee_name.as_str();
                let Some(entries) = module.suite.names.get(name) else {
                    continue;
                };
                let Some(&(file, class, absolute)) = bindings
                    .entry((caller.file.as_str(), name))
                    .or_insert_with(|| universe.class_binding(&caller.file, name, entries))
                    .as_ref()
                else {
                    continue;
                };
                let Some((function, outer, lookup)) = function_at_call(site, module) else {
                    continue;
                };
                let owner = function
                    .parent()
                    .filter(|p| p.kind() == "decorated_definition")
                    .unwrap_or(function);
                if crate::anon_owner::emitted_identity(module.file, &owner, &caller.file).as_ref()
                    != Some(caller)
                {
                    continue;
                }
                if !scope.is_some_and(|s| s.looks_up_module(lookup, name)) {
                    continue;
                }
                // A later builtin shadow may still resolve to the builtin during module load.
                let target = if absolute
                    && module.unique(name).is_some_and(|binding| {
                        !stdlib::builtin(name) || binding.statement.end_byte() <= outer
                    })
                    && !universe.mutated(&caller.file, name)
                {
                    memo.entry((file, class))
                        .or_insert_with(|| {
                            classes::initializer(&universe, file, class).filter(|id| {
                                self.functions.get(INIT).is_some_and(|ids| ids.contains(id))
                            })
                        })
                        .clone()
                } else {
                    None
                };
                if let Some(id) = &target {
                    index
                        .incoming
                        .entry(id.clone())
                        .or_default()
                        .push(site.clone());
                }
                index
                    .sites
                    .entry(caller.file.clone())
                    .or_default()
                    .insert((site.start_byte, site.end_byte), (name.to_owned(), target));
            }
        }
        self.python_constructors = index;
    }

    pub(crate) fn with_execution_link<'a>(
        &'a self,
        site: &CallSite,
        binding: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        if binding.resolved.is_empty() {
            if let Some(link) = self.constructor_link(site) {
                return ResolutionOutcome::hit(vec![link]);
            }
        }
        binding
    }

    fn constructor_link(&self, site: &CallSite) -> Option<ResolvedCallee<'_>> {
        Some(ResolvedCallee {
            target: self.python_constructors.target(site)?,
            confidence: ResolutionConfidence::Exact,
            kind: ResolutionKind::PythonConstructorCall,
        })
    }

    /// The target owner is the declaration's class, even when the call uses an alias.
    pub fn python_constructor_class(&self, target: &FunctionId) -> Option<&str> {
        self.method_owners.get(target).map(String::as_str)
    }
}

impl crate::cpg::CodePropertyGraph {
    pub(crate) fn is_execution_only_caller(
        &self,
        target: petgraph::graph::NodeIndex,
        caller: petgraph::graph::NodeIndex,
    ) -> bool {
        let Some(target) = self
            .to_function_id(target)
            .filter(|target| target.name == INIT)
        else {
            return false;
        };
        let Some(caller) = self.to_function_id(caller) else {
            return false;
        };
        let cg = &self.call_graph;
        cg.python_constructors
            .callers(&target)
            .any(|site| site.caller == caller)
            && !cg.calls.get(&caller).into_iter().flatten().any(|site| {
                cg.resolve_call_site_binding_targets(site)
                    .iter()
                    .any(|r| *r.target == target)
            })
    }
}
