//! The module binding census of the handler-parameter rule (lane 6 port, S1a), ported from the
//! pilot script's `module_info` and `_HPModule`: every module-level binding of a name, the names
//! a module can rebind out of view (`global`, `nonlocal`, `del`, walrus, `type` aliases, `match`
//! captures), star imports, and the member paths a module writes.
//!
//! Positions are byte offsets of the binding statement as Python's `ast` places it (a decorated
//! definition starts at its `def`/`class`, not at its first decorator). A file whose tree holds an
//! ERROR or MISSING node, or a form Python 3.13 rejects, has no census (the script's
//! `SyntaxError`); see `rejects.rs` for the closed list of such forms and its limit.
//!
//! Declared deviation (stricter than the script): a `setattr` name whose literal cannot be carried
//! as text (`\N{name}`, a lone surrogate such as `\ud800`) records a write of the whole receiver.
use super::misparse::starred_misparse;
use super::rejects::python_rejects;
use super::syntax::{
    as_target, bind_names, children, dotted, except_alias, field, identifier, is_store, preorder,
    str_constant, ungroup, StrConstant,
};
use crate::ast::ParsedFile;
use std::collections::{BTreeMap, BTreeSet};
use tree_sitter::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StatementKind {
    Import,
    From,
    Def,
    Class,
    Other,
}

/// One imported name of an `import` or `from` statement (`ast.alias`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct ImportName {
    /// `a.b` of `import a.b`, `x` of `from m import x`, `*` of a star import.
    pub name: String,
    pub asname: Option<String>,
    /// The `from` module (`None` for `import`, and for `from . import x`).
    pub module: Option<String>,
    /// Leading dots of a `from` import.
    pub level: usize,
}

/// One module-level binding of a name: the top-level statement that binds it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
pub struct Binding {
    pub start_byte: usize,
    pub end_byte: usize,
    pub statement: StatementKind,
    /// The alias for an import statement's own names; `None` for names bound inside a compound
    /// statement, imports included.
    pub import: Option<ImportName>,
    /// The dotted value of `name = value` / `name: T = value` with one Name target (`_hp_assignment`).
    pub assigned: Option<String>,
}

/// How a name that only imports bind is imported (`_Mod.single_import`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportKind {
    /// One `from m import x [as y]`.
    From,
    /// One `import a.b as y`.
    #[serde(rename = "modalias")]
    ModAlias,
    /// One or more unaliased `import a[.b]` (they all bind the root `a`).
    Mod,
}

const PATH_BELT: usize = 16;

#[derive(Debug, Clone, Default)]
pub struct ModuleCensus {
    star: bool,
    poison: BTreeSet<String>,
    binds: BTreeMap<String, Vec<Binding>>,
    writes: BTreeSet<String>,
}

/// The same source text must reach both parsers. A lone CR can hide a statement
/// inside a tree-sitter comment. A valid alternate codec can change even ASCII
/// bytes (e.g. unicode_escape turns a literal backslash-n into a line break).
/// Python refuses to decode an `ascii` cookie over a byte above 0x7F, and
/// `tokenize.detect_encoding` refuses a UTF-8 BOM beside a cookie whose normal
/// name is not `utf-8` (S2 fold 1, E6).
fn same_source_text(source: &str) -> bool {
    if source
        .match_indices('\r')
        .any(|(i, _)| source.as_bytes().get(i + 1) != Some(&b'\n'))
    {
        return false;
    }
    let bom = source.starts_with('\u{feff}');
    match cookie(source.strip_prefix('\u{feff}').unwrap_or(source)) {
        None => true,
        // Accept only encodings whose text agrees on admitted input.
        Some(name) => {
            let accepted = matches!(
                name.as_str(),
                "utf-8" | "utf_8" | "utf8" | "utf-8-sig" | "ascii"
            );
            let bom_refused = bom && !normal_utf8(&name);
            let ascii_refused = name == "ascii" && !source.is_ascii();
            accepted && !bom_refused && !ascii_refused
        }
    }
}

/// `tokenize._get_normal_name` for UTF-8: the first 12 characters, lowercased, `_` read as `-`,
/// are `utf-8` or start with `utf-8-` (so `utf_8` and `utf-8-sig` are UTF-8 and `utf8` is not).
fn normal_utf8(name: &str) -> bool {
    let normal: String = (name.chars().take(12))
        .map(|c| {
            if c == '_' {
                '-'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();
    normal == "utf-8" || normal.starts_with("utf-8-")
}

/// The lowercased PEP 263 cookie of `text` (without a BOM): the first cookie in an initial
/// comment, also allowing a blank or comment first line.
fn cookie(text: &str) -> Option<String> {
    for line in text.lines().take(2) {
        let line = line.trim_start_matches([' ', '\t', '\x0c']);
        if line.is_empty() {
            continue;
        }
        if !line.starts_with('#') {
            break;
        }
        for (at, _) in line.match_indices("coding") {
            let Some(rest) = line[at + "coding".len()..].strip_prefix([':', '=']) else {
                continue;
            };
            let rest = rest.trim_start_matches([' ', '\t']);
            let end = rest
                .find(|c: char| !c.is_ascii_alphanumeric() && !"-_.".contains(c))
                .unwrap_or(rest.len());
            if end > 0 {
                return Some(rest[..end].to_ascii_lowercase());
            }
        }
    }
    None
}

/// Whether `file` has a certified text view and passes the syntax checks: no form Python 3.13
/// rejects (`rejects.rs`) and no leading starred element tree-sitter reads with the star inside
/// the chain (`misparse.rs`).
pub(crate) fn censusable(file: &ParsedFile) -> bool {
    let root = file.tree.root_node();
    !root.has_error()
        && same_source_text(&file.source)
        && !python_rejects(file, root)
        && !starred_misparse(root)
}

impl ModuleCensus {
    /// The census of one Python file, or `None` when text or syntax checks fail.
    pub fn build(file: &ParsedFile) -> Option<Self> {
        if !censusable(file) {
            return None;
        }
        let root = file.tree.root_node();
        let mut census = Self::default();
        let statements = children(root);
        for &statement in &statements {
            census.bind_statement(file, statement);
        }
        let mut writes = BTreeSet::new();
        census.scan(file, root, &mut writes);
        for &statement in &statements {
            census.captures(file, statement);
        }
        census.writes = writes
            .iter()
            .flat_map(|path| census.spellings(path))
            .collect();
        Some(census)
    }

    pub fn star(&self) -> bool {
        self.star
    }

    pub fn poison(&self) -> &BTreeSet<String> {
        &self.poison
    }

    pub fn writes(&self) -> &BTreeSet<String> {
        &self.writes
    }

    pub fn bindings(&self) -> &BTreeMap<String, Vec<Binding>> {
        &self.binds
    }

    /// The only binding of `name`, when it starts before `before` (`_HPModule.binding`).
    pub fn binding(&self, name: &str, before: Option<usize>) -> Option<&Binding> {
        if self.star || self.poison.contains(name) {
            return None;
        }
        match self.binds.get(name).map(Vec::as_slice) {
            Some([only]) if before.is_none_or(|before| only.start_byte < before) => Some(only),
            _ => None,
        }
    }

    /// `(kind, binding)` when every binding of `name` is a top-level import (`_Mod.single_import`).
    pub fn single_import(&self, name: &str) -> Option<(ImportKind, &Binding)> {
        if self.star || self.poison.contains(name) {
            return None;
        }
        let bindings = self.binds.get(name)?;
        let imports = bindings.iter().all(|binding| {
            binding
                .import
                .as_ref()
                .is_some_and(|import| import.name != "*")
        });
        if bindings.is_empty() || !imports {
            return None;
        }
        let first = &bindings[0];
        let alias = first.import.as_ref()?;
        if bindings.len() == 1 {
            let kind = match (first.statement, &alias.asname) {
                (StatementKind::From, _) => ImportKind::From,
                (_, Some(_)) => ImportKind::ModAlias,
                (_, None) => ImportKind::Mod,
            };
            return Some((kind, first));
        }
        let unaliased = bindings.iter().all(|binding| {
            binding.statement == StatementKind::Import
                && binding.import.as_ref().is_some_and(|i| i.asname.is_none())
        });
        unaliased.then_some((ImportKind::Mod, first))
    }

    /// The only binding of `name` when it is a module-level class (`_Mod.single_def`).
    pub fn single_def(&self, name: &str) -> Option<&Binding> {
        if self.star || self.poison.contains(name) {
            return None;
        }
        match self.binds.get(name).map(Vec::as_slice) {
            Some([only]) if only.statement == StatementKind::Class => Some(only),
            _ => None,
        }
    }

    /// Whether the module writes `path` or `terminal`, an ancestor of either, or (with
    /// `descendants`) a member below either (`_HPModule.changed`).
    pub fn changed(&self, path: &str, terminal: Option<&str>, descendants: bool) -> bool {
        [Some(path), terminal].into_iter().flatten().any(|name| {
            !name.is_empty()
                && (self.ancestor_written(name)
                    || (descendants
                        && self.writes.iter().any(|write| {
                            write.strip_prefix(name).is_some_and(|r| r.starts_with('.'))
                        })))
        })
    }

    fn ancestor_written(&self, mut name: &str) -> bool {
        while !name.is_empty() {
            if self.writes.contains(name) {
                return true;
            }
            name = name.rsplit_once('.').map_or("", |(head, _)| head);
        }
        false
    }

    /// The spellings of `path` through simple aliases and absolute imports (`_HPModule._spellings`).
    pub fn spellings(&self, path: &str) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut followed = BTreeSet::new();
        let mut out = Vec::new();
        let mut path = Some(path.to_owned());
        while let Some(current) = path.take() {
            if current.is_empty()
                || seen.contains(&current)
                || current.matches('.').count() >= PATH_BELT
            {
                break;
            }
            seen.insert(current.clone());
            out.push(current.clone());
            let (root, tail) = current.split_once('.').unwrap_or((current.as_str(), ""));
            let (step, base) = match self.single_import(root) {
                Some((ImportKind::From, binding)) => {
                    let alias = binding.import.as_ref().expect("an import binding");
                    match (&alias.module, alias.level) {
                        (Some(module), 0) => (
                            format!("from\0{module}\0{}", alias.name),
                            Some(format!("{module}.{}", alias.name)),
                        ),
                        _ => break,
                    }
                }
                Some((ImportKind::ModAlias, binding)) => {
                    let alias = binding.import.as_ref().expect("an import binding");
                    (
                        format!("modalias\0{}", alias.name),
                        Some(alias.name.clone()),
                    )
                }
                Some((ImportKind::Mod, _)) => break,
                None => {
                    let base = self
                        .binding(root, None)
                        .and_then(|binding| binding.assigned.clone());
                    (format!("bind\0{root}"), base)
                }
            };
            if !followed.insert(step) {
                break;
            }
            path = base.map(|base| match tail {
                "" => base,
                tail => format!("{base}.{tail}"),
            });
        }
        out
    }

    fn bind(&mut self, name: String, binding: Binding) {
        self.binds.entry(name).or_default().push(binding);
    }

    /// `module_info`: the names one top-level statement binds.
    fn bind_statement(&mut self, file: &ParsedFile, statement: Node<'_>) {
        let statement = match statement.kind() {
            "decorated_definition" => field(statement, "definition").unwrap_or(statement),
            _ => statement,
        };
        let base = |kind, import, assigned| Binding {
            start_byte: statement.start_byte(),
            end_byte: statement.end_byte(),
            statement: kind,
            import,
            assigned,
        };
        match statement.kind() {
            "import_statement" | "import_from_statement" | "future_import_statement" => {
                let kind = if statement.kind() == "import_statement" {
                    StatementKind::Import
                } else {
                    StatementKind::From
                };
                for (local, import) in import_names(file, statement) {
                    self.bind(local, base(kind, Some(import), None));
                }
            }
            "function_definition" | "class_definition" => {
                let kind = if statement.kind() == "class_definition" {
                    StatementKind::Class
                } else {
                    StatementKind::Def
                };
                if let Some(name) = field(statement, "name") {
                    self.bind(identifier(file, name), base(kind, None, None));
                }
            }
            _ => {
                let mut names = Vec::new();
                nested_names(file, statement, &mut names);
                let assigned = assigned_value(file, statement);
                for name in names {
                    self.bind(name, base(StatementKind::Other, None, assigned.clone()));
                }
            }
        }
    }

    /// One walk of the whole tree: star imports, the `_Mod`/`_HPModule` poison sets, and the
    /// member writes before spellings.
    fn scan(&mut self, file: &ParsedFile, root: Node<'_>, writes: &mut BTreeSet<String>) {
        preorder(root, |node| {
            self.scan_node(file, node, writes);
            true
        });
    }

    fn scan_node(&mut self, file: &ParsedFile, node: Node<'_>, writes: &mut BTreeSet<String>) {
        match node.kind() {
            "import_from_statement"
                if children(node).iter().any(|c| c.kind() == "wildcard_import") =>
            {
                self.star = true;
            }
            "global_statement" | "nonlocal_statement" => {
                for name in children(node) {
                    self.poison.insert(identifier(file, name));
                }
            }
            "delete_statement" => {
                let mut names = Vec::new();
                for target in children(node) {
                    bind_names(file, target, &mut names);
                }
                self.poison.extend(names);
            }
            "named_expression" => {
                if let Some(name) = field(node, "name") {
                    self.poison.insert(identifier(file, name));
                }
            }
            "type_alias_statement" => {
                if let Some(name) = field(node, "left").and_then(|left| alias_name(left)) {
                    self.poison.insert(identifier(file, name));
                }
            }
            "attribute" | "subscript" if is_store(node) => {
                writes.extend(member_path(file, node));
            }
            "call" => member_operation(file, node, writes),
            _ => {}
        }
    }

    /// `_HPModule._record_captures`: `match` capture names, outside functions, classes and lambdas.
    fn captures(&mut self, file: &ParsedFile, statement: Node<'_>) {
        preorder(statement, |node| self.capture_node(file, node));
    }

    fn capture_node(&mut self, file: &ParsedFile, node: Node<'_>) -> bool {
        match node.kind() {
            "function_definition" | "class_definition" | "decorated_definition" | "lambda" => {
                return false
            }
            "splat_pattern" => {
                if let Some(name) = children(node).first() {
                    self.capture(file, *name);
                }
            }
            "as_pattern" if node.parent().is_some_and(|p| p.kind() == "case_pattern") => {
                if let Some(name) = children(node).last().filter(|n| n.kind() == "identifier") {
                    self.capture(file, *name);
                }
            }
            "dotted_name"
                if node.parent().is_some_and(|p| {
                    matches!(
                        p.kind(),
                        "case_pattern" | "union_pattern" | "keyword_pattern"
                    )
                }) =>
            {
                if let [name] = children(node).as_slice() {
                    self.capture(file, *name);
                }
            }
            _ => {}
        }
        true
    }

    fn capture(&mut self, file: &ParsedFile, name: Node<'_>) {
        let name = identifier(file, name);
        if name != "_" {
            self.poison.insert(name);
        }
    }
}

/// `(local name, alias)` of each name an import statement binds.
fn import_names(file: &ParsedFile, statement: Node<'_>) -> Vec<(String, ImportName)> {
    let (module, level) = match statement.kind() {
        "future_import_statement" => (Some("__future__".to_owned()), 0),
        "import_from_statement" => match field(statement, "module_name") {
            Some(module) if module.kind() == "relative_import" => {
                let parts = children(module);
                let level = parts
                    .iter()
                    .find(|p| p.kind() == "import_prefix")
                    .map_or(0, |p| file.node_text(p).matches('.').count());
                let name = parts.iter().find(|p| p.kind() == "dotted_name");
                (name.map(|name| dotted_text(file, *name)), level)
            }
            // The grammar requires `module_name`; a missing one reads as `from . import`.
            module => (module.map(|module| dotted_text(file, module)), 0),
        },
        _ => (None, 0),
    };
    let mut out = Vec::new();
    for child in children(statement) {
        let (name, asname) = match child.kind() {
            "wildcard_import" => ("*".to_owned(), None),
            "aliased_import" => (
                field(child, "name").map_or_else(String::new, |name| dotted_text(file, name)),
                field(child, "alias").map(|alias| identifier(file, alias)),
            ),
            "dotted_name"
                if field(statement, "module_name").is_none_or(|m| m.id() != child.id()) =>
            {
                (dotted_text(file, child), None)
            }
            _ => continue,
        };
        let local = asname.as_deref().unwrap_or(&name);
        let local = local.split('.').next().unwrap_or(local).to_owned();
        let import = ImportName {
            name,
            asname,
            module: module.clone(),
            level,
        };
        out.push((local, import));
    }
    out
}

fn dotted_text(file: &ParsedFile, node: Node<'_>) -> String {
    children(node)
        .into_iter()
        .map(|part| identifier(file, part))
        .collect::<Vec<_>>()
        .join(".")
}

/// `module_info`'s walk of a top-level statement other than an import or a definition.
fn nested_names(file: &ParsedFile, statement: Node<'_>, out: &mut Vec<String>) {
    preorder(statement, |node| {
        nested_node_names(file, node, out);
        true
    });
}

fn nested_node_names(file: &ParsedFile, node: Node<'_>, out: &mut Vec<String>) {
    match node.kind() {
        "assignment" | "augmented_assignment" | "for_statement" => {
            if let Some(left) = field(node, "left") {
                bind_names(file, left, out);
            }
        }
        "import_statement" | "import_from_statement" | "future_import_statement" => {
            out.extend(import_names(file, node).into_iter().map(|(local, _)| local));
        }
        "with_item" => {
            if let Some(target) = field(node, "value").and_then(as_target) {
                bind_names(file, target, out);
            }
        }
        "function_definition" | "class_definition" => {
            if let Some(name) = field(node, "name") {
                out.push(identifier(file, name));
            }
        }
        // `python_rejects` refused a handler whose name is not an identifier.
        "except_clause" | "except_group_clause" => {
            out.extend(except_alias(node).map(|name| identifier(file, name)));
        }
        "global_statement" | "nonlocal_statement" => {
            out.extend(
                children(node)
                    .into_iter()
                    .map(|name| identifier(file, name)),
            );
        }
        "named_expression" => {
            if let Some(name) = field(node, "name") {
                out.push(identifier(file, name));
            }
        }
        _ => {}
    }
}

/// `dotted(_hp_assignment(statement))`: the value of a one-Name-target assignment statement.
fn assigned_value(file: &ParsedFile, statement: Node<'_>) -> Option<String> {
    if statement.kind() != "expression_statement" {
        return None;
    }
    let [assignment] = children(statement)[..] else {
        return None;
    };
    if assignment.kind() != "assignment" {
        return None;
    }
    let target = ungroup(field(assignment, "left")?);
    let value = field(assignment, "right")?;
    if target.kind() != "identifier" || value.kind() == "assignment" {
        return None;
    }
    dotted(file, value)
}

/// `T` of `type T = ..` and of `type T[U] = ..`.
fn alias_name(left: Node<'_>) -> Option<Node<'_>> {
    let mut name = *children(left).first()?;
    if name.kind() == "generic_type" {
        name = *children(name).first()?;
    }
    (name.kind() == "identifier").then_some(name)
}

/// `_hp_member_path`: subscripts stripped, a dotted root, everything from `.__dict__` dropped.
pub(super) fn member_path(file: &ParsedFile, node: Node<'_>) -> Option<String> {
    let mut node = ungroup(node);
    while node.kind() == "subscript" {
        node = ungroup(field(node, "value")?);
    }
    let path = dotted(file, node)?;
    Some(match path.split_once(".__dict__") {
        Some((head, _)) => head.to_owned(),
        None => path,
    })
}

const SETATTR: &[&str] = &[
    "setattr",
    "delattr",
    "builtins.setattr",
    "builtins.delattr",
    "object.__setattr__",
    "object.__delattr__",
];
const RECEIVER_WRITERS: &[&str] = &[
    "__setattr__",
    "__delattr__",
    "url_value_preprocessor",
    "app_url_value_preprocessor",
];
const TABLES: &[&str] = &["__dict__", "routes", "view_functions", "model_fields"];
const MUTATORS: &[&str] = &[
    "__setitem__",
    "__delitem__",
    "append",
    "extend",
    "insert",
    "clear",
    "pop",
    "popitem",
    "remove",
    "reverse",
    "sort",
    "update",
    "setdefault",
];

/// `_HPModule._record_member_operation`.
fn member_operation(file: &ParsedFile, call: Node<'_>, writes: &mut BTreeSet<String>) {
    let function = field(call, "function").map(ungroup);
    let callee = function.and_then(|function| dotted(file, function));
    let Some((function, callee)) = function.zip(callee) else {
        return;
    };
    let arguments = positional_arguments(call);
    let root = arguments.first().and_then(|first| dotted(file, *first));
    if let (true, Some(root), Some(name)) =
        (SETATTR.contains(&callee.as_str()), root, arguments.get(1))
    {
        writes.insert(match str_constant(file, *name) {
            StrConstant::Value(name) => format!("{root}.{name}"),
            // An undecoded constant writes the root: stricter than the script's `root.name`.
            StrConstant::Unproven | StrConstant::NotStr => root,
        });
    }
    let last = callee.rsplit('.').next().unwrap_or(&callee);
    let object = field(function, "object").filter(|_| function.kind() == "attribute");
    let receiver = object.and_then(|object| dotted(file, object));
    if RECEIVER_WRITERS.contains(&last) {
        writes.extend(receiver.clone());
    }
    let table = receiver.as_deref().and_then(|r| r.rsplit('.').next());
    if table.is_some_and(|table| TABLES.contains(&table)) && MUTATORS.contains(&last) {
        writes.extend(object.and_then(|object| member_path(file, object)));
    }
}

/// `call.args`: positional and starred arguments, a lone generator argument included (the
/// grammar always gives a call its `arguments`).
pub(super) fn positional_arguments(call: Node<'_>) -> Vec<Node<'_>> {
    match field(call, "arguments") {
        Some(list) if list.kind() == "argument_list" => children(list)
            .into_iter()
            .filter(|a| !matches!(a.kind(), "keyword_argument" | "dictionary_splat"))
            .collect(),
        generator => generator.into_iter().collect(),
    }
}
