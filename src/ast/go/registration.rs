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
    /// `x.Run = helper`, the only form of an assignment that can have a field key. The
    /// assignment's place says which `x` it is.
    FieldAssignment {
        operand_name: String,
        field_name: String,
        assign_line: usize,
        assign_start_byte: usize,
    },
    /// Any other value that is assigned to a selector: `x.y.Run = helper`, `x.Run, n = helper, 1`.
    /// The name of the operand says whether it is a package, whose variables are no fields.
    AssignedSelector {
        field_name: String,
        operand_name: Option<String>,
    },
    /// A bare identifier passed directly to a call.
    BareArgument,
    /// Other places without a field name, such as `use((helper))`, `var run = helper` or
    /// `return helper`.
    Unnamed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GoLiteralOwner {
    Named(String),
    InlineStruct,
    Other,
}

/// A name or a selector in a place that hands a value on, not resolved.
#[derive(Debug, Clone)]
pub(crate) struct GoRegistrationCandidate<'a> {
    pub form: GoRegistrationForm,
    /// `helper`, `pkg.Helper` or `x.helper`, without parentheses around it.
    pub value: Node<'a>,
    /// The operand of the selector.
    pub operand: Option<Node<'a>>,
    pub value_name: &'a str,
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

/// The expressions of an `expression_list`.
fn expressions(list: Node<'_>) -> Vec<Node<'_>> {
    let mut children: Vec<_> = list.named_children(&mut list.walk()).collect();
    children.retain(|child| !child.is_extra());
    children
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
    pub(crate) fn go_registration_candidates<'a>(
        &'a self,
        owner: &Node<'a>,
    ) -> Vec<GoRegistrationCandidate<'a>> {
        let mut out = Vec::new();
        let package_value = owner.kind() == "expression_list";
        if package_value {
            self.push_go_values(Some(*owner), &mut out);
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
                "assignment_statement" | "short_var_declaration" => {
                    self.collect_go_assignment(node, &mut out)
                }
                "var_spec" => {
                    if let Some(list) = node.child_by_field_name("value") {
                        let targets = node
                            .children_by_field_name("name", &mut node.walk())
                            .collect();
                        self.collect_go_paired_values(node, targets, expressions(list), &mut out);
                    }
                }
                "return_statement" => {
                    let children = node.named_children(&mut node.walk()).collect::<Vec<_>>();
                    let list = children.into_iter().find(|c| c.kind() == "expression_list");
                    self.push_go_values(list, &mut out)
                }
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

    /// Each value of an `expression_list`, in a place without a name.
    fn push_go_values<'a>(
        &'a self,
        list: Option<Node<'a>>,
        out: &mut Vec<GoRegistrationCandidate<'a>>,
    ) {
        for value in list.iter().flat_map(|list| expressions(*list)) {
            self.push_go_registration(value, GoRegistrationForm::Unnamed, out);
        }
    }

    /// The elements of a literal, and those of the literals in it whose type is not written.
    fn collect_go_literal<'a>(
        &'a self,
        body: Node<'a>,
        ty: Option<Node<'a>>,
        written: Option<Node<'a>>,
        out: &mut Vec<GoRegistrationCandidate<'a>>,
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

    /// `x.Run = helper`, `g = helper`, `table[k] = helper`, `g, n := helper, 1`. A value for `_`
    /// is handed to nobody.
    fn collect_go_assignment<'a>(
        &'a self,
        node: Node<'a>,
        out: &mut Vec<GoRegistrationCandidate<'a>>,
    ) {
        let side = |name| -> Vec<Node<'a>> {
            let list = node.child_by_field_name(name);
            list.iter().flat_map(|list| expressions(*list)).collect()
        };
        self.collect_go_paired_values(node, side("left"), side("right"), out);
    }

    fn collect_go_paired_values<'a>(
        &'a self,
        node: Node<'a>,
        targets: Vec<Node<'a>>,
        values: Vec<Node<'a>>,
        out: &mut Vec<GoRegistrationCandidate<'a>>,
    ) {
        if targets.len() != values.len() {
            return;
        }
        let single = values.len() == 1;
        for (target, value) in targets.into_iter().zip(values) {
            let bare_target = inner(target).unwrap_or(target);
            if self.node_text(&bare_target) == "_" {
                continue;
            }
            let old_form = single && target == bare_target && value.kind() == "identifier";
            let form = self.go_assigned_form(node, bare_target, old_form);
            self.push_go_registration(value, form, out);
        }
    }

    fn go_assigned_form(
        &self,
        assignment: Node<'_>,
        target: Node<'_>,
        old_form: bool,
    ) -> GoRegistrationForm {
        let selector = (target.kind() == "selector_expression").then_some(target);
        let parts = selector.and_then(|selector| {
            let operand = selector.child_by_field_name("operand")?;
            Some((operand, selector.child_by_field_name("field")?))
        });
        let Some((operand, field)) = parts else {
            return GoRegistrationForm::Unnamed;
        };
        let field_name = self.node_text(&field).to_string();
        if old_form && operand.kind() == "identifier" {
            return GoRegistrationForm::FieldAssignment {
                operand_name: self.node_text(&operand).to_string(),
                field_name,
                assign_line: assignment.start_position().row + 1,
                assign_start_byte: assignment.start_byte(),
            };
        }
        GoRegistrationForm::AssignedSelector {
            field_name,
            // `pkg.Hook = helper` assigns to no field; `pkg.Conf.Hook` does.
            operand_name: inner(operand)
                .filter(|operand| operand.kind() == "identifier")
                .map(|operand| self.node_text(&operand).to_string()),
        }
    }

    /// Records `value` if it is `helper`, `pkg.Helper` or `x.helper`.
    fn push_go_registration<'a>(
        &'a self,
        value: Node<'a>,
        form: GoRegistrationForm,
        out: &mut Vec<GoRegistrationCandidate<'a>>,
    ) {
        let Some(value) = inner(value) else { return };
        let (operand, name) = match value.kind() {
            "identifier" => (None, value),
            "selector_expression" => {
                let part = |part| value.child_by_field_name(part);
                let (Some(operand), Some(name)) = (part("operand"), part("field")) else {
                    return;
                };
                (Some(operand), name)
            }
            _ => return,
        };
        out.push(GoRegistrationCandidate {
            form,
            value,
            operand,
            value_name: self.node_text(&name),
        });
    }
}
