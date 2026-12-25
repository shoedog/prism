//! What the declaration of a Go local says about its type.

use crate::ast::ParsedFile;
use crate::resolution::ReceiverRecovery;
use tree_sitter::Node;

/// The call on the right side of `x := q.F(..)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GoCallRhs {
    /// The callee as written (`newDemux` or `pkg.New`).
    pub(crate) callee: String,
    /// `(start_byte, end_byte)` of the call expression: the key of its call site.
    pub(crate) span: (usize, usize),
}

/// The type a declaration writes, and the call whose first result the name takes. Neither: the
/// declaration (a range variable, a received value, a constant, ..) gives the name no type here.
#[derive(Debug, Default)]
pub(crate) struct GoDeclaredLocal {
    pub(crate) written: Option<(String, ReceiverRecovery)>,
    pub(crate) call: Option<GoCallRhs>,
    /// The type is the one a type-switch clause lists.
    pub(crate) clause: bool,
    /// The written type comes from the assertion in the initializer.
    pub(crate) assertion: bool,
}

/// `T`, `q.T`, or a pointer to one.
fn names_a_type(ty: Node<'_>) -> bool {
    let named = match ty.kind() {
        "pointer_type" => ty.named_child(0),
        _ => Some(ty),
    };
    named.is_some_and(|ty| matches!(ty.kind(), "type_identifier" | "qualified_type"))
}

impl ParsedFile {
    /// Reads the declaration whose name starts at byte `at` (`binding_at`), or the one type of a
    /// type-switch clause that starts there (`call_graph/go/type_switch.rs`), when it is a name.
    pub(crate) fn go_declared_local(&self, at: usize) -> GoDeclaredLocal {
        let mut node = self.tree.root_node().descendant_for_byte_range(at, at);
        while let Some(declaration) = node {
            match declaration.kind() {
                "parameter_declaration" => {
                    let ty = declaration.child_by_field_name("type");
                    return GoDeclaredLocal {
                        written: ty.map(|ty| {
                            let text = self.node_text(&ty).to_string();
                            (text, ReceiverRecovery::TypedParam)
                        }),
                        ..Default::default()
                    };
                }
                "var_spec" => return self.go_declared_var(declaration, at),
                "short_var_declaration" => return self.go_declared_short_var(declaration, at),
                "identifier" | "expression_list" => node = declaration.parent(),
                "type_case" => {
                    let ty = declaration.child_by_field_name("type");
                    let ty = ty.filter(|ty| ty.start_byte() == at && names_a_type(*ty));
                    return GoDeclaredLocal {
                        written: ty.map(|ty| {
                            let text = self.node_text(&ty).to_string();
                            (text, ReceiverRecovery::TypedParam)
                        }),
                        clause: true,
                        ..Default::default()
                    };
                }
                // Inside the type of a clause.
                _ if declaration.start_byte() == at => node = declaration.parent(),
                _ => break,
            }
        }
        GoDeclaredLocal::default()
    }

    /// The `T` of `x := v.(T)` and `x, ok := v.(T)`, for the `x` that starts at byte `at`.
    pub(crate) fn go_asserted_type(&self, at: usize) -> Option<String> {
        let name = self.tree.root_node().descendant_for_byte_range(at, at)?;
        let names = name.parent().filter(|up| up.kind() == "expression_list")?;
        let ty = short_var_assertion(names.parent()?, at)?.child_by_field_name("type")?;
        names_a_type(ty).then(|| self.node_text(&ty).to_string())
    }

    /// The single assertion initializing the first name of a short declaration or var spec.
    pub(crate) fn go_assertion_initializer(&self, at: usize) -> Option<Node<'_>> {
        let name = self.tree.root_node().descendant_for_byte_range(at, at)?;
        let parent = name.parent()?;
        match parent.kind() {
            "var_spec" => var_assertion(parent, at),
            "expression_list" => short_var_assertion(parent.parent()?, at),
            _ => None,
        }
    }

    pub(crate) fn go_var_assertion_type<'tree>(
        &self,
        spec: Node<'tree>,
        at: usize,
    ) -> Option<Node<'tree>> {
        var_assertion(spec, at)?.child_by_field_name("type")
    }

    fn go_declared_var(&self, spec: Node<'_>, at: usize) -> GoDeclaredLocal {
        if let Some(ty) = self.go_var_assertion_type(spec, at) {
            return self.go_assertion_declaration(ty);
        }
        let mut cursor = spec.walk();
        let one = spec.children_by_field_name("name", &mut cursor).count() == 1;
        let written = match spec.child_by_field_name("type") {
            Some(ty) => Some(self.node_text(&ty).to_string()),
            None => spec
                .child_by_field_name("value")
                .filter(|_| one)
                .and_then(|value| self.go_written_type(value)),
        };
        GoDeclaredLocal {
            written: written.map(|ty| (ty, ReceiverRecovery::VarDecl)),
            ..Default::default()
        }
    }

    fn go_declared_short_var(&self, declaration: Node<'_>, at: usize) -> GoDeclaredLocal {
        let names = declaration.child_by_field_name("left");
        let right = declaration.child_by_field_name("right");
        let (Some(names), Some(right)) = (names, right) else {
            return GoDeclaredLocal::default();
        };
        if names.start_byte() != at {
            return GoDeclaredLocal::default();
        }
        if let Some(ty) = short_var_assertion(declaration, at)
            .and_then(|assertion| assertion.child_by_field_name("type"))
        {
            return self.go_assertion_declaration(ty);
        }
        let written = (names.named_child_count() == 1)
            .then(|| self.go_written_type(right))
            .flatten();
        GoDeclaredLocal {
            written: written.map(|ty| (ty, ReceiverRecovery::ConstructorLocal)),
            call: self.go_call_rhs(right),
            ..Default::default()
        }
    }

    fn go_assertion_declaration(&self, ty: Node<'_>) -> GoDeclaredLocal {
        GoDeclaredLocal {
            written: Some((self.node_text(&ty).to_string(), ReceiverRecovery::VarDecl)),
            assertion: true,
            ..Default::default()
        }
    }

    /// The type a value names: `T{}`, `&T{}` or, by its spelling, `NewT()`.
    fn go_written_type(&self, values: Node<'_>) -> Option<String> {
        let value = values.named_child(0)?;
        let literal = value.child_by_field_name("operand").filter(|operand| {
            value.kind() == "unary_expression"
                && self.node_text(&value).starts_with('&')
                && operand.kind() == "composite_literal"
        });
        match literal {
            // A generic `&T[A]{}` gives no type: its owner is not read, and the lookup by the
            // method's name stays open.
            Some(literal) => self
                .constructor_type(&literal)
                .filter(|ty| !ty.contains('['))
                .map(|ty| format!("*{ty}")),
            None => self.constructor_type(&value),
        }
    }

    /// The one call on a right side, when its callee is a name or a selector.
    pub(crate) fn go_call_rhs(&self, right: Node<'_>) -> Option<GoCallRhs> {
        let call = right.named_child(0)?;
        if right.named_child_count() != 1 || call.kind() != "call_expression" {
            return None;
        }
        let func = self.call_function_node(&call)?;
        matches!(func.kind(), "identifier" | "selector_expression").then(|| GoCallRhs {
            callee: self.node_text(&func).trim().to_string(),
            span: (call.start_byte(), call.end_byte()),
        })
    }
}

fn short_var_assertion(declaration: Node<'_>, at: usize) -> Option<Node<'_>> {
    if declaration.kind() != "short_var_declaration" {
        return None;
    }
    let names = declaration.child_by_field_name("left")?;
    if names.start_byte() != at || names.named_child_count() > 2 {
        return None;
    }
    assertion_initializer(declaration.child_by_field_name("right")?)
}

fn var_assertion(spec: Node<'_>, at: usize) -> Option<Node<'_>> {
    let mut cursor = spec.walk();
    let mut names = spec.children_by_field_name("name", &mut cursor);
    if spec.child_by_field_name("type").is_some()
        || names.next()?.start_byte() != at
        || names.count() > 1
    {
        return None;
    }
    assertion_initializer(spec.child_by_field_name("value")?)
}

fn assertion_initializer(values: Node<'_>) -> Option<Node<'_>> {
    let value = values.named_child(0)?;
    if values.named_child_count() != 1 || value.kind() != "type_assertion_expression" {
        return None;
    }
    Some(value)
}
