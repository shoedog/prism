//! The frozen receiver check of the handler-parameter rule (lane 6 port, S1b fold 1; Refs #845):
//! `_hp_receiver` for FastAPI in GATE mode (native options and K1 on) with what it calls,
//! `_HPModule.binding`, `_hp_assignment`, `_HPModule.changed`, `_HPResolver.native` (through
//! `_FormResolver.member` and `external` with the K1 marked-root rule) against `_HP_CONSTRUCTORS`,
//! `_hp_bind_call` and the prefix check. GATE turns the `route_class`, `redirect_slashes` and option
//! checks off (each is guarded by `not resolver.native_options`), so they hold here.
//!
//! A receiver is certified only when every frozen condition holds; the registration reader joins
//! the native listing's proof on top of it (a conjunction, never a substitute). The module census
//! (S1a) is the port of the binding, import and member-write facts; `external` for the `fastapi`
//! root is the file gate of `certify` (the inventory's absence certificate plus `k1_shadowed`).
use super::inventory::Inventory;
use super::module::{Binding, ImportKind, ModuleCensus};
use super::syntax::{children, dotted, field, identifier, ungroup};
use super::template::{py_string, template, Verdict};
use crate::ast::ParsedFile;
use std::collections::BTreeMap;
use tree_sitter::Node;

/// The FastAPI rows of `_HP_CONSTRUCTORS` (a Flask constructor never certifies a FastAPI verb:
/// `_hp_route` refuses `(method == 'route') != (library == 'flask')`).
const CONSTRUCTORS: &[&str] = &[
    "fastapi.FastAPI",
    "fastapi.applications.FastAPI",
    "fastapi.APIRouter",
    "fastapi.routing.APIRouter",
];

/// The study inventory's K1 markers (`_K1_MARKERS`).
const K1_MARKERS: &[&str] = &[
    "pyproject.toml",
    "setup.cfg",
    "requirements.txt",
    "pytest.ini",
    "alembic.ini",
    "Dockerfile",
];

/// A certified receiver: its constructor call and prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Allocation {
    /// The start of the constructor call (`_hp_assignment(alloc)`).
    pub byte: usize,
    pub prefix: String,
    /// The prefix is one literal token (absent: true).
    pub literal: bool,
}

/// `_hp_receiver(resolver, mod, name, before)` for FastAPI in GATE mode, `before` being the start
/// of the registration call.
pub(super) fn receiver(
    file: &ParsedFile,
    census: &ModuleCensus,
    name: &str,
    before: usize,
) -> Verdict<Allocation> {
    let Some(call) = census
        .binding(name, Some(before))
        .and_then(|binding| assignment(file, binding))
    else {
        return Verdict::Refused;
    };
    let constructor = native(file, census, call);
    if census.changed(name, None, true) || !constructor.is_some_and(|t| CONSTRUCTORS.contains(&&*t))
    {
        return Verdict::Refused;
    }
    let Some(slots) = bind(file, call, &[]) else {
        return Verdict::Refused;
    };
    let prefix = match slots.get("prefix") {
        None => Verdict::Certified((String::new(), true)),
        Some(&value) => py_string(file, value),
    };
    prefix.and_then(|(prefix, literal)| {
        let clean = prefix.is_empty() || !prefix.ends_with('/') && template(&prefix).is_some();
        Verdict::from(clean).map(|()| Allocation {
            byte: call.start_byte(),
            prefix,
            literal,
        })
    })
}

/// `_hp_assignment(alloc)` when it is a call: the value of a top-level `name = value` or
/// `name: T = value` statement with one Name target.
fn assignment<'t>(file: &'t ParsedFile, binding: &Binding) -> Option<Node<'t>> {
    let root = file.tree.root_node();
    let statement = (children(root).into_iter()).find(|s| s.start_byte() == binding.start_byte)?;
    let [assignment] = children(statement)[..] else {
        return None;
    };
    if statement.kind() != "expression_statement" || assignment.kind() != "assignment" {
        return None;
    }
    let target = ungroup(field(assignment, "left")?);
    let value = field(assignment, "right")?;
    if target.kind() != "identifier" || value.kind() == "assignment" {
        return None;
    }
    let call = ungroup(value);
    (call.kind() == "call").then_some(call)
}

/// `_HPResolver.native(mod, call.func, call)`: the terminal (`module.member`) an import before
/// the call proves for the callee, unless the module writes the callee's path or the terminal.
/// `external` holds by the file gate for the `fastapi` root, the only root of a FastAPI
/// constructor.
fn native(file: &ParsedFile, census: &ModuleCensus, call: Node<'_>) -> Option<String> {
    let path = dotted(file, field(call, "function")?)?;
    let root = path.split('.').next()?;
    let (kind, import) = census.single_import(root)?;
    if import.start_byte >= call.start_byte() {
        return None;
    }
    let terminal = member(kind, import, &path)?;
    (!census.changed(&path, Some(&terminal), true)).then_some(terminal)
}

/// `_FormResolver.member` joined: `module.member` of a Name or attribute chain through the
/// spelling's only import (no class scope here).
fn member(kind: ImportKind, import: &Binding, path: &str) -> Option<String> {
    let alias = import.import.as_ref()?;
    let parts: Vec<&str> = path.split('.').collect();
    let (root, rest) = parts.split_first()?;
    let from = match (&alias.module, alias.level) {
        (Some(module), 0) if !module.is_empty() && kind == ImportKind::From => Some(module),
        _ => None,
    };
    let Some((last, middle)) = rest.split_last() else {
        return from.map(|module| format!("{module}.{}", alias.name));
    };
    let mut modules: Vec<&str> = match kind {
        ImportKind::Mod => vec![root],
        ImportKind::ModAlias => alias.name.split('.').collect(),
        ImportKind::From => vec![from?.as_str(), alias.name.as_str()],
    };
    modules.extend(middle);
    Some(format!("{}.{last}", modules.join(".")))
}

/// The K1-R rule 4 of `external(library, mod)`: a marked proper ancestor of `path` (a directory
/// holding a K1 marker, or a `src` directory whose parent holds `pyproject.toml`/`setup.cfg`)
/// holds `library.py` or a directory `library`. The script reads the repository's tracked paths;
/// the reader reads the disk and counts an entry it cannot rule out (`maybe_on_disk`), so it
/// shadows at least where the script does.
pub(super) fn k1_shadowed(inventory: &Inventory, path: &str, library: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let parts = &parts[..parts.len().saturating_sub(1)];
    let exists = |directory: &str, name: &str| {
        let path = match directory {
            "" => name.to_owned(),
            directory => format!("{directory}/{name}"),
        };
        inventory.maybe_on_disk(&path)
    };
    (1..=parts.len()).any(|i| {
        let directory = parts[..i].join("/");
        let marked = K1_MARKERS.iter().any(|marker| exists(&directory, marker))
            || parts[i - 1] == "src"
                && ["pyproject.toml", "setup.cfg"]
                    .iter()
                    .any(|marker| exists(&parts[..i - 1].join("/"), marker));
        marked && (exists(&directory, &format!("{library}.py")) || exists(&directory, library))
    })
}

/// `_hp_bind_call(call, positional, keywords, lenient=True)`: positional arguments bound to the
/// leading names, keywords by name; `None` for too many positionals, any `*` or `**` argument,
/// or a name bound twice.
pub(super) fn bind<'t>(
    file: &ParsedFile,
    call: Node<'t>,
    positional: &[&str],
) -> Option<BTreeMap<String, Node<'t>>> {
    let arguments = field(call, "arguments")?;
    let items = match arguments.kind() {
        "argument_list" => children(arguments),
        _ => vec![arguments],
    };
    let mut slots = BTreeMap::new();
    let mut index = 0;
    for item in items {
        let (name, value) = match item.kind() {
            "keyword_argument" => (
                identifier(file, field(item, "name")?),
                field(item, "value")?,
            ),
            "list_splat" | "dictionary_splat" => return None,
            _ => {
                let name = positional.get(index)?;
                index += 1;
                ((*name).to_owned(), item)
            }
        };
        if slots.insert(name, value).is_some() {
            return None;
        }
    }
    Some(slots)
}
