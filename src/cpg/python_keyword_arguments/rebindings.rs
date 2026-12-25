use crate::ast::ParsedFile;
use crate::call_graph::{python_import_proofs::ModuleFileMemo, CallGraph, CallSite};
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

use crate::cpg::walk_proofs::python_binding::keyword_names::{
    identifier, lexical_scope, ScopeNames,
};

#[derive(Clone, Copy)]
struct NamedImport<'a> {
    module: &'a str,
    member: Option<&'a str>,
    binds_root: bool,
}

impl<'a> NamedImport<'a> {
    fn bound_module(self) -> &'a str {
        if self.binds_root {
            self.module.split('.').next().unwrap_or(self.module)
        } else {
            self.module
        }
    }

    fn hop(self, qualifier: Option<&'a str>, local: &str) -> Option<(&'a str, Option<&'a str>)> {
        match (qualifier, self.member) {
            (None, Some(member)) => Some((self.module, Some(member))),
            (Some(q), None) if self.binds_root => (self
                .module
                .strip_prefix(q)
                .is_some_and(|tail| tail.is_empty() || tail.starts_with('.')))
            .then_some((q, None)),
            (Some(q), None) if q == local => Some((self.module, None)),
            _ => None,
        }
    }
}

fn named_imports<'a>(parsed: &'a ParsedFile, node: Node<'a>, local: &str) -> Vec<NamedImport<'a>> {
    let module = node
        .child_by_field_name("module_name")
        .map(|n| parsed.node_text(&n));
    let mut cursor = node.walk();
    node.children_by_field_name("name", &mut cursor)
        .filter_map(|item| {
            let aliased = item.kind() == "aliased_import";
            let original = if aliased {
                item.child_by_field_name("name")?
            } else {
                item
            };
            let original = parsed.node_text(&original);
            let bound = if aliased {
                parsed.node_text(&item.child_by_field_name("alias")?)
            } else {
                original.split('.').next().unwrap_or(original)
            };
            (identifier(bound) == identifier(local)).then_some(NamedImport {
                module: module.unwrap_or(original),
                member: module.map(|_| original),
                binds_root: module.is_none() && !aliased,
            })
        })
        .collect()
}

type ImportTarget<'a> = (&'a str, &'a str);
type RouteKey<'a> = (&'a str, &'a str, Option<&'a str>, ImportTarget<'a>);

pub(in crate::cpg) struct Rebindings<'a> {
    cg: &'a CallGraph,
    files: &'a BTreeMap<String, ParsedFile>,
    names: BTreeMap<&'a str, ScopeNames<'a>>,
    modules: ModuleFileMemo<'a>,
    stores: BTreeMap<(&'a str, &'a str, usize, &'a str), bool>,
    routes: BTreeMap<RouteKey<'a>, bool>,
}

impl<'a> Rebindings<'a> {
    pub(in crate::cpg) fn new(cg: &'a CallGraph, files: &'a BTreeMap<String, ParsedFile>) -> Self {
        Self {
            cg,
            files,
            names: BTreeMap::new(),
            modules: ModuleFileMemo::new(&cg.indexed_files),
            stores: BTreeMap::new(),
            routes: BTreeMap::new(),
        }
    }

    pub(in crate::cpg) fn names(&mut self, parsed: &'a ParsedFile) -> &ScopeNames<'a> {
        self.names
            .entry(&parsed.path)
            .or_insert_with(|| ScopeNames::read(parsed))
    }

    pub(in crate::cpg) fn declaration_rebound(
        &mut self,
        parsed: &'a ParsedFile,
        declaration: Node<'a>,
    ) -> bool {
        let Some(name) = declaration.child_by_field_name("name") else {
            return false;
        };
        let scope = lexical_scope(declaration);
        let name = parsed.node_text(&name);
        self.names(parsed)
            .scope_names(scope, name)
            .any(|node| node != declaration)
    }

    pub(in crate::cpg) fn attribute_rebound(
        &mut self,
        parsed: &'a ParsedFile,
        target: &'a ParsedFile,
        class: Node<'a>,
        member: &'a str,
    ) -> bool {
        let key = (
            parsed.path.as_str(),
            target.path.as_str(),
            class.start_byte(),
            member,
        );
        if let Some(&cached) = self.stores.get(&key) {
            return cached;
        }
        let cg = self.cg;
        let names = self.names(parsed);
        let rebound = names.attribute_stores(member).iter().any(|&store| {
            super::attribute_stores::hits_class(cg, parsed, names, store, target, class)
        });
        self.stores.insert(key, rebound);
        rebound
    }

    /// Follow named imports through indexed relays. Different import spellings
    /// can lead to the same declaration, so refuse only on a competing write
    /// or on proof that a hop binds a module where the call expects a callable.
    pub(in crate::cpg) fn import_rebound(
        &mut self,
        site: &'a CallSite,
        target: ImportTarget<'a>,
    ) -> bool {
        if site.caller.file == target.0 {
            return false;
        }
        let key = (
            site.caller.file.as_str(),
            site.callee_name.as_str(),
            site.qualifier.as_deref(),
            target,
        );
        if let Some(&cached) = self.routes.get(&key) {
            return cached;
        }
        let rebound = self.walk_import(key.0, key.1, key.2, target);
        self.routes.insert(key, rebound);
        rebound
    }

    fn walk_import(
        &mut self,
        file: &'a str,
        name: &'a str,
        qualifier: Option<&'a str>,
        target: ImportTarget<'a>,
    ) -> bool {
        let mut visited = BTreeSet::new();
        let mut pending = vec![(file, name, qualifier, false)];
        while let Some((file, name, qualifier, relay)) = pending.pop() {
            if (file == target.0 && identifier(name) == identifier(target.1))
                || !visited.insert((file, name, qualifier, relay))
            {
                continue;
            }
            let Some(parsed) = self.files.get(file) else {
                continue;
            };
            let local = qualifier.and_then(|q| q.split('.').next()).unwrap_or(name);
            let mut imports = Vec::new();
            let mut writes = false;
            for node in self
                .names(parsed)
                .scope_names(parsed.tree.root_node(), local)
            {
                match node.kind() {
                    "import_statement" | "import_from_statement" => {
                        imports.extend(named_imports(parsed, node, local));
                    }
                    "assignment"
                    | "augmented_assignment"
                    | "named_expression"
                    | "function_definition"
                    | "class_definition" => writes = true,
                    _ => {}
                }
            }

            if writes {
                if relay {
                    return true;
                }
                continue;
            }
            let Some(&first) = imports.first() else {
                continue;
            };
            if !relay
                && imports.iter().any(|&other| {
                    first.member != other.member || first.bound_module() != other.bound_module()
                })
            {
                continue;
            }
            for import in imports {
                if relay && qualifier.is_none() && import.member.is_none() {
                    return true;
                }
                if let Some((module, member)) = import.hop(qualifier, local) {
                    if let Some(next_file) = self.modules.resolve(module, file) {
                        pending.push((next_file.as_str(), member.unwrap_or(name), None, true));
                    }
                }
            }
        }
        false
    }
}
