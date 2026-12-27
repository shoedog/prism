//! The value under a converted or spread Go argument (#1223): the variable or field path below
//! type conversions, `f(T(x))`, or before `...`, `f(a, xs...)`, with or without conversions.
//!
//! `T(x)` and a call of a function `T` are the same syntax, so each `T` needs a proof that it is
//! a type in every build, and a second one that the conversion keeps the value: no array at the
//! end of its declarations. A call whose receiver may be a type (`T.m(t, x)`) writes its
//! arguments one slot late and gives nothing at all. Whatever is not proved is refused.
//!
//! Step 5b reads each file once. Crossing evidence uses a retained later read's stored slot;
//! otherwise it asks this reader for the slot of the value.

use super::walk_proofs::syntax;
use crate::ast::go::qualifier_scope::{Descent, GoBindingKind, GoFileBindings, GoTopKind};
use crate::ast::ParsedFile;
use crate::call_graph::go::import_index::{base_of, go_reads, GoInventoryFile, GoMemberKind};
use crate::call_graph::CallGraph;
use crate::resolution::go::build_profile::package_clause;
use crate::resolution::go::type_name::GoTypePackage;
use crate::resolution::{dir_of, GoOwnerIdentity};
use crate::type_providers::go::type_alias::predeclared;
use std::borrow::Cow;
use std::collections::BTreeMap;
use tree_sitter::Node;

type Span = (usize, usize);

/// The bytes of the variable or field path below an argument's conversions and `...`.
#[derive(Clone, Copy)]
pub(super) struct Value {
    pub(super) span: Span,
    pub(super) spread: bool,
}

/// The proved values of the whole build, by file and argument.
#[derive(Default)]
pub(super) struct Values<'a> {
    by_argument: BTreeMap<(&'a str, Span), Value>,
}

impl<'a> Values<'a> {
    pub(super) fn get(&self, file: &str, argument: Span) -> Option<Value> {
        self.by_argument.get(&(file, argument)).copied()
    }

    pub(super) fn read_call(
        &mut self,
        reader: &mut Reader<'a, '_, '_>,
        call: Node<'a>,
        arguments: &[Node<'a>],
    ) {
        for (slot, value) in reader.values(call, arguments) {
            let argument = syntax::span(arguments[slot]);
            self.by_argument.insert((reader.path, argument), value);
        }
    }
}

/// The slot of the argument of `call` whose proved value is the bytes `actual`, and whether that
/// argument is a spread: the proof of the edge, asked again for the evidence of a crossing.
pub(super) fn proved_slot<'a>(
    cg: &CallGraph,
    files: &dyn Fn(&str) -> Option<&'a ParsedFile>,
    path: &'a str,
    file: &'a ParsedFile,
    call: Node<'a>,
    actual: Span,
) -> Option<(usize, bool)> {
    let mut types = Types::new(cg, files);
    let found = Reader::new(&mut types, path, file).values(call, &syntax::args(call));
    found
        .into_iter()
        .find(|(_, value)| value.span == actual)
        .map(|(slot, value)| (slot, value.spread))
}

fn owner(dir: &str, clause: &str, name: &str) -> GoOwnerIdentity {
    GoOwnerIdentity {
        package_dir: dir.to_string(),
        package_clause: clause.to_string(),
        name: name.to_string(),
    }
}

fn in_dir(dir: &str, base: &str) -> String {
    match dir {
        "" => base.to_string(),
        dir => format!("{dir}/{base}"),
    }
}

fn only_child(node: Node<'_>) -> Option<Node<'_>> {
    match syntax::children(node)[..] {
        [child] => Some(child),
        _ => None,
    }
}

fn unparenthesized(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(
        node.kind(),
        "parenthesized_expression" | "parenthesized_type"
    ) {
        node = only_child(node)?;
    }
    Some(node)
}

/// The operand of `*x` or `&x`.
fn below<'a>(node: Node<'a>, operators: &[&str]) -> Option<Node<'a>> {
    let operator = node.child_by_field_name("operator")?;
    let found = node.kind() == "unary_expression" && operators.contains(&operator.kind());
    found.then(|| node.child_by_field_name("operand")).flatten()
}

/// One layer `T(..)` around a value: the written `T` and what it is applied to. `None`: the node
/// is no such layer.
fn layer(node: Node<'_>) -> Option<(Node<'_>, Node<'_>)> {
    match node.kind() {
        "type_conversion_expression" => {
            let written = node.child_by_field_name("type")?;
            // Without parentheses `*[]T(x)` is a dereference and `<-chan T(c)` a receive of
            // what the conversion gives.
            let applied_after = written.kind() == "pointer_type"
                || written.kind() == "channel_type"
                    && written.child(0).is_some_and(|first| first.kind() == "<-");
            (!applied_after).then_some((written, node.child_by_field_name("operand")?))
        }
        // `f[int](x)` is generic: not read.
        "call_expression" if node.child_by_field_name("type_arguments").is_none() => {
            let inner = only_child(node.child_by_field_name("arguments")?)?;
            let written = node.child_by_field_name("function")?;
            (inner.kind() != "variadic_argument").then_some((written, inner))
        }
        _ => None,
    }
}

/// What a type written out does with the value converted to it: `None` for a name.
fn written_shape(kind: &str, whole: bool) -> Option<Proof> {
    match kind {
        "slice_type" | "map_type" | "channel_type" | "function_type" | "struct_type"
        | "interface_type" => Some(Ok(())),
        // A conversion to an array copies; a pointer to one keeps the value.
        "array_type" | "implicit_length_array_type" => Some((!whole).then_some(()).ok_or(Refused)),
        "generic_type" | "type_instantiation_expression" | "index_expression" => Some(Err(Refused)),
        _ => None,
    }
}

#[derive(Clone, Copy)]
pub(super) struct Refused;

type Proof = Result<(), Refused>;

fn proved(holds: bool) -> Proof {
    holds.then_some(()).ok_or(Refused)
}

/// The declared types of the build, each proved once.
pub(super) struct Types<'a, 'g> {
    cg: &'g CallGraph,
    files: &'g dyn Fn(&str) -> Option<&'a ParsedFile>,
    /// Whether the shape at the end of a type's declarations keeps the value.
    shapes: BTreeMap<GoOwnerIdentity, Proof>,
    /// Per package and predeclared name: no file of the package declares it.
    unhidden: BTreeMap<GoOwnerIdentity, bool>,
}

impl<'a, 'g> Types<'a, 'g> {
    pub(super) fn new(
        cg: &'g CallGraph,
        files: &'g dyn Fn(&str) -> Option<&'a ParsedFile>,
    ) -> Self {
        Self {
            cg,
            files,
            shapes: BTreeMap::new(),
            unhidden: BTreeMap::new(),
        }
    }

    /// The file of the sole type declaration, or whether the name has none.
    fn type_file(&self, named: &GoOwnerIdentity) -> Result<Option<Cow<'g, str>>, Refused> {
        let Some(entry) = self.cg.go_declaration_kind_index.get(named) else {
            return Ok(None);
        };
        let indexed = entry.declaring_file.as_deref();
        if let Some(file) = indexed.filter(|file| go_reads(base_of(file))) {
            return Ok(Some(Cow::Borrowed(file)));
        }
        // The shared index counts Go-ignored files. Recount only a name one of them declares.
        let dir = &named.package_dir;
        let clause = &named.package_clause;
        let count = |file: &GoInventoryFile| {
            file.members
                .iter()
                .filter(|member| member.name == named.name && member.kind == GoMemberKind::Type)
                .count()
        };
        let ignored = self
            .cg
            .go_import_facts
            .index
            .dirs
            .get(dir)
            .is_some_and(|facts| {
                facts.files.iter().any(|file| {
                    !go_reads(&file.base)
                        && file.clause.as_deref() == Some(clause)
                        && count(file) > 0
                })
            });
        proved((indexed.is_some() || ignored) && self.directory_complete(dir))?;
        let mut declared = None;
        for file in self.package_files(dir, clause) {
            proved(!file.parse_error)?;
            let declarations = count(file);
            if declarations > 0 {
                proved(declarations == 1 && declared.is_none())?;
                declared = Some(Cow::Owned(in_dir(dir, &file.base)));
            }
        }
        Ok(declared)
    }

    /// `name` without a qualifier, as `writer` means it. `whole`: the value itself is converted,
    /// not a pointer to it, so the shape of the type counts.
    fn plain(&mut self, writer: &str, clause: &str, name: &str, whole: bool) -> Proof {
        let named = owner(dir_of(writer), clause, name);
        if let Some(file) = self.type_file(&named)? {
            return self.declared(&named, &file, writer, whole);
        }
        proved(predeclared(name).is_some() && self.unhidden(named))
    }

    /// `q.name`, `q` being an import of `writer`.
    fn qualified(&mut self, writer: &str, qualifier: &str, name: &str, whole: bool) -> Proof {
        match self.cg.go_type_names().package_of(writer, qualifier) {
            GoTypePackage::Package { dir, clause } => {
                let named = owner(&dir, &clause, name);
                let file = self.type_file(&named)?.ok_or(Refused)?;
                self.declared(&named, &file, writer, whole)
            }
            _ => Err(Refused),
        }
    }

    fn declared(
        &mut self,
        named: &GoOwnerIdentity,
        file: &str,
        writer: &str,
        whole: bool,
    ) -> Proof {
        proved(self.cg.go_declaration_in_every_build(file, writer))?;
        if !whole {
            return Ok(());
        }
        if let Some(&known) = self.shapes.get(named) {
            return known;
        }
        // A cycle meets this entry.
        self.shapes.insert(named.clone(), Err(Refused));
        let shape = self.right_side(named, file);
        self.shapes.insert(named.clone(), shape);
        shape
    }

    /// The shape on the right side of `type T ..` or `type T = ..`, followed to its end.
    fn right_side(&mut self, named: &GoOwnerIdentity, path: &str) -> Proof {
        let file = (self.files)(path).ok_or(Refused)?;
        let spec = syntax::children(file.tree.root_node())
            .into_iter()
            .filter(|node| node.kind() == "type_declaration")
            .flat_map(syntax::children)
            .find(|spec| {
                spec.child_by_field_name("name")
                    .is_some_and(|name| file.node_text(&name) == named.name)
            })
            .filter(|spec| {
                !spec.has_error() && spec.child_by_field_name("type_parameters").is_none()
            })
            .ok_or(Refused)?;
        let right = spec
            .child_by_field_name("type")
            .and_then(unparenthesized)
            .ok_or(Refused)?;
        // Here a pointer is a type, whatever it points to.
        if right.kind() == "pointer_type" {
            return Ok(());
        }
        if let Some(shape) = written_shape(right.kind(), true) {
            return shape;
        }
        match right.kind() {
            "type_identifier" => {
                self.plain(path, &named.package_clause, file.node_text(&right), true)
            }
            "qualified_type" => {
                let package = right.child_by_field_name("package").ok_or(Refused)?;
                let name = right.child_by_field_name("name").ok_or(Refused)?;
                self.qualified(path, file.node_text(&package), file.node_text(&name), true)
            }
            _ => Err(Refused),
        }
    }

    /// The files of this package that Go reads, including files with an unknown clause.
    fn package_files<'s>(
        &'s self,
        dir: &str,
        clause: &'s str,
    ) -> impl Iterator<Item = &'g GoInventoryFile> + Clone + 's {
        self.cg
            .go_import_facts
            .index
            .dirs
            .get(dir)
            .into_iter()
            .flat_map(|facts| &facts.files)
            .filter(move |file| {
                go_reads(&file.base) && file.clause.as_deref().is_none_or(|found| found == clause)
            })
    }

    fn directory_complete(&self, dir: &str) -> bool {
        let index = &self.cg.go_import_facts.index;
        // A test file sees every loss of the directory, so ask as one.
        index.directory_is_read(dir)
            && index.lossy_paths == 0
            && !index.package_incomplete_for(&in_dir(dir, "x_test.go"))
    }

    /// Whether the whole package was read and no file of it, of any build and tests included,
    /// declares the predeclared name.
    fn unhidden(&mut self, named: GoOwnerIdentity) -> bool {
        if let Some(&known) = self.unhidden.get(&named) {
            return known;
        }
        let cg = self.cg;
        let (dir, name) = (named.package_dir.as_str(), named.name.as_str());
        let mut files = self.package_files(dir, &named.package_clause).peekable();
        let answer = self.directory_complete(dir)
            && files.peek().is_some()
            && files.all(|file| {
                let path = in_dir(dir, &file.base);
                let outside = file.outside.as_ref();
                let mut functions = cg.functions.get(name).into_iter().flatten();
                !file.parse_error
                    && !file.declares(name)
                    && !outside.is_some_and(|functions| functions.contains(name))
                    && !functions.any(|id| id.file == path && !cg.method_owners.contains_key(id))
            });
        drop(files);
        self.unhidden.insert(named, answer);
        answer
    }

    /// Whether the package declares `name` as a variable or constant, and never as a type.
    fn is_package_variable(&self, dir: &str, clause: &str, name: &str) -> bool {
        let files = self.package_files(dir, clause);
        if !self.directory_complete(dir) || files.clone().any(|file| file.parse_error) {
            return false;
        }
        let mut kinds = files
            .filter(|file| file.clause.as_deref() == Some(clause))
            .flat_map(|file| &file.members)
            .filter(|member| member.name == name)
            .map(|member| member.kind)
            .peekable();
        kinds.peek().is_some() && kinds.all(|kind| kind != GoMemberKind::Type)
    }
}

/// Reads one file.
pub(super) struct Reader<'a, 'g, 't> {
    types: &'t mut Types<'a, 'g>,
    path: &'a str,
    file: &'a ParsedFile,
    clause: Option<String>,
    descent: Descent<'a>,
    bindings: GoFileBindings<'a>,
}

impl<'a, 'g, 't> Reader<'a, 'g, 't> {
    pub(super) fn new(types: &'t mut Types<'a, 'g>, path: &'a str, file: &'a ParsedFile) -> Self {
        Self {
            types,
            path,
            file,
            clause: package_clause(file),
            descent: Descent::new(file),
            bindings: GoFileBindings::new(file),
        }
    }

    /// The converted and spread arguments of a call, by slot. The form of the call is proved
    /// before one of them is given away.
    fn values(&mut self, call: Node<'a>, arguments: &[Node<'a>]) -> Vec<(usize, Value)> {
        let mut values = Vec::new();
        for (slot, &argument) in arguments.iter().enumerate() {
            let spread = argument.kind() == "variadic_argument";
            let operand = match spread {
                // Go spreads the last argument only.
                true => only_child(argument).filter(|_| slot + 1 == arguments.len()),
                false => Some(argument),
            };
            if let Some(node) = operand.and_then(|operand| self.value(operand, spread)) {
                let span = syntax::span(node);
                values.push((slot, Value { span, spread }));
            }
        }
        if !values.is_empty() && !self.receiver_is_bound(call) {
            values.clear();
        }
        values
    }

    /// The variable or field path below the conversions of `operand`: below at least one, unless
    /// it is spread.
    fn value(&mut self, operand: Node<'a>, spread: bool) -> Option<Node<'a>> {
        let mut node = unparenthesized(operand)?;
        let mut written = Vec::new();
        while let Some((conversion, inner)) = layer(node) {
            written.push(conversion);
            node = unparenthesized(inner)?;
        }
        // The shape of the value first: most calls in an argument stop here.
        let path = (spread || !written.is_empty()) && self.is_path(node);
        (path
            && written
                .into_iter()
                .all(|written| self.is_type(written, true).is_ok()))
        .then_some(node)
    }

    /// What `name` is, asked at its own byte: a callee in parentheses has no stored fact.
    fn binding(&mut self, name: Node<'a>) -> GoBindingKind {
        let byte = name.start_byte();
        let path = self.descent.path(byte);
        self.bindings
            .binding(self.file.node_text(&name), byte, path)
            .kind
    }

    /// `T` of `T(x)`: a type in every build whose conversion keeps the value.
    fn is_type(&mut self, node: Node<'a>, whole: bool) -> Proof {
        let node = unparenthesized(node).ok_or(Refused)?;
        // A pointer keeps the value whatever it points to, but `(*f[i])(x)` is a call, so what
        // it points to still has to be a type.
        if let Some(inner) = below(node, &["*"]) {
            return self.is_type(inner, false);
        }
        if node.kind() == "pointer_type" {
            return self.is_type(only_child(node).ok_or(Refused)?, false);
        }
        if let Some(shape) = written_shape(node.kind(), whole) {
            return shape;
        }
        let field = |name| node.child_by_field_name(name);
        match node.kind() {
            "identifier" | "type_identifier" => {
                match self.binding(node) {
                    // Nothing in this file declares it. Go rejects a call of a package, so an
                    // import does not bind it either.
                    GoBindingKind::PackageLevel(GoTopKind::Type)
                    | GoBindingKind::Unresolved
                    | GoBindingKind::ImportDefault(_) => {}
                    _ => return Err(Refused),
                }
                let clause = self.clause.as_deref().ok_or(Refused)?;
                self.types
                    .plain(self.path, clause, self.file.node_text(&node), whole)
            }
            "selector_expression" | "qualified_type" => {
                let qualifier = field("operand").or_else(|| field("package"));
                let name = field("field").or_else(|| field("name"));
                self.imported_type(qualifier.ok_or(Refused)?, name.ok_or(Refused)?, whole)
            }
            _ => Err(Refused),
        }
    }

    fn imported_type(&mut self, qualifier: Node<'a>, name: Node<'a>, whole: bool) -> Proof {
        proved(matches!(
            qualifier.kind(),
            "identifier" | "package_identifier"
        ))?;
        proved(matches!(
            self.binding(qualifier),
            GoBindingKind::ImportAlias(_) | GoBindingKind::ImportDefault(_)
        ))?;
        let (qualifier, name) = (self.file.node_text(&qualifier), self.file.node_text(&name));
        self.types.qualified(self.path, qualifier, name, whole)
    }

    /// Whether `name`, before a dot, is an import; `None` when that is not known.
    fn is_import(&mut self, name: Node<'a>) -> Option<bool> {
        match self.binding(name) {
            GoBindingKind::ImportAlias(_) => Some(true),
            GoBindingKind::Unknown(_) => None,
            // A name of another file of the package, or an import.
            GoBindingKind::ImportDefault(_) | GoBindingKind::Unresolved => {
                let names = self.types.cg.go_type_names();
                match names.package_of(self.path, self.file.node_text(&name)) {
                    GoTypePackage::Refused => Some(false),
                    GoTypePackage::Unread => None,
                    _ => Some(true),
                }
            }
            _ => Some(false),
        }
    }

    /// A variable, or fields of one: not `pkg.Name` and not `T.method`.
    fn is_path(&mut self, node: Node<'a>) -> bool {
        match node.kind() {
            "identifier" => return true,
            "selector_expression" => {}
            _ => return false,
        }
        let mut base = node;
        loop {
            let operand = match base.kind() {
                "identifier" => return self.is_variable(base),
                "selector_expression"
                | "index_expression"
                | "slice_expression"
                | "type_assertion_expression" => base.child_by_field_name("operand"),
                _ => below(base, &["*", "&"]),
            };
            let Some(operand) = operand.and_then(unparenthesized) else {
                return false;
            };
            base = operand;
        }
    }

    /// Whether the written arguments start at the first slot: a plain function, a function of a
    /// package, or a method of a value. `T.m(..)`, `(*T).m(..)` and `pkg.T.m(..)` write the
    /// receiver first.
    fn receiver_is_bound(&mut self, call: Node<'a>) -> bool {
        let callee = call.child_by_field_name("function");
        let Some(mut callee) = callee.and_then(unparenthesized) else {
            return false;
        };
        // `T.m[int](t, x)`.
        if callee.kind() == "index_expression" {
            let operand = callee.child_by_field_name("operand");
            let Some(operand) = operand.and_then(unparenthesized) else {
                return false;
            };
            callee = operand;
        }
        if callee.kind() != "selector_expression" {
            return true;
        }
        let Some(operand) = callee.child_by_field_name("operand") else {
            return false;
        };
        if operand.kind() == "identifier" {
            match self.is_import(operand) {
                Some(true) => return true,
                Some(false) => {}
                None => return false,
            }
        }
        self.is_value(operand)
    }

    /// Whether the expression before `.m` is a value: proved, so a type or an unknown name is
    /// none.
    fn is_value(&mut self, node: Node<'a>) -> bool {
        let Some(node) = unparenthesized(node) else {
            return false;
        };
        if let Some(inner) = below(node, &["*", "&"]) {
            return self.is_value(inner);
        }
        match node.kind() {
            "identifier" => self.is_variable(node),
            "index_expression" => {
                let operand = node.child_by_field_name("operand");
                operand.is_some_and(|operand| self.is_value(operand))
            }
            "selector_expression" => self.is_field_value(node),
            "binary_expression"
            | "call_expression"
            | "type_assertion_expression"
            | "composite_literal"
            | "type_conversion_expression"
            | "slice_expression"
            | "unary_expression" => true,
            _ => false,
        }
    }

    /// `x.f` of a value `x`, or the variable `pkg.V`.
    fn is_field_value(&mut self, node: Node<'a>) -> bool {
        let operand = node.child_by_field_name("operand");
        let (Some(operand), Some(field)) = (operand, node.child_by_field_name("field")) else {
            return false;
        };
        if operand.kind() != "identifier" {
            return self.is_value(operand);
        }
        match self.is_import(operand) {
            Some(true) => {
                let names = self.types.cg.go_type_names();
                let package = names.package_of(self.path, self.file.node_text(&operand));
                let GoTypePackage::Package { dir, clause } = package else {
                    return false;
                };
                self.types
                    .is_package_variable(&dir, &clause, self.file.node_text(&field))
            }
            Some(false) => self.is_value(operand),
            None => false,
        }
    }

    /// Whether the name is a value here: a local or a package variable or constant, no type.
    fn is_variable(&mut self, name: Node<'a>) -> bool {
        match self.binding(name) {
            GoBindingKind::PackageLevel(kind) => kind != GoTopKind::Type,
            GoBindingKind::ImportDefault(_) | GoBindingKind::Unresolved => {
                let Some(clause) = self.clause.as_deref() else {
                    return false;
                };
                let name = self.file.node_text(&name);
                self.types
                    .is_package_variable(dir_of(self.path), clause, name)
            }
            GoBindingKind::ImportAlias(_)
            | GoBindingKind::LocalType
            | GoBindingKind::TypeParameter
            | GoBindingKind::Unknown(_) => false,
            _ => true,
        }
    }
}
