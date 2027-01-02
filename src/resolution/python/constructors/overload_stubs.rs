//! Keep overload signatures in the inventory and out of Python call targets.

use super::bindings::{ancestors, children, descendants, Suite, Value};
use super::name_reads::Modules;
use super::reexports::Exports;
use super::routes::extension_at;
use super::{
    source_call, CallGraph, CallSite, CallSiteOrigin, FunctionId, Module, Position, Universe,
};
use crate::ast::ParsedFile;
use crate::languages::Language;
use crate::resolution::cpp_headers::Visible;
use crate::resolution::python::local_names::{FileScopes, Read};
use crate::resolution::{DropReason, ResolutionConfidence, ResolutionKind, ResolutionOutcome};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

const LIBRARIES: [&str; 2] = ["typing", "typing_extensions"];

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::resolution) struct Overloads {
    pub(in crate::resolution) callable: Visible,
    stubs: BTreeSet<FunctionId>,
    imports: BTreeMap<String, BTreeMap<Position, FunctionId>>,
}

impl Overloads {
    pub(super) fn index(
        universe: &Universe<'_>,
        cg: &CallGraph,
        files: &BTreeMap<String, ParsedFile>,
    ) -> Self {
        if universe.listing_failed {
            return Self::default();
        }
        let libraries = LIBRARIES
            .into_iter()
            .filter(|name| !universe.writes.typing_overload_rebound(name))
            .collect::<BTreeSet<_>>();
        if libraries.is_empty() {
            return Self::default();
        }
        let held = Modules::new(universe.paths);
        let mut shadows = BTreeMap::new();
        let stubs = universe
            .modules
            .iter()
            .flat_map(|(&path, module)| {
                let mut file_libraries = libraries.clone();
                file_libraries.retain(|name| !held.held(universe.paths, path, name));
                for folder in path
                    .match_indices('/')
                    .map(|(slash, _)| &path[..=slash])
                    .chain(std::iter::once(""))
                {
                    let shadowed = shadows.entry(folder).or_insert_with(|| {
                        libraries
                            .iter()
                            .copied()
                            .filter(|name| shadows_overload(universe, folder, name))
                            .collect::<BTreeSet<_>>()
                    });
                    file_libraries.retain(|name| !shadowed.contains(name));
                }
                match cg.python_local_names.get(path) {
                    Some(scopes) => file_stubs(path, module, scopes, universe, &file_libraries),
                    None => Vec::new(),
                }
            })
            .collect::<BTreeSet<_>>();
        if stubs.is_empty() {
            return Self::default();
        }
        let names = stubs
            .iter()
            .map(|id| id.name.as_str())
            .collect::<BTreeSet<_>>();
        let callable = Visible::filtered(cg, |id| {
            names.contains(id.name.as_str())
                && (stubs.contains(id)
                    || id.file.ends_with(".h")
                        && files
                            .get(&id.file)
                            .is_some_and(|file| file.language == Language::Cpp))
        });
        let imports = imported_implementations(universe, cg, &stubs, &names);
        Self {
            callable,
            stubs,
            imports,
        }
    }
}

fn shadows_overload(universe: &Universe<'_>, folder: &str, name: &str) -> bool {
    let stem = format!("{folder}{name}");
    if universe.paths.contains(&format!("{stem}/")) {
        return true;
    }
    [stem.clone(), format!("{stem}/__init__")]
        .iter()
        .any(|stem| {
            let source = format!("{stem}.py");
            extension_at(stem, universe.paths)
                || universe.paths.contains(&source)
                    && universe.modules.get(source.as_str()).is_none_or(|module| {
                        module
                            .file
                            .source
                            .split(|c: char| c != '_' && !c.is_alphanumeric())
                            .any(|word| word == "overload")
                            || descendants(module.file.tree.root_node())
                                .any(|node| node.kind() == "wildcard_import")
                    })
        })
}

fn file_stubs(
    path: &str,
    module: &Module<'_>,
    lexical: &FileScopes,
    universe: &Universe<'_>,
    libraries: &BTreeSet<&str>,
) -> Vec<FunctionId> {
    let file = module.file;
    let root = file.tree.root_node();
    if !file.source.contains("overload")
        || root.has_error()
        || !module.normalized_names
        || module.handles_imports()
    {
        return Vec::new();
    }
    let mut suites = BTreeMap::new();
    let mut scopes: BTreeMap<_, (Vec<_>, usize)> = BTreeMap::new();
    for def in descendants(root).filter(|node| node.kind() == "function_definition") {
        let Some(name) = def.child_by_field_name("name") else {
            continue;
        };
        let scope =
            ancestors(def).find(|n| matches!(n.kind(), "function_definition" | "class_definition"));
        let (stubs, last) = scopes
            .entry((scope.map(|n| n.id()), file.node_text(&name)))
            .or_default();
        let whole = def.parent().filter(|p| p.kind() == "decorated_definition");
        if let Some(stub) = whole.filter(|&definition| {
            children(definition)
                .filter(|n| n.kind() == "decorator")
                .filter_map(|decorator| children(decorator).next())
                .filter_map(|expr| decorator_name(file, expr))
                .any(|(head, member)| {
                    if module.globals.contains(head)
                        || universe.writes.import_rebound(path, head)
                        || crate::resolution::python::bare_import::private(head)
                    {
                        return false;
                    }
                    let at = definition.start_byte();
                    decorator_scope(module, lexical, definition, head, &mut suites)
                        .filter(|suite| suite.stars.is_empty())
                        .and_then(|suite| suite.single(head))
                        .is_some_and(|binding| {
                            binding.statement.end_byte() <= at
                                && matches!(binding.value, Value::Import { module, member: found }
                                    if libraries.contains(module) && found == member)
                        })
                })
        }) {
            stubs.push(stub);
        } else {
            let body = scope
                .and_then(|node| node.child_by_field_name("body"))
                .unwrap_or(root);
            if whole.unwrap_or(def).parent() == Some(body) {
                *last = def.start_byte();
            }
        }
    }
    scopes
        .into_values()
        .flat_map(|(stubs, last)| stubs.into_iter().filter(move |s| s.start_byte() < last))
        .filter_map(|stub| crate::resolution::python::accessors::function_id(path, file, &stub))
        .collect()
}

fn decorator_name<'a>(
    file: &'a ParsedFile,
    expr: Node<'_>,
) -> Option<(&'a str, Option<&'static str>)> {
    match expr.kind() {
        "identifier" => Some((file.node_text(&expr), Some("overload"))),
        "attribute" => {
            let object = expr.child_by_field_name("object")?;
            let attribute = expr.child_by_field_name("attribute")?;
            (object.kind() == "identifier" && file.node_text(&attribute) == "overload")
                .then(|| (file.node_text(&object), None))
        }
        _ => None,
    }
}

fn decorator_scope<'a, 'b>(
    module: &'b Module<'a>,
    lexical: &FileScopes,
    definition: Node<'a>,
    name: &str,
    suites: &'b mut BTreeMap<usize, Suite<'a>>,
) -> Option<&'b Suite<'a>> {
    let mut owners = ancestors(definition)
        .filter(|n| matches!(n.kind(), "class_definition" | "function_definition"));
    let Some(owner) = owners.next() else {
        return Some(&module.suite);
    };
    if owner.kind() == "class_definition" {
        if owners.any(|n| n.kind() == "function_definition") {
            return None;
        }
        let body = owner.child_by_field_name("body")?;
        let class = suites
            .entry(owner.id())
            .or_insert_with(|| Suite::read(body, module.file));
        return if class.names.contains_key(name) || class.damaged(name) || !class.stars.is_empty() {
            Some(class)
        } else {
            Some(&module.suite)
        };
    }
    match lexical.read(definition.start_byte(), name)? {
        Read::Module => Some(&module.suite),
        Read::Imports([_]) => {
            let id = std::iter::once(owner)
                .chain(owners)
                .filter(|n| n.kind() == "function_definition")
                .find_map(|n| {
                    let body = n.child_by_field_name("body")?;
                    let suite = suites
                        .entry(n.id())
                        .or_insert_with(|| Suite::read(body, module.file));
                    suite.names.contains_key(name).then_some(n.id())
                })?;
            suites.get(&id)
        }
        _ => None,
    }
}

fn imported_implementations(
    universe: &Universe<'_>,
    cg: &CallGraph,
    stubs: &BTreeSet<FunctionId>,
    names: &BTreeSet<&str>,
) -> BTreeMap<String, BTreeMap<Position, FunctionId>> {
    let mut imports = BTreeMap::<String, BTreeMap<Position, FunctionId>>::new();
    let mut exports = Exports::overloads(stubs);
    for (caller, sites) in &cg.calls {
        let (Some(module), Some(scopes)) = (
            universe.modules.get(caller.file.as_str()),
            cg.python_local_names.get(&caller.file),
        ) else {
            continue;
        };
        for site in sites {
            if site.origin != CallSiteOrigin::Source
                || site.qualifier.is_some()
                || site.source_callee_name.is_some()
                || !names.contains(site.callee_name.as_str())
            {
                continue;
            }
            let Some((call, name)) = source_call(site, module.file) else {
                continue;
            };
            if !scopes.looks_up_module(call.start_byte(), name) {
                continue;
            }
            let Some((from, member)) =
                universe.imported_origin(&caller.file, name, call.start_byte())
            else {
                continue;
            };
            if let Some(id) = exports.overloaded_function(universe, &caller.file, &from, &member) {
                imports
                    .entry(caller.file.clone())
                    .or_default()
                    .insert((site.start_byte, site.end_byte), id);
            }
        }
    }
    imports
}

impl CallGraph {
    pub(crate) fn refuse_python_overload_stubs<'a>(
        &self,
        site: &CallSite,
        mut outcome: ResolutionOutcome<'a>,
    ) -> ResolutionOutcome<'a> {
        let overloads = &self.python_constructors.overloads;
        if !overloads.stubs.is_empty()
            && !outcome.resolved.is_empty()
            && Language::from_path(&site.caller.file) == Some(Language::Python)
        {
            outcome
                .resolved
                .retain(|hit| !overloads.stubs.contains(hit.target));
            if let [hit] = outcome.resolved.as_mut_slice() {
                if hit.kind == ResolutionKind::FreeMulti
                    && overloads
                        .imports
                        .get(&site.caller.file)
                        .and_then(|sites| sites.get(&(site.start_byte, site.end_byte)))
                        == Some(hit.target)
                    && site.origin == CallSiteOrigin::Source
                    && site.source_callee_name.is_none()
                {
                    let name = &site.callee_name;
                    let mut pool = self.cross_file_free_candidates(&site.caller, name);
                    pool.retain(|id| !overloads.stubs.contains(*id));
                    if self.python_bare_pool_len(site, name, &pool) == 1 {
                        hit.kind = ResolutionKind::ImportMember;
                        hit.confidence = ResolutionConfidence::Exact;
                    }
                }
            }
            if outcome.resolved.is_empty() {
                outcome.drop = Some(DropReason::UnknownName);
            }
        }
        outcome
    }
}
