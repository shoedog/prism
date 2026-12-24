use super::MacroSafety;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use tree_sitter::Node;

pub(super) fn field<'a>(node: Node<'a>, name: &str) -> Option<Node<'a>> {
    node.child_by_field_name(name)
}

pub(super) fn children(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .collect::<Vec<_>>()
        .into_iter()
        .filter(|n| n.kind() != "comment")
}

pub(super) fn single_argument(node: Node<'_>) -> bool {
    let mut cursor = node.walk();
    let mut args = node
        .named_children(&mut cursor)
        .filter(|n| n.kind() != "comment");
    args.next().is_some() && args.next().is_none()
}

fn macro_tokens(text: &str) -> impl Iterator<Item = regex::Match<'_>> {
    static TOKENS: LazyLock<regex::Regex> = LazyLock::new(|| {
        // Once a comment or literal opens, consume it through its close or EOF.
        regex::Regex::new(
            r#"(?s)/\*.*?(?:\*/|\z)|//[^\r\n]*|\\\r?\n|(?:u8|[uUL])?(?:"(?:\\.|[^"\\])*(?:"|\\?\z)|'(?:\\.|[^'\\])*(?:'|\\?\z))|[\p{L}\p{N}_$]+|\+\+|--|<<|>>|==|!=|<=|>=|&&|\n|\S"#,
        ).unwrap()
    });
    TOKENS.find_iter(text).filter(|m| {
        let token = m.as_str();
        !matches!(token, "\\\n" | "\\\r\n") && !token.starts_with("/*") && !token.starts_with("//")
    })
}

pub(super) fn macro_definition<'a>(
    text: &'a str,
    mut used: impl FnMut(&'a str),
) -> Option<(&'a str, MacroSafety<'a>)> {
    let text = text.strip_prefix('#')?;
    let mut tokens = macro_tokens(text)
        .take_while(|m| m.as_str() != "\n")
        .peekable();
    if tokens.next()?.as_str() != "define" {
        return None;
    }
    let name = tokens.next()?;
    let function = tokens.peek().is_some_and(|m| {
        if m.as_str() != "(" {
            return false;
        }
        let mut gap = &text[name.end()..m.start()];
        while let Some(rest) = gap
            .strip_prefix("\\\n")
            .or_else(|| gap.strip_prefix("\\\r\n"))
        {
            gap = rest;
        }
        gap.is_empty()
    });
    if function {
        tokens.find(|m| m.as_str() == ")")?;
    }
    let (mut prior, mut read, mut sizeof, mut count) = ([""; 3], true, false, true);
    for token in tokens.map(|m| m.as_str()) {
        if identifier(token) {
            used(token);
        }
        read &= !matches!(token, "=" | "++" | "--" | "&")
            && !(token == "(" && prior[2] != "sizeof" && identifier(prior[2]));
        sizeof |= token == "sizeof";
        count &= !matches!(token, "{" | ";");
        if let (["(", name, ")"], "(") = (prior, token) {
            count &= !identifier(name) || cast_type_word(name);
        }
        prior = [prior[1], prior[2], token];
    }
    let alias = (!function && prior[1].is_empty() && identifier(prior[2])).then_some(prior[2]);
    let safe = (
        !function || read,
        function && read && count && sizeof,
        alias,
    );
    Some((name.as_str(), safe))
}

fn identifier(token: &str) -> bool {
    token.starts_with(|c: char| c.is_alphabetic() || c == '_' || c == '$')
}

fn cast_type_word(token: &str) -> bool {
    token.ends_with("_t")
        || matches!(
            token,
            "void"
                | "char"
                | "short"
                | "int"
                | "long"
                | "float"
                | "double"
                | "signed"
                | "unsigned"
                | "_Bool"
                | "bool"
                | "_Complex"
                | "_Imaginary"
                | "_Decimal32"
                | "_Decimal64"
                | "_Decimal128"
        )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Shape {
    Plain,
    Pointer,
    Array,
    Function,
}

pub(super) fn declarator(mut node: Node<'_>) -> Option<(Node<'_>, Shape, Shape)> {
    let (mut shape, mut outer) = (Shape::Plain, Shape::Plain);
    loop {
        let kind = match node.kind() {
            "identifier" | "field_identifier" | "type_identifier" | "primitive_type" => {
                return Some((node, shape, outer))
            }
            "array_declarator" => Shape::Array,
            "pointer_declarator" => Shape::Pointer,
            "function_declarator" => Shape::Function,
            _ => Shape::Plain,
        };
        if kind != Shape::Plain {
            (shape, outer) = (kind, shape);
        }
        node = if matches!(
            node.kind(),
            "parenthesized_declarator" | "attributed_declarator"
        ) {
            children(node).find(|n| n.kind() != "ms_call_modifier")?
        } else {
            field(node, "declarator")?
        };
    }
}

fn unparen(mut node: Node<'_>) -> Option<Node<'_>> {
    while node.kind() == "parenthesized_expression" {
        node = children(node).next()?;
    }
    Some(node)
}

pub(super) fn callee(node: Node<'_>) -> Option<(Node<'_>, Option<Node<'_>>)> {
    let mut node = unparen(node)?;
    if node.kind() == "pointer_expression" && field(node, "operator")?.kind() == "*" {
        node = unparen(field(node, "argument")?)?;
    }
    let mut selected = None;
    if node.kind() == "field_expression" && field(node, "operator")?.kind() == "." {
        selected = Some(field(node, "field")?);
        node = unparen(field(node, "argument")?)?;
    }
    if node.kind() != "subscript_expression" {
        return None;
    }
    let base = unparen(field(node, "argument")?)?;
    (base.kind() == "identifier").then_some((base, selected))
}

pub(super) enum SubscriptUse<'a> {
    Read,
    Write,
    Argument(Node<'a>),
    Pointee(Node<'a>),
}

pub(super) fn subscript_use<'a>(
    mut child: Node<'a>,
    mut parents: impl Iterator<Item = Node<'a>>,
) -> SubscriptUse<'a> {
    use SubscriptUse::*;
    let mut pointee = None;
    while let Some(parent) = parents.next() {
        let operator = field(parent, "operator").map(|op| op.kind());
        match parent.kind() {
            "parenthesized_expression" => {}
            "field_expression" | "pointer_expression" if matches!(operator, Some("->" | "*")) => {
                pointee = pointee.or_else(|| callee(child).and_then(|(_, field)| field));
            }
            "subscript_expression" | "field_expression"
                if field(parent, "argument") == Some(child) => {}
            "pointer_expression" if operator == Some("&") => break,
            "assignment_expression" if field(parent, "left") == Some(child) => break,
            "update_expression" | "gnu_asm_output_operand" => break,
            "argument_list" => return argument_callee(parents.next()).map_or(Read, Argument),
            _ => return Read,
        }
        child = parent;
    }
    pointee.map_or(Write, Pointee)
}

pub(super) fn argument_callee(call: Option<Node<'_>>) -> Option<Node<'_>> {
    call.and_then(|node| field(node, "function"))
        .filter(|node| node.kind() == "identifier")
}

type Typed<'a> = (Node<'a>, Shape, Shape);
type Slot<'a> = (&'a str, Storage);
#[derive(Default)]
pub(super) struct Layout<'a> {
    slots: Vec<Slot<'a>>,
    fields: HashMap<&'a str, Storage>,
}

#[derive(Clone, Copy)]
enum Storage {
    Scalar,
    Pointer,
    CharArray,
    Aggregate,
    Unknown,
}

#[derive(Default)]
pub(super) struct Types<'a> {
    aliases: HashMap<&'a str, Option<Typed<'a>>>,
    structs: HashMap<&'a str, Option<Node<'a>>>,
}

impl<'a> Types<'a> {
    pub(super) fn define_alias(&mut self, name: &'a str, ty: Option<Typed<'a>>) {
        self.aliases
            .entry(name)
            .and_modify(|prior| *prior = None)
            .or_insert(ty);
    }

    pub(super) fn define_struct(&mut self, source: &'a str, node: Node<'a>, usable: bool) {
        if let Some(name) = field(node, "name") {
            self.structs
                .entry(&source[name.byte_range()])
                .and_modify(|prior| *prior = None)
                .or_insert(usable.then_some(node));
        }
    }

    pub(super) fn has_alias(&self, name: &str) -> bool {
        self.aliases.get(name).is_some_and(Option::is_some)
    }

    fn unalias(
        &self,
        source: &str,
        mut ty: Typed<'a>,
        is_macro: impl Fn(&str) -> bool,
    ) -> Option<Typed<'a>> {
        let mut seen = HashSet::new();
        // Tree-sitter also labels standard typedef spellings as primitive types.
        while matches!(ty.0.kind(), "type_identifier" | "primitive_type")
            && ty.2 == Shape::Plain
            && matches!(ty.1, Shape::Plain | Shape::Array)
        {
            let name = &source[ty.0.byte_range()];
            if is_macro(name) || !seen.insert(name) {
                return None;
            }
            let Some(&alias) = self.aliases.get(name) else {
                break;
            };
            let Some((base, shape, outer)) = alias else {
                return (ty.0.kind() == "type_identifier").then_some(ty);
            };
            ty = if ty.1 == Shape::Array {
                (base, Shape::Array, shape)
            } else {
                (base, shape, outer)
            };
        }
        Some(ty)
    }

    pub(super) fn record(
        &self,
        source: &str,
        base: Node<'a>,
        shape: Shape,
        is_macro: impl Fn(&str) -> bool,
    ) -> Result<Option<Node<'a>>, ()> {
        let (base, shape, _) = self
            .unalias(source, (base, shape, Shape::Plain), &is_macro)
            .ok_or(())?;
        if shape != Shape::Plain || base.kind() != "struct_specifier" {
            return Ok(None);
        }
        let Some(tag) = field(base, "name") else {
            return Ok(field(base, "body").map(|_| base));
        };
        let name = &source[tag.byte_range()];
        if is_macro(name) {
            return Err(());
        }
        Ok(self.structs.get(name).copied().flatten())
    }

    pub(super) fn layout(
        &self,
        source: &'a str,
        record: Node<'a>,
        is_macro: impl Fn(&str) -> bool,
    ) -> Option<Layout<'a>> {
        let body = field(record, "body").filter(|_| !record.has_error())?;
        let mut layout = Layout::default();
        for member in children(body) {
            if member.kind() != "field_declaration" {
                return None;
            }
            let base = field(member, "type")?;
            let mut cursor = member.walk();
            let mut decls = member.children_by_field_name("declarator", &mut cursor);
            let first = decls.next()?;
            for decl in std::iter::once(first).chain(decls) {
                let (id, shape, outer) = declarator(decl)?;
                let (base, shape, outer) = self.unalias(source, (base, shape, outer), &is_macro)?;
                let name = &source[id.byte_range()];
                if is_macro(name) {
                    return None;
                }
                let element = field(base, "type").unwrap_or(base);
                let storage = match (shape, base.kind()) {
                    (Shape::Pointer, _) => Storage::Pointer,
                    (
                        Shape::Plain,
                        "primitive_type" | "sized_type_specifier" | "enum_specifier",
                    ) => Storage::Scalar,
                    (_, "union_specifier") | (Shape::Function, _) => return None,
                    (Shape::Array, _)
                        if outer == Shape::Plain && &source[element.byte_range()] == "char" =>
                    {
                        Storage::CharArray
                    }
                    (Shape::Array, _) | (Shape::Plain, "struct_specifier") => Storage::Aggregate,
                    _ => Storage::Unknown,
                };
                if layout.fields.insert(name, storage).is_some() {
                    return None;
                }
                layout.slots.push((name, storage));
            }
        }
        Some(layout)
    }
}

impl Layout<'_> {
    pub(super) fn is_pointer(&self, name: &str) -> bool {
        matches!(self.fields.get(name), Some(Storage::Pointer))
    }
}

#[derive(Default)]
pub(super) struct Targets<'a>(HashMap<Option<&'a str>, Vec<&'a str>>);

impl<'a> Targets<'a> {
    pub(super) fn get(&self, selection: Option<&'a str>) -> impl Iterator<Item = &'a str> + '_ {
        self.0.get(&selection).into_iter().flatten().copied()
    }

    pub(super) fn read(
        source: &'a str,
        list: Node<'a>,
        layout: Option<&Layout<'a>>,
        called: &HashSet<Option<&'a str>>,
        known: impl Fn(&str) -> bool,
        is_typedef: impl Fn(&str) -> bool,
    ) -> Option<Self> {
        if list.kind() != "initializer_list" || list.has_error() {
            return None;
        }
        let mut work = vec![list];
        while let Some(node) = work.pop() {
            if node.kind().starts_with("preproc_") {
                return None;
            }
            work.extend(children(node));
        }

        let (mut indexed, mut characters) = (None, None);
        let mut indices = HashSet::new();
        let mut targets = Self::default();
        let mut seen = HashSet::new();
        let mut add = |field, value, scalar: bool| {
            if !called.contains(&field) {
                return Some(());
            }
            let Some(name) = scalar
                .then(|| function_value(source, value, &is_typedef))
                .flatten()
                .filter(|name| known(name))
            else {
                return empty_value(source, value).then_some(());
            };
            if seen.insert((field, name)) {
                targets.0.entry(field).or_default().push(name);
            }
            Some(())
        };
        for entry in children(list) {
            let (_, value) = slot(entry, &mut indexed, "subscript_designator", |index| {
                let key = &source[index.byte_range()];
                let decimal =
                    key == "0" || !key.starts_with('0') && key.bytes().all(|b| b.is_ascii_digit());
                let character = index.kind() == "char_literal"
                    && matches!(key.as_bytes(), [b'\'', b' '..=b'~', b'\''])
                    && !matches!(key.as_bytes()[1], b'\\' | b'\'');
                ((character
                    || index.kind() == "identifier"
                    || index.kind() == "number_literal" && decimal)
                    && *characters.get_or_insert(character) == character
                    && indices.insert(key))
                .then_some(())
            })?;
            match layout {
                None if value.kind() != "initializer_list" => add(None, value, true)?,
                Some(layout) if value.kind() == "initializer_list" => {
                    let mut entries = children(value);
                    if entries
                        .next()
                        .is_some_and(|entry| empty_value(source, entry))
                        && entries.next().is_none()
                    {
                        continue;
                    }
                    let mut fields = HashSet::new();
                    let mut designated = None;
                    for (i, entry) in children(value).enumerate() {
                        let (selected, value) =
                            slot(entry, &mut designated, "field_designator", |id| {
                                let name = &source[id.byte_range()];
                                fields
                                    .insert(name)
                                    .then_some((name, *layout.fields.get(name)?))
                            })?;
                        let (name, storage) = selected.or_else(|| layout.slots.get(i).copied())?;
                        let scalar = match (selected.is_some(), storage, value.kind()) {
                            (true, _, _) | (_, Storage::Scalar | Storage::Pointer, _) => true,
                            (_, Storage::Unknown, _) => return None,
                            (_, Storage::CharArray, "string_literal" | "concatenated_string")
                            | (_, _, "initializer_list") => false,
                            _ => return None,
                        };
                        let value = if matches!(storage, Storage::Scalar | Storage::Pointer)
                            && value.kind() == "initializer_list"
                        {
                            let mut entries = children(value);
                            entries
                                .next()
                                .filter(|_| entries.next().is_none())
                                .unwrap_or(value)
                        } else {
                            value
                        };
                        add(Some(name), value, scalar)?;
                    }
                }
                _ => return None,
            }
        }
        Some(targets)
    }
}

fn slot<'a, T>(
    entry: Node<'a>,
    mode: &mut Option<bool>,
    kind: &str,
    key: impl FnOnce(Node<'a>) -> Option<T>,
) -> Option<(Option<T>, Node<'a>)> {
    let pair = entry.kind() == "initializer_pair";
    if *mode.get_or_insert(pair) != pair {
        return None;
    }
    if !pair {
        return Some((None, entry));
    }
    let mut cursor = entry.walk();
    let mut designators = entry.children_by_field_name("designator", &mut cursor);
    let designator = designators.next()?;
    if designator.kind() != kind || designators.next().is_some() {
        return None;
    }
    Some((
        Some(key(children(designator).next()?)?),
        field(entry, "value")?,
    ))
}

fn empty_value(source: &str, mut node: Node<'_>) -> bool {
    static INTEGER_ZERO: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"\A(?:0[xX])?0+(?:[uU](?:ll|LL|[lL])?|(?:ll|LL|[lL])[uU]?)?\z").unwrap()
    });
    while let Some(value) = unparen(node) {
        node = match value.kind() {
            "identifier" | "null" => return &source[value.byte_range()] == "NULL",
            "number_literal" => {
                return INTEGER_ZERO.is_match(&source[value.byte_range()]);
            }
            "cast_expression" => {
                let Some(inner) = field(value, "value") else {
                    return false;
                };
                inner
            }
            "initializer_list" => {
                let mut entries = children(value);
                let Some(inner) = entries.next() else {
                    return true;
                };
                if entries.next().is_some() {
                    return false;
                }
                inner
            }
            _ => return false,
        };
    }
    false
}

fn function_value<'a>(
    source: &'a str,
    mut node: Node<'a>,
    is_typedef: &impl Fn(&str) -> bool,
) -> Option<&'a str> {
    loop {
        node = unparen(node)?;
        node = match node.kind() {
            "identifier" => return Some(&source[node.byte_range()]),
            "cast_expression" => field(node, "value")?,
            // The C grammar sometimes reads a typedef cast as a call or a binary `&`.
            "call_expression" | "binary_expression" => {
                let (ty, value) = if node.kind() == "call_expression" {
                    let args = field(node, "arguments")?;
                    if !single_argument(args) {
                        return None;
                    }
                    (field(node, "function")?, children(args).next()?)
                } else if field(node, "operator")?.kind() == "&" {
                    (field(node, "left")?, field(node, "right")?)
                } else {
                    return None;
                };
                let id = unparen(ty)?;
                if ty == id || id.kind() != "identifier" || !is_typedef(&source[id.byte_range()]) {
                    return None;
                }
                value
            }
            "pointer_expression" if field(node, "operator")?.kind() == "&" => {
                field(node, "argument")?
            }
            _ => return None,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pr1178_unterminated_macro_tokens_consume_the_suffix() {
        let mut wrong = Vec::new();
        for (row, tail) in [
            ("comment", "/* ".repeat(8_000)),
            ("string", format!("\"{}\\", "name ".repeat(4_800))),
            ("character", format!("'{}", "name ".repeat(4_800))),
        ] {
            let source = format!("define M {tail}");
            let got = macro_tokens(&source).count();
            let want = if row == "comment" { 2 } else { 3 };
            if got != want {
                wrong.push(format!("{row} token count: want {want}, got {got}"));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
