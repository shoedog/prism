//! The type of a variable or constant of a package (#1257): `q.Default.Run()`, `q.Default.f.Run()`,
//! `client.Run()` after `var client = q.New()`.
//!
//! The type is the one that the declaration writes, or the static type of its value, read in the
//! file of the declaration by the same reader that asks for it. An assignment elsewhere changes
//! the value and not the type. The caller has to see one declaration of the name, in a file that
//! every build of the caller compiles: Go allows no second one beside it. The package is read
//! completely. Every name that the value goes through counts as one origin, so that a cycle ends.
//! No file of the caller's module may import another module of the repository: of that one the
//! index knows a directory with its path, and Go may take another copy (`replace`, `vendor`,
//! `go.work`). So every declaration on the way, and the method of a concrete type, is of the
//! caller's own module; an interface has the implementers of the whole repository, as elsewhere.

use super::binding_memo::NameMemo;
use super::collection_receiver::list_items;
use super::element_value::{Reader, Value};
use super::field_local::is_named_literal;
use super::import_index::dir_of;
use super::method_result_receiver::{complete_package, files_cover_caller, import_may_bind};
use super::receiver_index::GoReceiverCtx;
use super::receiver_results::{name_position, written_result};
use crate::ast::go::qualifier_scope::{GoBinding, GoBindingKind, GoTopKind};
use crate::ast::ParsedFile;
use crate::resolution::go::owner_partition::{exact_declaration_visibility, GoOwnerReferenceMode};
use crate::resolution::GoOwnerIdentity;
use tree_sitter::Node;

impl<'r, 'f> Reader<'r, 'f> {
    /// The package variable or constant `name` of the caller's own package, which `binding`
    /// says is no local.
    pub(super) fn own_package_value(&mut self, name: &str, binding: GoBinding) -> Option<Value> {
        let file = self.ctx.caller_file;
        (!import_may_bind(self.facts, file, name)).then_some(())?;
        match binding.kind {
            GoBindingKind::PackageLevel(GoTopKind::Var | GoTopKind::Const) => {
                let (file, _) = self.facts.files.get_key_value(file)?;
                complete_package(self.facts, file).then_some(())?;
                self.declared_value(file, name)
            }
            GoBindingKind::Unresolved | GoBindingKind::ImportDefault(_) => {
                let owner = GoOwnerIdentity {
                    package_dir: dir_of(file).to_owned(),
                    package_clause: self.facts.names.profiles.get(file)?.package_clause.clone(),
                    name: name.to_owned(),
                };
                self.package_value(&owner, GoOwnerReferenceMode::Bare)
            }
            _ => None,
        }
    }

    /// The package variable or constant that `q.name` means where `q` is an import.
    pub(super) fn imported(&self, q: Node<'_>, name: Node<'_>) -> Option<GoOwnerIdentity> {
        matches!(
            self.ctx.binding_of(q).kind,
            GoBindingKind::ImportAlias(_) | GoBindingKind::ImportDefault(_)
        )
        .then_some(())?;
        let parsed = self.ctx.parsed;
        let text = format!("{}.{}", parsed.node_text(&q), parsed.node_text(&name));
        self.facts.names.owner(&text, self.ctx.caller_file)?
    }

    /// The variable or constant `owner` of a package, by its one declaration.
    pub(super) fn package_value(
        &mut self,
        owner: &GoOwnerIdentity,
        mode: GoOwnerReferenceMode,
    ) -> Option<Value> {
        let (facts, caller) = (self.facts, self.ctx.caller_file);
        let names = facts.names;
        let directory = names.import_facts.index.dirs.get(&owner.package_dir)?;
        let mut seen = directory
            .files
            .iter()
            .filter(|file| file.clause.as_ref() == Some(&owner.package_clause))
            .filter(|file| file.declares(&owner.name))
            .map(|file| match owner.package_dir.as_str() {
                "" => file.base.clone(),
                dir => format!("{dir}/{}", file.base),
            })
            .filter(|file| {
                exact_declaration_visibility(owner, caller, mode, file, names.profiles).0
            });
        let file = seen.next()?;
        seen.next().is_none().then_some(())?;
        (complete_package(facts, &file) && files_cover_caller(facts, caller, &file))
            .then_some(())?;
        let (file, _) = facts.files.get_key_value(&file)?;
        self.declared_value(file, &owner.name)
    }

    /// The value of the variable or constant `name` that `file` declares, read there.
    fn declared_value(&mut self, file: &'f str, name: &str) -> Option<Value> {
        self.var_local.then_some(())?;
        self.left = self.left.checked_sub(1)?;
        let parsed = self.facts.files.get(file)?;
        let (names, root) = (NameMemo::new(parsed), parsed.tree.root_node());
        let declared = package_name(parsed, name)?;
        let ctx = GoReceiverCtx {
            parsed,
            fn_node: root,
            qualifier: name,
            receiver_expr: declared,
            call_line: declared.start_position().row + 1,
            call_start_byte: declared.start_byte(),
            call_end_byte: declared.end_byte(),
            recv_var: None,
            file_imports: None,
            caller_file: file,
            names: Some(&names),
        };
        let mut reader = Reader {
            ctx: &ctx,
            whole: true,
            ..*self
        };
        let spec = declared.parent()?;
        let value = match spec.child_by_field_name("type") {
            Some(ty) => reader.type_in_file(ty),
            None if spec.kind() == "const_spec" => reader.constant(spec, declared),
            None => reader.initializer(declared.start_byte()),
        };
        self.left = reader.left;
        self.whole = reader.whole;
        self.beyond_fields = true;
        self.package_variable = true;
        self.given |= reader.given;
        self.function_value |= reader.function_value;
        self.generic |= reader.generic;
        value
    }

    /// The type of the constant `name` of a `spec` that writes none: that of its value, or, for a
    /// spec of names alone, that of the spec before it, which Go repeats there.
    fn constant(&mut self, spec: Node<'r>, name: Node<'r>) -> Option<Value> {
        let mut names = spec.walk();
        let names = spec.children_by_field_name("name", &mut names);
        let (position, _) = name_position(names.filter(Node::is_named), name)?;
        let mut giving = spec;
        while giving.child_by_field_name("value").is_none() {
            giving = giving.prev_named_sibling()?;
        }
        match giving.child_by_field_name("type") {
            Some(ty) => self.type_in_file(ty),
            None => {
                let values = list_items(giving.child_by_field_name("value")?);
                self.package_expression(*values.get(position)?)
            }
        }
    }

    /// Whether the reader stands in the value of a package variable, outside every function.
    pub(super) fn at_package_level(&self) -> bool {
        self.ctx.fn_node.kind() == "source_file"
    }

    /// The type `ty` that stands at the top of the file.
    fn type_in_file(&mut self, ty: Node<'_>) -> Option<Value> {
        let text = self.ctx.parsed.node_text(&ty).replacen("[...]", "[]", 1);
        self.written_in_whole_package(text.trim(), self.ctx.caller_file, None)
    }

    /// The static type of the one value of a package variable.
    pub(super) fn package_expression(&mut self, value: Node<'r>) -> Option<Value> {
        let literal = match value.child_by_field_name("operand") {
            Some(operand) if is_named_literal(value) => operand,
            _ => value,
        };
        match literal.kind() {
            "composite_literal" => self.type_in_file(literal.child_by_field_name("type")?),
            "call_expression" => {
                let callee = value.child_by_field_name("function")?;
                if let Some(made) = self.builtin_make(value) {
                    return Some(made);
                }
                if callee.kind() == "func_literal" {
                    return self.type_in_file(written_result(callee, (0, 1))?);
                }
                if self.ctx.parsed.node_text(&callee) == "new" && self.is_builtin(callee) {
                    let given = list_items(value.child_by_field_name("arguments")?);
                    return self.type_in_file(*given.first()?);
                }
                // A conversion: the name is one of a type.
                self.type_in_file(callee)
                    .or_else(|| self.result(value, (0, 1)))
            }
            "type_assertion_expression" => self.type_in_file(value.child_by_field_name("type")?),
            _ => self.path(value, None),
        }
    }
}

/// The name node of the package variable or constant `name` that the file declares.
fn package_name<'t>(parsed: &'t ParsedFile, name: &str) -> Option<Node<'t>> {
    let root = parsed.tree.root_node();
    let mut cursor = root.walk();
    let mut left: Vec<_> = root
        .named_children(&mut cursor)
        .filter(|node| matches!(node.kind(), "var_declaration" | "const_declaration"))
        .collect();
    while let Some(node) = left.pop() {
        let mut cursor = node.walk();
        match node.kind() {
            "var_spec" | "const_spec" => {
                let mut names = node.children_by_field_name("name", &mut cursor);
                if let Some(found) = names.find(|found| parsed.node_text(found) == name) {
                    return Some(found);
                }
            }
            "var_declaration" | "const_declaration" | "var_spec_list" => {
                left.extend(node.named_children(&mut cursor));
            }
            _ => {}
        }
    }
    None
}
