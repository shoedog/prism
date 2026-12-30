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
//! Boundaries: the walker reads Tree-sitter's statements, specs and headers, which end
//! where Go's do only in a boundary-agreed file (`boundary_cert`: Tree-sitter ends a list
//! element at every semicolon Go inserts at a line break; a newline or a comment can end a
//! Go declaration or header where Tree-sitter reads on). In a file that is not agreed every
//! answer is `Unknown`: `LineBreak`, `ParseError` in a declaration with a parse error, or `ImportParseError` beside one.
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
//! A parse error anywhere in the file makes every answer `Unknown`. The file
//! block is read only with the source-file structure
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

mod file_bindings;
pub(crate) use file_bindings::{Descent, GoFileBindings};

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
    /// The file holds a parse error outside the declaration of the byte (every answer is
    /// refused: `boundary_cert`), or Go rejects its structure (`file_block_readable`).
    ImportParseError,
    /// No nearer declaration and no alias, but a default spec's path is not read (an
    /// escape): that spec may be the one whose package clause is the name.
    UnreadableImport,
    /// Two explicit aliases, or an alias beside a package-level declaration, share the name
    /// (invalid Go).
    Conflict,
    /// The file is not boundary-agreed: at a line break where Go inserts a semicolon,
    /// Tree-sitter ends no statement, spec, declaration, field or interface element
    /// (`boundary_cert`).
    LineBreak,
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

/// Which declaration `name` denotes at `byte` of the Go file `file`. A caller with many
/// queries on one file keeps one `GoFileBindings` (this is that type asked once).
pub(crate) fn binding_at(file: &ParsedFile, name: &str, byte: usize) -> GoBinding {
    let mut descent = Descent::new(file);
    GoFileBindings::new(file).binding(name, byte, descent.path(byte))
}

impl ParsedFile {
    /// Whether the write target at `span` is a name that its function declares, there or before.
    /// The text of a field, an element or a dereference is no name, and what cannot be read is
    /// not local.
    pub(crate) fn go_writes_local(&self, (start, end): (usize, usize)) -> bool {
        let root = self.tree.root_node();
        let Some(target) = root.descendant_for_byte_range(start, end) else {
            return false;
        };
        let list = target.parent().filter(|n| n.kind() == "expression_list");
        let declared = list.unwrap_or(target).parent();
        declared.is_some_and(|n| DECLARING_KINDS.contains(&n.kind()) || declares(n))
            || binding_at(self, self.node_text(&target), start).is_local()
    }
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

    /// The binding `scope` (a child of `parent`) contributes at the byte, if any. `scope`
    /// contains the byte; `declaring` holds, for a block or clause, the statements directly
    /// in it that declare the name.
    fn scope(
        &self,
        scope: Node<'_>,
        parent: Node<'_>,
        declaring: &[Node<'_>],
    ) -> Option<GoBinding> {
        match scope.kind() {
            "block" => self.block(declaring, self.signature(scope, parent)),
            "expression_case" | "default_case" | "type_case" | "communication_case" => {
                self.block(declaring, self.clause(scope, parent))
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

    /// The name's declaring statements of a block or clause before the byte, in order.
    /// `current` is what the scope declares implicitly (parameters for a body, the clause
    /// name for a case).
    fn block(&self, declaring: &[Node<'_>], mut current: Option<GoBinding>) -> Option<GoBinding> {
        for &statement in declaring {
            if statement.start_byte() >= self.byte {
                break;
            }
            let declared = match statement.kind() {
                "short_var_declaration" => {
                    // A name already declared in this block is reused, not declared.
                    if current.is_some() || statement.end_byte() > self.byte {
                        None
                    } else {
                        self.short_var_name(statement)
                            .map(|n| bound(GoBindingKind::ShortVar, n))
                    }
                }
                "var_declaration" => self.specs(statement, "var_spec", GoBindingKind::Var),
                "const_declaration" => self.specs(statement, "const_spec", GoBindingKind::Const),
                "type_declaration" => self.local_type(statement),
                _ => None,
            };
            if declared.is_some() {
                current = declared;
            }
        }
        current
    }

    /// Parameters, results and receiver of the function `owner` whose body is `block`.
    fn signature(&self, block: Node<'_>, owner: Node<'_>) -> Option<GoBinding> {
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
    fn clause(&self, clause: Node<'_>, parent: Node<'_>) -> Option<GoBinding> {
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
                let switch = Some(parent).filter(|p| p.kind() == "type_switch_statement")?;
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

fn line_break() -> GoBinding {
    unbound(GoBindingKind::Unknown(GoUnknownReason::LineBreak))
}

/// Node kinds of a binder in an expression list: an identifier, or one of the predeclared
/// names Tree-sitter gives a node kind of its own (Go lets a local shadow them).
const BINDER_KINDS: [&str; 5] = ["identifier", "nil", "true", "false", "iota"];

/// Nodes that declare the names they hold as direct children.
const DECLARING_KINDS: [&str; 3] = [
    "var_spec",
    "parameter_declaration",
    "variadic_parameter_declaration",
];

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
