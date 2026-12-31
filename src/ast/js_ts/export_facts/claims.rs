use super::{js_binding, ParsedFile};
use crate::ast::js_ts::exports::JsExportFacts;
use tree_sitter::Node;

impl ParsedFile {
    pub(super) fn js_ts_export_statement_is_default(&self, node: Node<'_>) -> bool {
        let mut cursor = node.walk();
        let found = node
            .children(&mut cursor)
            .any(|child| child.kind() == "default");
        found
    }

    /// Count claims independently of callable extraction, which skips some value exports.
    pub(crate) fn js_ts_has_unique_value_export(&self, name: &str, check_cjs: bool) -> bool {
        let root = self.tree.root_node();
        if root.has_error() || (check_cjs && !self.js_ts_cjs_export_object_safe()) {
            return false;
        }
        let mut claims = 0;
        let mut cjs = JsExportFacts::default();
        let mut cursor = root.walk();
        for statement in root.named_children(&mut cursor) {
            match statement.kind() {
                "export_statement" => {
                    let Some(count) = self.js_ts_value_export_claims(statement, name, false) else {
                        return false;
                    };
                    claims += count;
                    if claims > 1 {
                        return false;
                    }
                }
                "expression_statement" if check_cjs => {
                    self.collect_js_ts_cjs_export_statement(statement, &mut cjs);
                    if !cjs.is_empty() {
                        return false;
                    }
                }
                _ => {}
            }
        }
        claims == 1
    }

    /// Whether the claims were readable, whether the name is explicit, and its class.
    pub(crate) fn js_ts_super_export(&self, name: &str) -> Option<(bool, bool, Option<Node<'_>>)> {
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let mut claim = false;
        let mut class = None;
        let mut readable = true;
        for statement in root.named_children(&mut cursor) {
            if statement.kind() != "export_statement" {
                if statement.has_error() {
                    let first = self
                        .node_text(&statement)
                        .split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$')
                        .next();
                    readable &= !matches!(first, Some("export" | "declare"));
                }
                continue;
            }
            let Some(count) = self.js_ts_value_export_claims(statement, name, true) else {
                readable = false;
                continue;
            };
            match count {
                0 => continue,
                1 if !claim => {}
                _ => return None,
            }
            claim = true;
            class = statement
                .child_by_field_name("declaration")
                .or_else(|| statement.child_by_field_name("value"))
                .filter(|node| js_binding::is_class(node.kind()));
        }
        Some((readable, claim, class))
    }

    /// A type-only export can claim a name before the value reader follows stars.
    pub(crate) fn js_ts_has_type_export(&self, name: &str, facts: Option<&JsExportFacts>) -> bool {
        let root = self.tree.root_node();
        let mut cursor = root.walk();
        let named = |node: Node<'_>| {
            let text = self.js_ts_module_export_name(node)?;
            if node.kind() != "string" && text.contains('\\') {
                return Self::js_ts_decoded_identifier(&text);
            }
            Some(text)
        };
        let found = root.named_children(&mut cursor).any(|statement| {
            if statement.kind() != "export_statement" {
                return false;
            }
            let type_only = self.js_ts_import_statement_is_type_only(statement);
            let local = statement.child_by_field_name("source").is_none();
            let mut cursor = statement.walk();
            let found = statement
                .named_children(&mut cursor)
                .filter(|n| n.kind() == "export_clause")
                .any(|clause| {
                    let mut cursor = clause.walk();
                    let found = clause.named_children(&mut cursor).any(|spec| {
                        let Some(original) = spec.child_by_field_name("name") else {
                            return false;
                        };
                        let exported = spec.child_by_field_name("alias").unwrap_or(original);
                        named(exported).as_deref() == Some(name)
                            && (type_only
                                || self.js_ts_import_specifier_is_type_only(spec)
                                || (local
                                    && named(original).is_some_and(|n| {
                                        facts.is_some_and(|f| f.type_only_imports.contains_key(&n))
                                    })))
                    });
                    found
                });
            found
        });
        found
    }

    fn js_ts_value_export_claims(
        &self,
        statement: Node<'_>,
        member: &str,
        explicit_only: bool,
    ) -> Option<usize> {
        let matches = |mut node: Node<'_>| {
            // A dotted TS namespace exports its outermost name.
            while matches!(node.kind(), "nested_identifier" | "member_expression") {
                node = node.child_by_field_name("object")?;
            }
            let name = self.js_ts_module_export_name(node)?;
            let name = if node.kind() != "string" && name.contains('\\') {
                Self::js_ts_decoded_identifier(&name)?
            } else {
                name
            };
            Some(usize::from(name == member))
        };
        if self.js_ts_import_statement_is_type_only(statement) {
            return Some(0);
        }
        if self.js_ts_export_statement_is_default(statement) {
            return Some(usize::from(member == "default"));
        }
        if let Some(mut declaration) = statement.child_by_field_name("declaration") {
            while explicit_only && declaration.kind() == "ambient_declaration" {
                if declaration.has_error() {
                    return None;
                }
                let mut cursor = declaration.walk();
                let inner = declaration
                    .named_children(&mut cursor)
                    .find(|n| !n.is_extra());
                declaration = inner?;
            }
            return match declaration.kind() {
                "interface_declaration" | "type_alias_declaration" => Some(0),
                "lexical_declaration" | "variable_declaration" => {
                    let mut cursor = declaration.walk();
                    let mut names = std::collections::BTreeSet::new();
                    for declarator in declaration
                        .named_children(&mut cursor)
                        .filter(|node| node.kind() == "variable_declarator")
                    {
                        self.collect_js_ts_write_names(
                            declarator.child_by_field_name("name")?,
                            &mut names,
                        );
                    }
                    Some(usize::from(names.contains(member)))
                }
                _ => matches(declaration.child_by_field_name("name")?),
            };
        }
        let mut cursor = statement.walk();
        let clause = statement
            .named_children(&mut cursor)
            .find(|node| matches!(node.kind(), "export_clause" | "namespace_export"));
        let Some(clause) = clause else {
            // A bare star can supply any value name except `default`.
            let bare_star = statement.child_by_field_name("source").is_some()
                && statement
                    .children(&mut cursor)
                    .any(|node| node.kind() == "*");
            return (bare_star && (explicit_only || member == "default")).then_some(0);
        };
        let mut cursor = clause.walk();
        if clause.kind() == "namespace_export" {
            return matches(
                clause
                    .named_children(&mut cursor)
                    .find(|node| !node.is_extra())?,
            );
        }
        let mut count = 0;
        for specifier in clause.named_children(&mut cursor).filter(|node| {
            node.kind() == "export_specifier" && !self.js_ts_import_specifier_is_type_only(*node)
        }) {
            count += matches(
                specifier
                    .child_by_field_name("alias")
                    .or_else(|| specifier.child_by_field_name("name"))?,
            )?;
        }
        Some(count)
    }
}
