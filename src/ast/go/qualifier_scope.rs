//! Site-local binding of a Go identifier (go-calls slice 1, PR 1a; issue #1088).
//!
//! `binding_at(file, name, byte)` answers which declaration `name` denotes at
//! `byte` by Go's scope rules (spec, "Declarations and scope"): a constant or
//! variable declared in a function is visible from the END of its ConstSpec,
//! VarSpec or ShortVarDecl (so in `lib := lib.New()` the right side reads the
//! import), a local type from its identifier, a parameter, result or receiver in
//! the function body, a type parameter from the function's name, an if/for/switch
//! init-statement name through the whole statement (the `else` branch included),
//! a range variable in the loop body, a type-switch name in clause bodies and a
//! select-receive name in its clause. A `:=` that names a variable already
//! declared in the same block (the function's parameters share the body's block)
//! redeclares nothing. Labels and field names bind nothing. A binder spelled like a
//! predeclared name (`nil := ..`; Tree-sitter gives `nil`, `true`, `false` and `iota`
//! node kinds of their own) declares like any identifier.
//!
//! Comment-induced semicolons: a general comment holding a newline acts like a newline
//! in Go (spec, "Comments", "Semicolons"), so Go may insert a semicolon there and end a
//! declaration where Tree-sitter, which skips comments, parses it as going on. When the
//! byte lies inside the parsed range of a block-level `:=`, `var` spec or `const` spec
//! that has a binder spelled like the name (for `:=`, one that declares it: no earlier
//! declaration of the name in the same block), and a `/* .. */` comment whose text holds
//! a `\n` lies in that declaration between its first byte and the byte, the answer is
//! `Unknown(CommentNewline)`. The token before the comment is not read, so a comment
//! after `(` or `,`, where Go inserts nothing, is refused too (fails closed). In an
//! if/for/switch init statement the same split leaves Tree-sitter with a parse error.
//!
//! Nothing nearer: the file block. A package-level declaration of this file binds
//! the name (Go rejects an import of the same name in the package, so no import is
//! then looked up); an explicit alias spec binds it; otherwise the readable default
//! specs are the candidates, of which the one whose provider clause is the name
//! binds it (decided with module facts, PR 1b; the path's last segment is never
//! read). A default spec whose path is not read (an escape) may be the one, so the
//! default names are then `Unknown`. The name `init` binds nothing in the file block
//! (`Unresolved`): Go accepts it there only as a function's name, and `func init` declares
//! nothing in the package block (an `init` import or `var`/`const`/`type` does not compile).
//!
//! A parse error in the enclosing top-level declaration is `Unknown`. The file block is
//! read only in a file with no parse error anywhere and with the source-file structure
//! Go requires and Tree-sitter does not check (`file_block_readable`); otherwise every
//! file-block answer (import, package-level declaration, unresolved) is `Unknown`,
//! never a proved import. A syntax error in another declaration withholds it too: a
//! damaged declaration can hide a package-level binding or an import of the name.
#![cfg_attr(not(test), allow(dead_code))] // consumed by PR 1c; tests read it now

use crate::ast::go::import_specs::{GoImportName, GoImportPathState, GoImportSpec};
use crate::ast::go_calls::receiver_type_parameters;
use crate::ast::ParsedFile;
use crate::languages::Language;
use std::ops::Range;
use tree_sitter::Node;

/// Kind of a package-level declaration of the queried file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoTopKind {
    Func,
    Var,
    Const,
    Type,
}

/// Why the walker cannot answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GoUnknownReason {
    /// The top-level declaration enclosing the byte holds a parse error.
    ParseError,
    /// The file block is unread: the file holds a parse error, or Go rejects its structure
    /// (`file_block_readable`).
    ImportParseError,
    /// No nearer declaration and no alias, but a default spec's path is not read (an
    /// escape): that spec may be the one whose package clause is the name.
    UnreadableImport,
    /// Two explicit aliases, or an alias beside a package-level declaration, share the name
    /// (invalid Go).
    Conflict,
    /// A general comment holding a newline lies inside a parsed block-level `:=`, `var` spec
    /// or `const` spec that names the name, before the byte: Go may insert a semicolon there
    /// and end the declaration before the byte, where Tree-sitter does not (module doc).
    CommentNewline,
}

/// Which declaration a name denotes at a byte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoBindingKind {
    /// The explicit alias of spec `n` (index into `go_import_specs()`).
    ImportAlias(usize),
    /// No nearer declaration and no alias: the name is an import iff one of these readable
    /// default specs has a provider whose clause is the name (PR 1b); else it is not one.
    ImportDefault(Vec<usize>),
    /// A parameter of the enclosing function or method declaration.
    Parameter,
    /// A named result of the enclosing function or method declaration.
    NamedResult,
    /// The method receiver.
    Receiver,
    /// A parameter of an enclosing function literal.
    ClosureParameter,
    /// A named result of an enclosing function literal.
    ClosureResult,
    /// A type parameter of the enclosing function, method receiver or generic type.
    TypeParameter,
    /// A `:=` local in a block.
    ShortVar,
    /// A `var` local.
    Var,
    /// A `const` local.
    Const,
    /// A local `type` declaration.
    LocalType,
    /// A `:=` name of an if/for/switch init statement.
    InitStatement,
    /// A `for .. := range` variable.
    Range,
    /// A `case x := <-ch:` name.
    SelectReceive,
    /// A `switch x := v.(type)` name.
    TypeSwitch,
    /// A package-level declaration of this file.
    PackageLevel(GoTopKind),
    /// Nothing in this file binds the name (another file's package-level declaration, an
    /// exported name of a dot-imported package, or the universe may).
    Unresolved,
    /// The walker cannot answer.
    Unknown(GoUnknownReason),
}

/// The answer of `binding_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoBinding {
    pub(crate) kind: GoBindingKind,
    /// Byte span of the declaring identifier (of the spec, for `ImportAlias`); `None` for
    /// `ImportDefault`, `Unresolved` and `Unknown`.
    pub(crate) decl: Option<Range<usize>>,
}

impl GoBinding {
    /// A declaration nearer than the file block binds the name (it is no import here).
    pub(crate) fn is_local(&self) -> bool {
        !matches!(
            self.kind,
            GoBindingKind::ImportAlias(_)
                | GoBindingKind::ImportDefault(_)
                | GoBindingKind::PackageLevel(_)
                | GoBindingKind::Unresolved
                | GoBindingKind::Unknown(_)
        )
    }
}

/// Which declaration `name` denotes at `byte` of the Go file `file`.
pub(crate) fn binding_at(file: &ParsedFile, name: &str, byte: usize) -> GoBinding {
    if file.language != Language::Go || name.is_empty() || name == "_" {
        return unbound(GoBindingKind::Unresolved);
    }
    let root = file.tree.root_node();
    let mut top = None;
    let mut cursor = root.walk();
    for child in root.children(&mut cursor) {
        if child.start_byte() <= byte && byte < child.end_byte() {
            top = Some(child);
            break;
        }
    }
    if let Some(top) = top {
        if top.has_error() {
            return unbound(GoBindingKind::Unknown(GoUnknownReason::ParseError));
        }
        let walker = Walker { file, name, byte };
        let mut node = top.descendant_for_byte_range(byte, byte);
        while let Some(scope) = node {
            if let Some(found) = walker.scope(scope) {
                return found;
            }
            if scope.id() == top.id() {
                break;
            }
            node = scope.parent();
        }
    }
    file_block(file, name)
}

fn unbound(kind: GoBindingKind) -> GoBinding {
    GoBinding { kind, decl: None }
}

fn bound(kind: GoBindingKind, node: Node<'_>) -> GoBinding {
    GoBinding {
        kind,
        decl: Some(node.start_byte()..node.end_byte()),
    }
}

struct Walker<'f> {
    file: &'f ParsedFile,
    name: &'f str,
    byte: usize,
}

impl Walker<'_> {
    fn is_name(&self, node: Node<'_>) -> bool {
        self.file.node_text(&node) == self.name
    }

    /// The binding `scope` contributes at the byte, if any. `scope` contains the byte.
    fn scope(&self, scope: Node<'_>) -> Option<GoBinding> {
        match scope.kind() {
            "block" => self.block(scope, self.signature(scope)),
            "expression_case" | "default_case" | "type_case" | "communication_case" => {
                self.block(scope, self.clause(scope))
            }
            "if_statement" | "expression_switch_statement" | "type_switch_statement" => scope
                .child_by_field_name("initializer")
                .and_then(|init| self.init_statement(init)),
            "for_statement" => self.for_statement(scope),
            "function_declaration" | "type_spec" | "type_alias" => scope
                .child_by_field_name("type_parameters")
                .filter(|list| list.start_byte() <= self.byte)
                .and_then(|list| self.type_parameters(list)),
            "method_declaration" => self.receiver_type_parameters(scope),
            _ => None,
        }
    }

    /// Statements of a block or clause before the byte, in order. `current` is what the
    /// scope declares implicitly (parameters for a body, the clause name for a case).
    fn block(&self, scope: Node<'_>, mut current: Option<GoBinding>) -> Option<GoBinding> {
        for statement in statements(scope) {
            if statement.start_byte() >= self.byte {
                break;
            }
            let declared = match statement.kind() {
                "short_var_declaration" => {
                    // A name already declared in this block is reused, not declared.
                    if current.is_some() {
                        None
                    } else if statement.end_byte() > self.byte {
                        if self.short_var_name(statement).is_some()
                            && self.newline_comment_before_byte(statement)
                        {
                            return Some(unbound(GoBindingKind::Unknown(
                                GoUnknownReason::CommentNewline,
                            )));
                        }
                        None
                    } else {
                        self.short_var_name(statement)
                            .map(|n| bound(GoBindingKind::ShortVar, n))
                    }
                }
                "var_declaration" | "const_declaration" => {
                    let (spec_kind, binding) = if statement.kind() == "var_declaration" {
                        ("var_spec", GoBindingKind::Var)
                    } else {
                        ("const_spec", GoBindingKind::Const)
                    };
                    if self.spec_split_by_comment(statement, spec_kind) {
                        return Some(unbound(GoBindingKind::Unknown(
                            GoUnknownReason::CommentNewline,
                        )));
                    }
                    self.specs(statement, spec_kind, binding)
                }
                "type_declaration" => self.local_type(statement),
                _ => None,
            };
            if declared.is_some() {
                current = declared;
            }
        }
        current
    }

    /// Parameters, results and receiver of the function whose body is `block`.
    fn signature(&self, block: Node<'_>) -> Option<GoBinding> {
        let owner = block.parent()?;
        if owner.child_by_field_name("body").map(|b| b.id()) != Some(block.id()) {
            return None;
        }
        let closure = match owner.kind() {
            "function_declaration" | "method_declaration" => false,
            "func_literal" => true,
            _ => return None,
        };
        if let Some(receiver) = owner.child_by_field_name("receiver") {
            if let Some(n) = self.parameter_name(receiver) {
                return Some(bound(GoBindingKind::Receiver, n));
            }
        }
        if let Some(params) = owner.child_by_field_name("parameters") {
            if let Some(n) = self.parameter_name(params) {
                let kind = if closure {
                    GoBindingKind::ClosureParameter
                } else {
                    GoBindingKind::Parameter
                };
                return Some(bound(kind, n));
            }
        }
        let result = owner
            .child_by_field_name("result")
            .filter(|r| r.kind() == "parameter_list")?;
        let n = self.parameter_name(result)?;
        let kind = if closure {
            GoBindingKind::ClosureResult
        } else {
            GoBindingKind::NamedResult
        };
        Some(bound(kind, n))
    }

    fn parameter_name<'t>(&self, list: Node<'t>) -> Option<Node<'t>> {
        let mut cursor = list.walk();
        let declarations: Vec<Node<'t>> = list.named_children(&mut cursor).collect();
        declarations.into_iter().find_map(|declaration| {
            if !matches!(
                declaration.kind(),
                "parameter_declaration" | "variadic_parameter_declaration"
            ) {
                return None;
            }
            let mut names = declaration.walk();
            let found = declaration
                .children_by_field_name("name", &mut names)
                .find(|n| self.is_name(*n));
            found
        })
    }

    /// The implicit name of a type-switch clause or a select-receive clause, visible
    /// after the clause's colon.
    fn clause(&self, clause: Node<'_>) -> Option<GoBinding> {
        let colon = {
            let mut cursor = clause.walk();
            let found = clause.children(&mut cursor).find(|c| c.kind() == ":");
            found
        }?;
        if self.byte < colon.end_byte() {
            return None;
        }
        match clause.kind() {
            "type_case" | "default_case" => {
                let switch = clause
                    .parent()
                    .filter(|p| p.kind() == "type_switch_statement")?;
                let alias = switch.child_by_field_name("alias")?;
                let n = self.list_name(alias)?;
                Some(bound(GoBindingKind::TypeSwitch, n))
            }
            "communication_case" => {
                let receive = clause
                    .child_by_field_name("communication")
                    .filter(|c| c.kind() == "receive_statement")?;
                if !declares(receive) {
                    return None;
                }
                let n = self.list_name(receive.child_by_field_name("left")?)?;
                Some(bound(GoBindingKind::SelectReceive, n))
            }
            _ => None,
        }
    }

    fn init_statement(&self, init: Node<'_>) -> Option<GoBinding> {
        if init.kind() != "short_var_declaration" || self.byte < init.end_byte() {
            return None;
        }
        self.short_var_name(init)
            .map(|n| bound(GoBindingKind::InitStatement, n))
    }

    fn for_statement(&self, statement: Node<'_>) -> Option<GoBinding> {
        let mut cursor = statement.walk();
        let header = statement
            .named_children(&mut cursor)
            .find(|c| matches!(c.kind(), "for_clause" | "range_clause"))?;
        if header.kind() == "for_clause" {
            return header
                .child_by_field_name("initializer")
                .and_then(|init| self.init_statement(init));
        }
        let body = statement.child_by_field_name("body")?;
        if !declares(header) || self.byte < body.start_byte() {
            return None;
        }
        let n = self.list_name(header.child_by_field_name("left")?)?;
        Some(bound(GoBindingKind::Range, n))
    }

    fn type_parameters(&self, list: Node<'_>) -> Option<GoBinding> {
        let mut cursor = list.walk();
        let declarations: Vec<Node<'_>> = list.named_children(&mut cursor).collect();
        declarations.into_iter().find_map(|declaration| {
            let mut names = declaration.walk();
            let found = declaration
                .children_by_field_name("name", &mut names)
                .find(|n| self.is_name(*n))
                .map(|n| bound(GoBindingKind::TypeParameter, n));
            found
        })
    }

    fn receiver_type_parameters(&self, method: Node<'_>) -> Option<GoBinding> {
        let name = method.child_by_field_name("name")?;
        if self.byte < name.start_byte() {
            return None;
        }
        receiver_type_parameters(method)
            .into_iter()
            .find(|n| self.is_name(*n))
            .map(|n| bound(GoBindingKind::TypeParameter, n))
    }

    fn short_var_name<'t>(&self, declaration: Node<'t>) -> Option<Node<'t>> {
        self.list_name(declaration.child_by_field_name("left")?)
    }

    /// The binder of the name in an expression list (the left side of `:=`, a range
    /// clause, a type-switch guard or a select receive).
    fn list_name<'t>(&self, list: Node<'t>) -> Option<Node<'t>> {
        let mut cursor = list.walk();
        let found = list
            .named_children(&mut cursor)
            .find(|n| BINDER_KINDS.contains(&n.kind()) && self.is_name(*n));
        found
    }

    /// Whether a spec of `declaration` holding the byte names the name and holds a newline
    /// comment before the byte (module doc, "Comment-induced semicolons").
    fn spec_split_by_comment(&self, declaration: Node<'_>, kind: &str) -> bool {
        let mut specs = Vec::new();
        collect_kind(declaration, kind, &mut specs);
        specs.into_iter().any(|spec| {
            if spec.start_byte() >= self.byte || spec.end_byte() <= self.byte {
                return false;
            }
            let mut cursor = spec.walk();
            let names = spec
                .children_by_field_name("name", &mut cursor)
                .any(|n| self.is_name(n));
            names && self.newline_comment_before_byte(spec)
        })
    }

    /// Whether a `/* .. */` comment whose text holds a newline lies in `node` and ends at
    /// or before the byte.
    fn newline_comment_before_byte(&self, node: Node<'_>) -> bool {
        if node.start_byte() >= self.byte {
            return false;
        }
        if node.kind() == "comment" {
            let text = self.file.node_text(&node);
            return node.end_byte() <= self.byte && text.starts_with("/*") && text.contains('\n');
        }
        let mut cursor = node.walk();
        let children: Vec<Node<'_>> = node.children(&mut cursor).collect();
        children
            .into_iter()
            .any(|child| self.newline_comment_before_byte(child))
    }

    /// The last var or const spec of `declaration` that names the name and ends before
    /// the byte.
    fn specs(
        &self,
        declaration: Node<'_>,
        kind: &str,
        binding: GoBindingKind,
    ) -> Option<GoBinding> {
        let mut specs = Vec::new();
        collect_kind(declaration, kind, &mut specs);
        specs
            .into_iter()
            .filter(|spec| spec.end_byte() <= self.byte)
            .filter_map(|spec| {
                let mut cursor = spec.walk();
                let found = spec
                    .children_by_field_name("name", &mut cursor)
                    .find(|n| self.is_name(*n));
                found
            })
            .last()
            .map(|n| bound(binding.clone(), n))
    }

    fn local_type(&self, declaration: Node<'_>) -> Option<GoBinding> {
        let mut cursor = declaration.walk();
        let specs: Vec<Node<'_>> = declaration.named_children(&mut cursor).collect();
        specs
            .into_iter()
            .filter(|spec| matches!(spec.kind(), "type_spec" | "type_alias"))
            .filter_map(|spec| spec.child_by_field_name("name"))
            .filter(|n| n.start_byte() <= self.byte && self.is_name(*n))
            .last()
            .map(|n| bound(GoBindingKind::LocalType, n))
    }
}

/// Node kinds of a binder in an expression list: an identifier, or one of the predeclared
/// names Tree-sitter gives a node kind of its own (Go lets a local shadow them).
const BINDER_KINDS: [&str; 5] = ["identifier", "nil", "true", "false", "iota"];

/// Statements of a block or case clause, through `statement_list` and labels.
fn statements(scope: Node<'_>) -> Vec<Node<'_>> {
    fn push<'t>(node: Node<'t>, out: &mut Vec<Node<'t>>) {
        match node.kind() {
            "statement_list" => {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    push(child, out);
                }
            }
            "labeled_statement" => {
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    if child.kind() != "label_name" {
                        push(child, out);
                    }
                }
            }
            _ => out.push(node),
        }
    }
    let mut out = Vec::new();
    let mut cursor = scope.walk();
    for child in scope.named_children(&mut cursor) {
        if child.kind() == "statement_list" || child.kind() == "labeled_statement" {
            push(child, &mut out);
        } else if scope.kind() == "block" {
            out.push(child);
        }
    }
    out
}

/// A range clause or receive statement whose operator is `:=`.
fn declares(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let found = node.children(&mut cursor).any(|c| c.kind() == ":=");
    found
}

fn collect_kind<'t>(node: Node<'t>, kind: &str, out: &mut Vec<Node<'t>>) {
    if node.kind() == kind {
        out.push(node);
        return;
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        collect_kind(child, kind, out);
    }
}

/// The file block: a package-level declaration of this file, an explicit alias, else
/// the readable default specs as candidates.
fn file_block(file: &ParsedFile, name: &str) -> GoBinding {
    let specs = file.go_import_specs();
    if !file_block_readable(file, &specs) {
        return unbound(GoBindingKind::Unknown(GoUnknownReason::ImportParseError));
    }
    // Go accepts `init` in the file block only as a function's name, which declares
    // nothing there.
    if name == "init" {
        return unbound(GoBindingKind::Unresolved);
    }
    let root = file.tree.root_node();
    let mut cursor = root.walk();
    let top_level = root
        .named_children(&mut cursor)
        .find_map(|child| top_level_declaration(file, child, name));
    let aliases: Vec<usize> = specs
        .iter()
        .enumerate()
        .filter(|(_, spec)| matches!(&spec.name, GoImportName::Alias(alias) if alias == name))
        .map(|(index, _)| index)
        .collect();
    match (top_level, aliases.as_slice()) {
        (Some(_), [_, ..]) | (None, [_, _, ..]) => {
            return unbound(GoBindingKind::Unknown(GoUnknownReason::Conflict))
        }
        (Some(found), []) => return found,
        (None, [index]) => {
            let spec = &specs[*index];
            return GoBinding {
                kind: GoBindingKind::ImportAlias(*index),
                decl: Some(spec.span.clone()),
            };
        }
        (None, []) => {}
    }
    let is_default = |spec: &&GoImportSpec| spec.name == GoImportName::Default;
    if specs
        .iter()
        .filter(is_default)
        .any(|spec| spec.path_state != GoImportPathState::Read)
    {
        return unbound(GoBindingKind::Unknown(GoUnknownReason::UnreadableImport));
    }
    let defaults: Vec<usize> = specs
        .iter()
        .enumerate()
        .filter(|(_, spec)| is_default(spec))
        .map(|(index, _)| index)
        .collect();
    if defaults.is_empty() {
        unbound(GoBindingKind::Unresolved)
    } else {
        unbound(GoBindingKind::ImportDefault(defaults))
    }
}

/// Whether the file block can be read: no parse error anywhere in the file, and the
/// source-file structure Go requires (spec, "Source file organization") that Tree-sitter
/// does not check: exactly one package clause, first; import declarations next, before
/// every other declaration; nothing but function, method, `var`, `const` and `type`
/// declarations after them (Tree-sitter accepts statements at top level); and every
/// import path accepted by Go (no `Invalid` spec: an empty path, a malformed escape, a
/// character the type checker refuses).
fn file_block_readable(file: &ParsedFile, specs: &[GoImportSpec]) -> bool {
    #[derive(PartialEq)]
    enum Phase {
        Package,
        Imports,
        Declarations,
    }
    let root = file.tree.root_node();
    if root.has_error() {
        return false;
    }
    let mut phase = Phase::Package;
    let mut cursor = root.walk();
    for child in root.named_children(&mut cursor) {
        phase = match (child.kind(), phase) {
            ("comment", phase) => phase,
            ("package_clause", Phase::Package) => Phase::Imports,
            ("import_declaration", Phase::Imports) => Phase::Imports,
            (
                "function_declaration"
                | "method_declaration"
                | "var_declaration"
                | "const_declaration"
                | "type_declaration",
                Phase::Imports | Phase::Declarations,
            ) => Phase::Declarations,
            _ => return false,
        };
    }
    phase != Phase::Package
        && specs
            .iter()
            .all(|spec| spec.path_state != GoImportPathState::Invalid)
}

/// A package-level declaration of `name` by the top-level node `node`.
fn top_level_declaration(file: &ParsedFile, node: Node<'_>, name: &str) -> Option<GoBinding> {
    let is_name = |n: &Node<'_>| file.node_text(n) == name;
    match node.kind() {
        "function_declaration" => node
            .child_by_field_name("name")
            .filter(|n| is_name(n))
            .map(|n| bound(GoBindingKind::PackageLevel(GoTopKind::Func), n)),
        "var_declaration" | "const_declaration" => {
            let (spec_kind, kind) = if node.kind() == "var_declaration" {
                ("var_spec", GoTopKind::Var)
            } else {
                ("const_spec", GoTopKind::Const)
            };
            let mut specs = Vec::new();
            collect_kind(node, spec_kind, &mut specs);
            specs.into_iter().find_map(|spec| {
                let mut cursor = spec.walk();
                let found = spec
                    .children_by_field_name("name", &mut cursor)
                    .find(|n| is_name(n))
                    .map(|n| bound(GoBindingKind::PackageLevel(kind), n));
                found
            })
        }
        "type_declaration" => {
            let mut cursor = node.walk();
            let specs: Vec<Node<'_>> = node.named_children(&mut cursor).collect();
            specs
                .into_iter()
                .filter_map(|spec| spec.child_by_field_name("name"))
                .find(|n| is_name(n))
                .map(|n| bound(GoBindingKind::PackageLevel(GoTopKind::Type), n))
        }
        _ => None,
    }
}
