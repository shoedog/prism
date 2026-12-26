//! `binding_at` for every site of one file in one pass (#1088 PR 1b).
//!
//! A query costs a descent from the root, the statements of every enclosing block and the
//! file block. Answered one by one, a file of N functions with one site each costs N * N.
//! `GoFileBindings` keeps what the queries share: one cursor that only moves forward while
//! the bytes ascend (`Descent`), each block's declaring statements by name, and the file
//! block by name. The answers are `binding_at`'s, which is this type asked once.

use super::*;
use std::collections::HashMap;
use tree_sitter::TreeCursor;

/// The nodes from the root to the deepest node holding a byte, kept over ascending queries:
/// each child list is walked once.
pub(crate) struct Descent<'f> {
    root: Node<'f>,
    cursor: TreeCursor<'f>,
    /// The cursor's node and its ancestors, from the root.
    path: Vec<Node<'f>>,
    last: usize,
}

impl<'f> Descent<'f> {
    pub(crate) fn new(file: &'f ParsedFile) -> Self {
        let root = file.tree.root_node();
        Self {
            root,
            cursor: root.walk(),
            path: vec![root],
            last: 0,
        }
    }

    /// The root (whatever it spans) and every node below it on the way to the deepest one
    /// with `start <= byte < end`. A byte lower than the one asked before starts again.
    pub(crate) fn path(&mut self, byte: usize) -> &[Node<'f>] {
        if byte < self.last {
            self.cursor = self.root.walk();
            self.path.truncate(1);
        }
        self.last = byte;
        // The cursor's node ends at or before the byte: go on with its next sibling, or with
        // its parent's when it is the last child.
        let mut climbed = false;
        while self.path.len() > 1 && self.end() <= byte {
            if self.cursor.goto_next_sibling() {
                *self.path.last_mut().expect("the root stays") = self.cursor.node();
                climbed = false;
            } else {
                self.cursor.goto_parent();
                self.path.pop();
                climbed = true;
            }
        }
        // A climb that stopped at a node holding the byte has passed all its children.
        while !climbed && self.holds(byte) && self.cursor.goto_first_child() {
            self.path.push(self.cursor.node());
            while self.end() <= byte {
                if !self.cursor.goto_next_sibling() {
                    self.cursor.goto_parent();
                    self.path.pop();
                    climbed = true;
                    break;
                }
                *self.path.last_mut().expect("just pushed") = self.cursor.node();
            }
        }
        let held = if self.path.len() > 1 && !self.holds(byte) {
            self.path.len() - 1
        } else {
            self.path.len()
        };
        &self.path[..held]
    }

    fn end(&self) -> usize {
        self.path.last().expect("the root stays").end_byte()
    }

    fn holds(&self, byte: usize) -> bool {
        let node = self.path.last().expect("the root stays");
        self.path.len() == 1 || (node.start_byte() <= byte && byte < node.end_byte())
    }
}

/// The bindings of one Go file's names.
pub(crate) struct GoFileBindings<'f> {
    file: &'f ParsedFile,
    /// Block or clause (node id) -> name -> the statements directly in it that declare the
    /// name, in order.
    declaring: HashMap<usize, HashMap<&'f str, Vec<Node<'f>>>>,
    file_block: Option<FileBlock>,
}

impl<'f> GoFileBindings<'f> {
    pub(crate) fn new(file: &'f ParsedFile) -> Self {
        Self {
            file,
            declaring: HashMap::new(),
            file_block: None,
        }
    }

    pub(crate) fn declares_package_name(file: &ParsedFile, name: &str) -> bool {
        let root = file.tree.root_node();
        let found = root.named_children(&mut root.walk()).any(|declaration| {
            top_level_names(declaration)
                .into_iter()
                .any(|(_, node)| file.node_text(&node) == name)
        });
        found
    }

    /// Which declaration `name` denotes at `byte`, `path` being the nodes that hold the byte
    /// from the root down (`Descent::path`).
    pub(crate) fn binding(&mut self, name: &str, byte: usize, path: &[Node<'f>]) -> GoBinding {
        let file = self.file;
        if file.language != Language::Go || name.is_empty() || name == "_" {
            return unbound(GoBindingKind::Unresolved);
        }
        if path.get(1).is_some_and(|top| top.has_error()) {
            return unbound(GoBindingKind::Unknown(GoUnknownReason::ParseError));
        }
        // Error recovery can hide a missed Go separator in any declaration (`boundary_cert`).
        if file.tree.root_node().has_error() {
            return unbound(GoBindingKind::Unknown(GoUnknownReason::ImportParseError));
        }
        if !file.go_boundary_agreed() {
            return line_break();
        }
        let walker = Walker { file, name, byte };
        for depth in (1..path.len()).rev() {
            let scope = path[depth];
            let declaring = match scope.kind() {
                "block" | "expression_case" | "default_case" | "type_case"
                | "communication_case" => self
                    .declaring
                    .entry(scope.id())
                    .or_insert_with(|| declaring_statements(file, scope))
                    .get(name)
                    .map_or(&[][..], Vec::as_slice),
                _ => &[],
            };
            if let Some(found) = walker.scope(scope, path[depth - 1], declaring) {
                return found;
            }
        }
        self.file_block
            .get_or_insert_with(|| FileBlock::read(file))
            .binding(name)
    }
}

/// Every name the statements directly in `scope` declare, with those statements in order.
fn declaring_statements<'f>(
    file: &'f ParsedFile,
    scope: Node<'f>,
) -> HashMap<&'f str, Vec<Node<'f>>> {
    let mut out: HashMap<&'f str, Vec<Node<'f>>> = HashMap::new();
    for statement in statements(scope) {
        for name in declared_names(statement) {
            let held = out.entry(file.node_text(&name)).or_default();
            if held.last().map(Node::id) != Some(statement.id()) {
                held.push(statement);
            }
        }
    }
    out
}

/// The name nodes a statement declares in its block.
fn declared_names(statement: Node<'_>) -> Vec<Node<'_>> {
    match statement.kind() {
        "short_var_declaration" => statement
            .child_by_field_name("left")
            .map_or_else(Vec::new, binders),
        "var_declaration" => spec_names(statement, "var_spec"),
        "const_declaration" => spec_names(statement, "const_spec"),
        "type_declaration" => type_names(statement),
        _ => Vec::new(),
    }
}

/// The file block: a package-level declaration of this file, an explicit alias, else the
/// readable default specs as candidates.
struct FileBlock {
    /// `file_block_readable`; every answer is `Unknown` otherwise.
    readable: bool,
    /// The first package-level declaration of each name.
    top_level: HashMap<String, GoBinding>,
    /// Each explicit alias with its specs and their spans.
    aliases: HashMap<String, Vec<(usize, Range<usize>)>>,
    /// A default spec's path is not read: it may be the one whose clause is the name.
    unread_default: bool,
    defaults: Vec<usize>,
}

impl FileBlock {
    fn read(file: &ParsedFile) -> Self {
        let specs = file.go_import_specs();
        let mut block = Self {
            readable: file_block_readable(file, &specs),
            top_level: HashMap::new(),
            aliases: HashMap::new(),
            unread_default: false,
            defaults: Vec::new(),
        };
        if !block.readable {
            return block;
        }
        let root = file.tree.root_node();
        let mut cursor = root.walk();
        for child in root.named_children(&mut cursor) {
            for (kind, name) in top_level_names(child) {
                block
                    .top_level
                    .entry(file.node_text(&name).to_string())
                    .or_insert_with(|| bound(GoBindingKind::PackageLevel(kind), name));
            }
        }
        for (index, spec) in specs.into_iter().enumerate() {
            match spec.name {
                GoImportName::Alias(alias) => block
                    .aliases
                    .entry(alias)
                    .or_default()
                    .push((index, spec.span)),
                GoImportName::Default => {
                    block.unread_default |= spec.path_state != GoImportPathState::Read;
                    block.defaults.push(index);
                }
                GoImportName::Dot | GoImportName::Blank => {}
            }
        }
        block
    }

    fn binding(&self, name: &str) -> GoBinding {
        if !self.readable {
            return unbound(GoBindingKind::Unknown(GoUnknownReason::ImportParseError));
        }
        // Go accepts `init` in the file block only as a function's name, which declares
        // nothing there.
        if name == "init" {
            return unbound(GoBindingKind::Unresolved);
        }
        let aliases = self.aliases.get(name).map_or(&[][..], Vec::as_slice);
        match (self.top_level.get(name), aliases) {
            (Some(_), [_, ..]) | (None, [_, _, ..]) => {
                unbound(GoBindingKind::Unknown(GoUnknownReason::Conflict))
            }
            (Some(found), []) => found.clone(),
            (None, [(index, span)]) => GoBinding {
                kind: GoBindingKind::ImportAlias(*index),
                decl: Some(span.clone()),
            },
            (None, []) if self.unread_default => {
                unbound(GoBindingKind::Unknown(GoUnknownReason::UnreadableImport))
            }
            (None, []) if self.defaults.is_empty() => unbound(GoBindingKind::Unresolved),
            (None, []) => unbound(GoBindingKind::ImportDefault(self.defaults.clone())),
        }
    }
}

/// The names a top-level declaration puts in the package block, in source order.
fn top_level_names(node: Node<'_>) -> Vec<(GoTopKind, Node<'_>)> {
    let (kind, names) = match node.kind() {
        "function_declaration" => (
            GoTopKind::Func,
            node.child_by_field_name("name").into_iter().collect(),
        ),
        "var_declaration" => (GoTopKind::Var, spec_names(node, "var_spec")),
        "const_declaration" => (GoTopKind::Const, spec_names(node, "const_spec")),
        "type_declaration" => (GoTopKind::Type, type_names(node)),
        _ => return Vec::new(),
    };
    names.into_iter().map(|name| (kind, name)).collect()
}

fn spec_names<'t>(declaration: Node<'t>, spec_kind: &str) -> Vec<Node<'t>> {
    let mut specs = Vec::new();
    collect_kind(declaration, spec_kind, &mut specs);
    specs
        .into_iter()
        .flat_map(|spec| {
            let mut cursor = spec.walk();
            spec.children_by_field_name("name", &mut cursor)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn type_names(declaration: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = declaration.walk();
    declaration
        .named_children(&mut cursor)
        .filter_map(|spec| spec.child_by_field_name("name"))
        .collect()
}

/// The binders of an expression list.
fn binders(list: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .filter(|n| BINDER_KINDS.contains(&n.kind()))
        .collect()
}
