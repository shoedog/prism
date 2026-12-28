//! Go function values that are handed on: the places in the syntax where a name may be a function.
//!
//! Whether the name is one, and of which package, needs the whole program: see
//! `call_graph/go/registrations.rs`.

use crate::ast::ParsedFile;
use tree_sitter::Node;

/// The place that a name is handed to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoRegistrationForm {
    /// A value with an identifier key in a composite literal.
    LiteralKey {
        name: String,
        owner: GoLiteralOwner,
        /// The written type, when both key and value are bare identifiers.
        written_type: Option<String>,
    },
    /// `x.Run = helper`. The assignment's place says which `x` it is.
    FieldAssignment {
        operand_name: String,
        field_name: String,
        assign_line: usize,
        assign_start_byte: usize,
    },
    /// A bare identifier passed directly to a call.
    BareArgument,
    /// Other places without a field name, such as `use((helper))` or `var run = helper`.
    Unnamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoLiteralOwner {
    Named(String),
    InlineStruct,
    Other,
}

/// A name in a place that hands a value on, not resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoRegistrationCandidate {
    pub form: GoRegistrationForm,
    /// The qualifier of `pkg.Helper`.
    pub package: Option<String>,
    pub value_name: String,
    /// The 1-based line and the bytes of the value.
    pub line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// The expression in a `literal_element` or in parentheses.
fn inner(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(node.kind(), "literal_element" | "parenthesized_expression") {
        node = node
            .named_children(&mut node.walk())
            .find(|child| !child.is_extra())?;
    }
    Some(node)
}

fn bare_literal_identifier(node: Node<'_>) -> bool {
    node.kind() == "literal_element"
        && node
            .named_child(0)
            .is_some_and(|n| n.kind() == "identifier")
}

/// The type of a literal, or of an element whose type is not written: `T` for `*T`.
fn literal_type(mut node: Node<'_>) -> Option<Node<'_>> {
    while matches!(node.kind(), "pointer_type" | "parenthesized_type") {
        node = node.named_child(0)?;
    }
    Some(node)
}

impl ParsedFile {
    /// The names that `owner` hands on. A function owns its function literals; the value of a
    /// package-level `var` does not, since they are callers of their own.
    pub(crate) fn go_registration_candidates(
        &self,
        owner: &Node<'_>,
    ) -> Vec<GoRegistrationCandidate> {
        let mut out = Vec::new();
        let package_value = owner.kind() == "expression_list";
        if package_value {
            for value in owner.named_children(&mut owner.walk()) {
                self.push_go_registration(value, GoRegistrationForm::Unnamed, &mut out);
            }
        }
        let mut cursor = owner.walk();
        loop {
            let node = cursor.node();
            match node.kind() {
                "composite_literal" => {
                    if let (Some(ty), Some(body)) = (
                        node.child_by_field_name("type"),
                        node.child_by_field_name("body"),
                    ) {
                        self.collect_go_literal(body, literal_type(ty), Some(ty), &mut out);
                    }
                }
                "assignment_statement" => self.collect_go_field_assignment(node, &mut out),
                "call_expression" => {
                    if let Some(arguments) = node.child_by_field_name("arguments") {
                        for argument in arguments.named_children(&mut arguments.walk()) {
                            let form = if argument.kind() == "identifier" {
                                GoRegistrationForm::BareArgument
                            } else {
                                GoRegistrationForm::Unnamed
                            };
                            self.push_go_registration(argument, form, &mut out);
                        }
                    }
                }
                // `F[int](helper)` and `(func())(helper)`; the grammar reads `F(helper)` as a call.
                "type_conversion_expression" => {
                    if let Some(operand) = node.child_by_field_name("operand") {
                        self.push_go_registration(operand, GoRegistrationForm::Unnamed, &mut out);
                    }
                }
                _ => {}
            }
            let own = !(package_value && node.kind() == "func_literal");
            if own && cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return out;
                }
            }
        }
    }

    /// The elements of a literal, and those of the literals in it whose type is not written.
    fn collect_go_literal(
        &self,
        body: Node<'_>,
        ty: Option<Node<'_>>,
        written: Option<Node<'_>>,
        out: &mut Vec<GoRegistrationCandidate>,
    ) {
        let element_type = ty.and_then(|ty| match ty.kind() {
            "slice_type" | "array_type" | "implicit_length_array_type" => {
                literal_type(ty.child_by_field_name("element")?)
            }
            "map_type" => literal_type(ty.child_by_field_name("value")?),
            _ => None,
        });
        for element in body.named_children(&mut body.walk()) {
            let (key, value) = match element.kind() {
                "keyed_element" => (
                    element.child_by_field_name("key"),
                    element.child_by_field_name("value"),
                ),
                "literal_element" => (None, Some(element)),
                _ => continue,
            };
            let Some(value_element) = value else { continue };
            let Some(value) = inner(value_element) else {
                continue;
            };
            if value.kind() == "literal_value" {
                self.collect_go_literal(value, element_type, None, out);
                continue;
            }
            let form = match key.and_then(inner).filter(|key| key.kind() == "identifier") {
                Some(name) => {
                    let written = written.filter(|_| {
                        key.is_some_and(bare_literal_identifier)
                            && bare_literal_identifier(value_element)
                    });
                    GoRegistrationForm::LiteralKey {
                        name: self.node_text(&name).to_string(),
                        owner: self.go_literal_owner(ty),
                        written_type: written.map(|ty| self.node_text(&ty).trim().to_string()),
                    }
                }
                None => GoRegistrationForm::Unnamed,
            };
            self.push_go_registration(value, form, out);
        }
    }

    fn go_literal_owner(&self, ty: Option<Node<'_>>) -> GoLiteralOwner {
        let Some(ty) = ty else {
            return GoLiteralOwner::Other;
        };
        let named = match ty.kind() {
            "struct_type" => return GoLiteralOwner::InlineStruct,
            "generic_type" => ty.child_by_field_name("type"),
            "type_identifier" | "qualified_type" => Some(ty),
            _ => None,
        };
        named.map_or(GoLiteralOwner::Other, |ty| {
            GoLiteralOwner::Named(self.node_text(&ty).trim().to_string())
        })
    }

    /// `x.Run = helper`, one name on each side.
    fn collect_go_field_assignment(&self, node: Node<'_>, out: &mut Vec<GoRegistrationCandidate>) {
        let side = |name| {
            let side = node.child_by_field_name(name)?;
            (side.named_child_count() == 1)
                .then(|| side.named_child(0))
                .flatten()
        };
        let (Some(field), Some(value)) = (side("left"), side("right")) else {
            return;
        };
        if field.kind() != "selector_expression" || value.kind() != "identifier" {
            return;
        }
        let (Some(operand), Some(name)) = (
            field.child_by_field_name("operand"),
            field.child_by_field_name("field"),
        ) else {
            return;
        };
        if operand.kind() == "identifier" {
            let form = GoRegistrationForm::FieldAssignment {
                operand_name: self.node_text(&operand).to_string(),
                field_name: self.node_text(&name).to_string(),
                assign_line: node.start_position().row + 1,
                assign_start_byte: node.start_byte(),
            };
            self.push_go_registration(value, form, out);
        }
    }

    /// Records `value` if it is `helper` or `pkg.Helper`.
    fn push_go_registration(
        &self,
        value: Node<'_>,
        form: GoRegistrationForm,
        out: &mut Vec<GoRegistrationCandidate>,
    ) {
        let Some(value) = inner(value) else { return };
        let (package, name) = match value.kind() {
            "identifier" => (None, value),
            "selector_expression" => {
                let operand = value.child_by_field_name("operand");
                match (
                    operand.filter(|operand| operand.kind() == "identifier"),
                    value.child_by_field_name("field"),
                ) {
                    (Some(operand), Some(name)) => (Some(operand), name),
                    _ => return,
                }
            }
            _ => return,
        };
        out.push(GoRegistrationCandidate {
            form,
            package: package.map(|package| self.node_text(&package).to_string()),
            value_name: self.node_text(&name).to_string(),
            line: value.start_position().row + 1,
            start_byte: value.start_byte(),
            end_byte: value.end_byte(),
        });
    }
}
